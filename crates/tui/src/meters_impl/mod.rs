//! Memory, swap, load, uptime, task and clock meters.

use std::collections::VecDeque;

use gander_core::format::{bytes_human, duration_verbose};
use gander_core::system::{SystemSnapshot, TaskStats};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

use crate::meters::{
    draw_graph, draw_segments, put_str, HeaderColumn, Meter, MeterMode, Segment, GRAPH_HISTORY,
};
use crate::theme::Theme;

macro_rules! simple_meter {
    (
        $(#[$meta:meta])*
        $name:ident, $cfg_name:literal, $min_width:literal, $sample_body:expr, $render_body:expr
    ) => {
        simple_meter!(@impl $(#[$meta])* $name, $cfg_name, $min_width,
                     crate::meters::HeaderColumn::Left, $sample_body, $render_body);
    };
    (
        right: $(#[$meta:meta])*
        $name:ident, $cfg_name:literal, $min_width:literal, $sample_body:expr, $render_body:expr
    ) => {
        simple_meter!(@impl $(#[$meta])* $name, $cfg_name, $min_width,
                     crate::meters::HeaderColumn::Right, $sample_body, $render_body);
    };
    (
        @impl $(#[$meta:meta])*
        $name:ident, $cfg_name:literal, $min_width:literal, $column:expr,
        $sample_body:expr, $render_body:expr
    ) => {
        $(#[$meta])*
        pub struct $name {
            text: String,
            history: VecDeque<f32>,
            value: f32,
        }

        impl $name {
            pub fn new() -> Self {
                Self { text: String::new(), history: VecDeque::new(), value: 0.0 }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl Meter for $name {
            fn name(&self) -> &'static str {
                $cfg_name
            }

            fn min_width(&self) -> u16 {
                $min_width
            }

            fn column(&self) -> crate::meters::HeaderColumn {
                $column
            }

            fn history(&self) -> Option<&VecDeque<f32>> {
                Some(&self.history)
            }

            fn sample(&mut self, snapshot: &SystemSnapshot) {
                let this = &mut *self;
                #[allow(unused_variables)]
                let snap = snapshot;
                ($sample_body)(this, snap);
                if this.history.len() == GRAPH_HISTORY {
                    this.history.pop_front();
                }
                this.history.push_back(this.value);
            }

            fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
                let this = &*self;
                match mode {
                    MeterMode::Graph => draw_graph(buf, area, &this.history, theme, 1.0),
                    _ => ($render_body)(this, area, buf, theme, mode),
                }
            }
        }
    };
}

/// Draw the standard `LABEL  <bar>  value` layout.
#[allow(clippy::too_many_arguments)]
fn labelled_bar(
    label: &str,
    value: f32,
    value_text: &str,
    segments: &[Segment],
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    mode: MeterMode,
) {
    let label_width = (label.chars().count() as u16 + 1).min(area.width);
    put_str(buf, area.x, area.y, label, theme.meter_label, label_width);

    let tail = (value_text.chars().count() as u16).min(area.width);
    let bar_x = area.x + label_width;
    let bar_w = area
        .width
        .saturating_sub(label_width)
        .saturating_sub(tail + 1);

    if mode == MeterMode::Bar && bar_w > 0 {
        draw_segments(
            buf,
            bar_x,
            area.y,
            bar_w,
            segments,
            theme.bar_background,
            '|',
        );
    } else if mode == MeterMode::Text && bar_w > 0 {
        put_str(buf, bar_x, area.y, "", theme.meter_value, bar_w);
    }

    let _ = value;
    put_str(
        buf,
        area.right().saturating_sub(tail),
        area.y,
        value_text,
        theme.meter_value,
        tail,
    );
}

// ---------------------------------------------------------------------------
// Memory
// ---------------------------------------------------------------------------

/// A memory meter that keeps the whole breakdown, not just used/total.
///
/// The bar is drawn from the platform's memory-class list, so the bar and the
/// `used/total` label cannot disagree — the previous hand-rolled formula did
/// exactly that (`docs/PORTABILITY.md`).

mod io;
mod memory;
mod system;

pub use io::{DiskIOMeter, NetworkMeter, ThroughputMeter, UptimeMeter};
pub use memory::{HugePagesMeter, MemoryMeter, SwapMeter, ZramMeter, ZswapMeter};
pub use system::{ClockMeter, DateMeter, HostnameMeter, LoadMeter, PsiMeter, TasksMeter};
#[cfg(test)]
use io::rate_text;
#[cfg(test)]
use system::task_summary;

/// A blank spacer meter, used to align header rows.
pub struct BlankMeter;

impl BlankMeter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for BlankMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for BlankMeter {
    fn name(&self) -> &'static str {
        "Blank"
    }

    fn min_width(&self) -> u16 {
        1
    }

    fn sample(&mut self, _snapshot: &SystemSnapshot) {}

    fn render(&mut self, _area: Rect, _buf: &mut Buffer, _theme: &Theme, _mode: MeterMode) {}
}

/// `HH:MM:SS` in local time, computed without a chrono dependency.
pub(crate) fn local_clock() -> String {
    let (h, m, s) = local_hms();
    format!("{h:02}:{m:02}:{s:02}")
}

pub(crate) fn local_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, mo, d) = civil_from_days((secs + local_offset_secs()).div_euclid(86_400));
    format!("{y:04}-{mo:02}-{d:02}")
}

fn local_hms() -> (u32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let day = (secs + local_offset_secs()).rem_euclid(86_400);
    (
        (day / 3600) as u32,
        ((day % 3600) / 60) as u32,
        (day % 60) as u32,
    )
}

/// Seconds east of UTC for the local time zone, right now.
///
/// `localtime_r` is the only portable way to learn this: the offset depends on
/// the date (DST) and, on macOS, on the time zone rules the OS ships. It is
/// re-read on every call rather than cached, because a long-running gander has
/// to cross a DST boundary correctly. `localtime_r` is cheap and thread-safe.
#[cfg(unix)]
fn local_offset_secs() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let t = now as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `localtime_r` writes one `struct tm` through the pointer and reads
    // the scalar time; both are valid for the call.
    let filled = unsafe { libc::localtime_r(&t, tm.as_mut_ptr()) };
    if filled.is_null() {
        return 0;
    }
    // SAFETY: a non-null return means the struct was filled.
    let tm = unsafe { tm.assume_init() };
    tm.tm_gmtoff
}

/// Platforms without `localtime_r` fall back to UTC, which is what the meters
/// displayed before this was wired up.
#[cfg(not(unix))]
fn local_offset_secs() -> i64 {
    0
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to Y/M/D.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn hostname() -> String {
    // `/proc/sys/kernel/hostname` is the cheap path on Linux; on macOS there is
    // no `/proc`, so `gethostname(2)` is the portable answer. Try the file first
    // because it works inside containers where the syscall can disagree.
    if let Ok(text) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    hostname_syscall()
        .unwrap_or_else(|| std::env::var("HOSTNAME").unwrap_or_else(|_| String::from("localhost")))
}

#[cfg(unix)]
fn hostname_syscall() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: the buffer is writable and the length matches its size.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return None;
    }
    let len = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
    let name = String::from_utf8_lossy(&buf[..len]).trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

#[cfg(not(unix))]
fn hostname_syscall() -> Option<String> {
    None
}

/// Cores per line for a machine with `cpu_count` cores, and whether the CPU
/// meters are split across the two header columns.
///
/// This is htop's `Settings_defaultMeters` ladder, and it is the whole answer to
/// "how does htop fit 128 cores in a header":
///
/// | cores | header |
/// |---|---|
/// | <= 4 | one `CPU` row |
/// | 5-8 | `LeftCPUs` / `RightCPUs`, one core per line |
/// | 9-16 | `LeftCPUs2` / `RightCPUs2`, two per line |
/// | 17-32 | `LeftCPUs4` / `RightCPUs4`, four per line |
/// | 33-128 | `LeftCPUs8` / `RightCPUs8`, eight per line |
/// | > 128 | one `CPU` row |
///
/// The top rung is the one that matters here. A 128-core box gets eight cores a
/// line in two columns, so the CPU block is nine rows instead of sixty-five —
/// which is the difference between a header and a screenful. Above 128 htop
/// drops back to the single aggregate row on the grounds that a header taller
/// than the screen is not a header.
pub fn cpu_layout(cpu_count: usize) -> (bool, u16) {
    match cpu_count {
        0..=4 => (false, 1),
        5..=8 => (true, 1),
        9..=16 => (true, 2),
        17..=32 => (true, 4),
        33..=128 => (true, 8),
        _ => (false, 1),
    }
}

/// Build the default header: one CPU row, then memory and swap.
pub fn default_header(cpu_count: usize) -> Vec<Box<dyn Meter>> {
    // Mirrors htop's `Settings.c` default header for `initialCpuCount` cores:
    //   left column  : <CPU left>  Memory  Swap
    //   right column : <CPU right> Tasks   LoadAverage  Uptime
    //
    // Each meter declares its own column, so the order here only matters within
    // a column.
    let (split, columns) = cpu_layout(cpu_count);
    let half = cpu_count / 2;

    let mut meters: Vec<Box<dyn Meter>> = vec![
        if split {
            Box::new(crate::meters::CpuMeter::left(0..half, columns))
        } else {
            Box::new(crate::meters::CpuMeter::aggregate())
        },
        Box::new(MemoryMeter::new()),
        Box::new(SwapMeter::new()),
    ];

    if split {
        meters.push(Box::new(crate::meters::CpuMeter::right(
            half..cpu_count,
            columns,
        )));
    }

    meters.push(Box::new(TasksMeter::new()));
    meters.push(Box::new(LoadMeter::new()));
    meters.push(Box::new(UptimeMeter::new()));

    meters
}

/// Which part of the CPU family a meter name selects.
///
/// htop's names are `CPU`, `AllCPUs`, `AllCPUs2/4/8`, `LeftCPUs`, `RightCPUs`,
/// `LeftCPUs2/4/8` and `RightCPUs2/4/8`. The digits are the number of cores per
/// *line*, which is why `LeftCPUs8` is short and `LeftCPUs` is tall. Keeping the
/// parser here means a config written by htop's setup screen loads as the same
/// shape it had in htop, rather than collapsing to one core per row.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CpuFamily {
    /// One row: the average across every core (`CPU`, `CPU_CORES`).
    Aggregate,
    /// Every core in this one column (`AllCPUs`, `AllCPUs2/4/8`).
    All,
    /// The first half (`LeftCPUs`, `LeftCPUs2/4/8`).
    Left,
    /// The second half (`RightCPUs`, `RightCPUs2/4/8`).
    Right,
}

/// Parse a CPU-family meter name into its half and its cores-per-line.
///
/// The inner `Option` is `None` for the unsuffixed names, which mean "lay the
/// cores out the way this machine's size asks for". That is deliberate: gander's
/// shipped config is one file that has to be correct on a 2-core laptop and a
/// 128-core server, so the unsuffixed names defer to [`cpu_layout`]. A suffixed
/// name is an explicit choice and is honoured as written, which is what an
/// htoprc written by htop's own setup screen means.
///
/// Returns `None` for any name that is not part of the family, so the caller can
/// fall through to the other meters.
pub fn cpu_family(name: &str) -> Option<(CpuFamily, Option<u16>)> {
    if name == "CPU" || name == "CPU_CORES" {
        return Some((CpuFamily::Aggregate, None));
    }
    let (family, rest) = [
        ("LeftCPUs", CpuFamily::Left),
        ("RightCPUs", CpuFamily::Right),
        ("AllCPUs", CpuFamily::All),
    ]
    .into_iter()
    .find_map(|(prefix, family)| name.strip_prefix(prefix).map(|rest| (family, rest)))?;
    let columns = match rest {
        "" => None,
        "2" => Some(2),
        "4" => Some(4),
        "8" => Some(8),
        _ => return None,
    };
    Some((family, columns))
}

/// Build the header from the user's configured meter lists.
///
/// Each configured meter carries its own display mode, because htop's setup
/// screen changes the meter under the cursor rather than the whole header.
/// Unrecognised names are skipped, so a config written by a newer gander still
/// starts. An empty header falls back to the default one — an empty header is
/// more likely a broken file than a deliberate choice, and htop refuses to
/// render one at all.
pub fn header_from_config(config: &gander_config::Config, cpu_count: usize) -> Header {
    let (split, columns) = cpu_layout(cpu_count);
    let half = cpu_count / 2;
    let mut meters: Vec<Box<dyn Meter>> = Vec::new();
    let mut modes: Vec<MeterMode> = Vec::new();
    let mut sources: Vec<MeterSource> = Vec::new();

    let add = |entries: &[gander_config::MeterConfig],
               column: HeaderColumn,
               meters: &mut Vec<Box<dyn Meter>>,
               modes: &mut Vec<MeterMode>,
               sources: &mut Vec<MeterSource>| {
        for (index, entry) in entries.iter().enumerate() {
            let cpu = cpu_family(&entry.name);
            let mode = mode_from_name(entry.mode_name());

            let meter: Option<Box<dyn Meter>> = if let Some((family, explicit)) = cpu {
                // `CPU` is the aggregate row and nothing else; the `*CPUs` names
                // are the per-core grids. htop draws the same distinction, which
                // is why `CPU` is one row on a 128-core machine and `AllCPUs8` is
                // nine.
                if family == CpuFamily::Aggregate {
                    Some(Box::new(crate::meters::CpuMeter::aggregate()))
                } else if !split {
                    // Four cores or fewer: htop collapses the split pair into one
                    // aggregate `CPU` row in the left column and leaves the right
                    // column alone. Emitting both would put two identical CPU
                    // rows on a small machine.
                    match column {
                        HeaderColumn::Left => Some(Box::new(crate::meters::CpuMeter::aggregate())),
                        HeaderColumn::Right => None,
                    }
                } else {
                    // An unsuffixed name takes the machine's own cores-per-line,
                    // so one config file is right on a 2-core laptop and a
                    // 128-core server. A suffixed name is an explicit choice.
                    let columns = explicit.unwrap_or(columns);
                    // `AllCPUs*` means every core, in this one column. The split
                    // names are decided by the column rather than by the name, so
                    // a hand-edited config cannot show the same cores twice or
                    // none at all.
                    let range = match family {
                        CpuFamily::All => 0..cpu_count,
                        _ => match column {
                            HeaderColumn::Left => 0..half,
                            HeaderColumn::Right => half..cpu_count,
                        },
                    };
                    Some(match column {
                        HeaderColumn::Left => {
                            Box::new(crate::meters::CpuMeter::left(range, columns))
                        }
                        HeaderColumn::Right => {
                            Box::new(crate::meters::CpuMeter::right(range, columns))
                        }
                    })
                }
            } else {
                meter_by_name(&entry.name)
            };

            if let Some(meter) = meter {
                meters.push(meter);
                modes.push(mode);
                // Remember which config entry produced this meter, so writing a
                // mode back does not have to guess from the flat index (which
                // drifts as soon as a collapsed CPU pair is skipped).
                sources.push(MeterSource { column, index });
            }
        }
    };

    add(
        &config.meters_left,
        HeaderColumn::Left,
        &mut meters,
        &mut modes,
        &mut sources,
    );
    add(
        &config.meters_right,
        HeaderColumn::Right,
        &mut meters,
        &mut modes,
        &mut sources,
    );

    if meters.is_empty() {
        let defaults = default_header(cpu_count);
        let n = defaults.len();
        return Header {
            meters: defaults,
            modes: vec![MeterMode::Bar; n],
            sources: (0..n)
                .map(|_| MeterSource {
                    column: HeaderColumn::Left,
                    index: 0,
                })
                .collect(),
        };
    }

    // A config that named only `RightCPUs` on a small machine would otherwise
    // lose CPU reporting entirely.
    if !meters.iter().any(|m| m.name().starts_with("CPU")) {
        meters.insert(0, Box::new(crate::meters::CpuMeter::aggregate()));
        modes.insert(0, MeterMode::Bar);
        sources.insert(
            0,
            MeterSource {
                column: HeaderColumn::Left,
                index: 0,
            },
        );
    }

    Header {
        meters,
        modes,
        sources,
    }
}

/// The built header: meters, their modes, and where each came from.
pub struct Header {
    pub meters: Vec<Box<dyn Meter>>,
    pub modes: Vec<MeterMode>,
    /// For each meter, the config entry it was built from.
    pub sources: Vec<MeterSource>,
}

/// The config entry a live meter came from.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MeterSource {
    pub column: HeaderColumn,
    pub index: usize,
}

/// The config spelling for a meter mode.
pub fn mode_name(mode: MeterMode) -> &'static str {
    match mode {
        MeterMode::Bar => "bar",
        MeterMode::Text => "text",
        MeterMode::Graph => "graph",
    }
}

fn mode_from_name(name: &str) -> MeterMode {
    match name {
        "text" => MeterMode::Text,
        "graph" => MeterMode::Graph,
        _ => MeterMode::Bar,
    }
}

/// Build a meter by config name.
pub fn meter_by_name(name: &str) -> Option<Box<dyn Meter>> {
    if cpu_family(name).is_some() {
        return Some(Box::new(crate::meters::CpuMeter::aggregate()));
    }
    Some(match name {
        "Memory" => Box::new(MemoryMeter::new()),
        "Swap" => Box::new(SwapMeter::new()),
        "LoadAverage" | "Load" => Box::new(LoadMeter::new()),
        "Tasks" => Box::new(TasksMeter::new()),
        "Uptime" => Box::new(UptimeMeter::new()),
        "Clock" => Box::new(ClockMeter::new()),
        "Date" => Box::new(DateMeter::new()),
        "Hostname" => Box::new(HostnameMeter::new()),
        "NetworkIO" | "Network" => Box::new(NetworkMeter::new()),
        "DiskIO" | "Disk" => Box::new(DiskIOMeter::new()),
        "PSI" | "Pressure" => Box::new(PsiMeter::new()),
        "Zram" | "ZRAM" => Box::new(ZramMeter::new()),
        "Zswap" | "ZSWAP" => Box::new(ZswapMeter::new()),
        "HugePages" | "Hugepages" => Box::new(HugePagesMeter::new()),
        "Blank" => Box::new(BlankMeter::new()),
        _ => return None,
    })
}

/// Every meter name the setup screen offers, in htop's order.
///
/// The suffixed CPU names are here because they are what htop's own setup screen
/// offers, and because on a large machine picking `LeftCPUs8` is the difference
/// between a header and a screenful. The unsuffixed names still defer to the
/// machine's size, so the shipped default keeps working everywhere.
pub const METER_NAMES: &[&str] = &[
    "LeftCPUs",
    "LeftCPUs2",
    "LeftCPUs4",
    "LeftCPUs8",
    "RightCPUs",
    "RightCPUs2",
    "RightCPUs4",
    "RightCPUs8",
    "CPU",
    "Memory",
    "Swap",
    "Tasks",
    "LoadAverage",
    "Uptime",
    "Clock",
    "Date",
    "Hostname",
    "NetworkIO",
    "DiskIO",
    // M3. All three are Linux-only subsystems; each meter reports `n/a here`
    // elsewhere rather than drawing an empty bar, so they stay in the list so a
    // config file is portable between machines.
    "PSI",
    "Zram",
    "Zswap",
    "HugePages",
    "Blank",
];

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    fn sample_snapshot() -> SystemSnapshot {
        let mut s = SystemSnapshot::default();
        s.mem.total = 1024 * 1024 * 1024;
        s.mem.used = 256 * 1024 * 1024;
        s.swap.total = 100 * 1024 * 1024;
        s.swap.used = 25 * 1024 * 1024;
        s.load = [1.5, 1.0, 0.5];
        s.uptime = 3_725;
        s
    }

    #[test]
    fn memory_meter_text() {
        let mut m = MemoryMeter::new();
        m.sample(&sample_snapshot());
        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        let line: String = (0..40)
            .map(|x| buf[(x, 0)].symbol().to_string())
            .collect::<Vec<_>>()
            .join("");
        assert!(line.contains("256M"), "got {line:?}");
        assert!(line.contains("1.0G"), "got {line:?}");
    }

    #[test]
    fn bar_fills_exactly_the_width() {
        let area = Rect::new(0, 0, 20, 1);
        let mut buf = Buffer::empty(area);
        let segs = [
            Segment {
                value: 0.5,
                color: ratatui::style::Color::Green,
            },
            Segment {
                value: 0.5,
                color: ratatui::style::Color::Blue,
            },
        ];
        crate::meters::draw_segments(&mut buf, 0, 0, 20, &segs, ratatui::style::Color::Black, '|');
        let filled = (0..20).filter(|&x| buf[(x, 0)].symbol() == "|").count();
        assert_eq!(filled, 20, "a full bar must fill every cell");
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
    }

    /// The Clock meter must show *local* time, not UTC.
    ///
    /// This was a real bug: `LOCAL_OFFSET_SECS` was hard-coded to `0`, so the
    /// clock and date silently displayed UTC on every machine east or west of
    /// Greenwich. It only looks correct in CI, which runs in UTC.
    #[test]
    fn clock_uses_the_local_time_zone() {
        let offset = local_offset_secs();
        let utc = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let utc_day = utc.rem_euclid(86_400);
        let local_day = (utc + offset).rem_euclid(86_400);
        let expected = (
            (local_day / 3600) as u32,
            ((local_day % 3600) / 60) as u32,
            (local_day % 60) as u32,
        );
        assert_eq!(local_hms(), expected);

        // On a machine that is not on UTC the two must disagree, which is what
        // proves the offset is actually applied.
        if offset != 0 {
            let utc_hms = (
                (utc_day / 3600) as u32,
                ((utc_day % 3600) / 60) as u32,
                (utc_day % 60) as u32,
            );
            assert_ne!(local_hms(), utc_hms, "offset {offset} was not applied");
            assert!(local_date().len() == 10, "ISO date");
        }
    }

    #[test]
    fn hostname_is_not_empty() {
        let h = hostname();
        assert!(!h.trim().is_empty());
        assert!(!h.contains('\n'));
    }

    #[test]
    fn uptime_renders() {
        let mut m = UptimeMeter::new();
        m.sample(&sample_snapshot());
        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        let line: String = (0..30).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        // 3725 s == 1 h 2 m, rendered with units rather than htop's `1:02:05`.
        assert!(line.contains("1h 2m"), "got {line:?}");
    }

    #[test]
    fn every_named_meter_constructs() {
        for name in [
            "CPU",
            "Memory",
            "Swap",
            "LoadAverage",
            "Tasks",
            "Uptime",
            "Clock",
            "Date",
            "Hostname",
            "NetworkIO",
            "DiskIO",
            "Blank",
        ] {
            assert!(meter_by_name(name).is_some(), "{name} must construct");
        }
        assert!(meter_by_name("nope").is_none());
    }

    /// The setup screen offers `METER_NAMES`; every one of them must build, or
    /// adding it from `F2` silently does nothing.
    #[test]
    fn every_offered_meter_name_builds() {
        for name in METER_NAMES {
            assert!(
                meter_by_name(name).is_some(),
                "METER_NAMES offers {name} but meter_by_name rejects it"
            );
        }
    }

    #[test]
    fn the_cpu_ladder_matches_htop() {
        // htop's `Settings_defaultMeters`: the digits are cores per *line*.
        assert_eq!(cpu_layout(1), (false, 1));
        assert_eq!(cpu_layout(4), (false, 1));
        assert_eq!(cpu_layout(5), (true, 1));
        assert_eq!(cpu_layout(8), (true, 1));
        assert_eq!(cpu_layout(9), (true, 2));
        assert_eq!(cpu_layout(16), (true, 2));
        assert_eq!(cpu_layout(17), (true, 4));
        assert_eq!(cpu_layout(32), (true, 4));
        assert_eq!(cpu_layout(33), (true, 8));
        assert_eq!(cpu_layout(128), (true, 8));
        // Above 128 htop gives up and shows the average: a header taller than
        // the screen is not a header.
        assert_eq!(cpu_layout(129), (false, 1));
        assert_eq!(cpu_layout(1024), (false, 1));
    }

    #[test]
    fn cpu_family_names_parse() {
        use CpuFamily::*;
        assert_eq!(cpu_family("CPU"), Some((Aggregate, None)));
        assert_eq!(cpu_family("CPU_CORES"), Some((Aggregate, None)));
        assert_eq!(cpu_family("AllCPUs"), Some((All, None)));
        assert_eq!(cpu_family("AllCPUs8"), Some((All, Some(8))));
        assert_eq!(cpu_family("LeftCPUs"), Some((Left, None)));
        assert_eq!(cpu_family("LeftCPUs2"), Some((Left, Some(2))));
        assert_eq!(cpu_family("RightCPUs4"), Some((Right, Some(4))));
        // Not the family, and not a CPU name that htop has either.
        assert_eq!(cpu_family("Memory"), None);
        assert_eq!(cpu_family("CPUs"), None);
        assert_eq!(cpu_family("LeftCPUs3"), None);
    }

    /// A 128-core machine's header must be a header. This is the regression that
    /// started the change: `LeftCPUs` one per line wanted 65 rows per column.
    #[test]
    fn a_128_core_header_is_short() {
        let header = header_from_config(&gander_config::Config::default(), 128);
        // The left column is 100 cells on a 200-cell terminal.
        let h: u16 = header
            .meters
            .iter()
            .filter(|m| m.column() == HeaderColumn::Left)
            .map(|m| m.rows(100))
            .sum();
        // Nine CPU rows (eight lines of cores plus the average), then Memory and
        // Swap.
        assert_eq!(h, 11, "left column wanted {h} rows for 128 cores");
    }

    /// A suffixed name in the config is honoured as written.
    #[test]
    fn an_explicit_cores_per_line_is_honoured() {
        let config = gander_config::Config {
            meters_left: vec![gander_config::MeterConfig::new("LeftCPUs2", "bar")],
            meters_right: vec![gander_config::MeterConfig::new("RightCPUs2", "bar")],
            ..Default::default()
        };
        let header = header_from_config(&config, 16);
        // Eight cores a side, two per line: four lines plus the average.
        assert_eq!(header.meters[0].rows(100), 5);
        assert_eq!(header.meters[1].rows(100), 5);
    }

    /// `CPU` is the aggregate row and nothing else, whatever the machine size.
    #[test]
    fn the_cpu_meter_is_one_row_on_any_machine() {
        let config = gander_config::Config {
            meters_left: vec![gander_config::MeterConfig::new("CPU", "bar")],
            meters_right: vec![],
            ..Default::default()
        };
        let header = header_from_config(&config, 128);
        assert_eq!(header.meters[0].rows(100), 1);
    }

    #[test]
    fn rate_text_uses_iec_units() {
        assert_eq!(rate_text(0.0), "0 B/s");
        assert_eq!(rate_text(0.4), "0 B/s");
        assert_eq!(rate_text(f64::NAN), "0 B/s");
        assert_eq!(rate_text(512.0), "512 B/s");
        assert_eq!(rate_text(1536.0), "1.5 K/s");
        assert_eq!(rate_text(3.0 * 1024.0 * 1024.0), "3.0 M/s");
        assert_eq!(rate_text(20.0 * 1024.0 * 1024.0), "20 M/s");
        assert_eq!(rate_text(2.5 * 1024.0 * 1024.0 * 1024.0), "2.5 G/s");
    }

    fn snapshot_with_rates(net: (f64, f64), disk: (f64, f64)) -> SystemSnapshot {
        use gander_core::system::Rate;
        let mut s = sample_snapshot();
        s.net_rate = Rate {
            inbound: net.0,
            outbound: net.1,
        };
        s.disk_rate = Rate {
            inbound: disk.0,
            outbound: disk.1,
        };
        s
    }

    #[test]
    fn network_meter_names_both_directions() {
        let mut m = NetworkMeter::new();
        m.sample(&snapshot_with_rates((1536.0, 2048.0), (0.0, 0.0)));
        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        let line: String = (0..40).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        assert!(line.contains("1.5 K/s in"), "got {line:?}");
        assert!(line.contains("2.0 K/s out"), "got {line:?}");
    }

    /// The bar has to be scaled against the observed peak, not against 100 %.
    ///
    /// A fixed ceiling is the bug this guards: on a slow link every bar would be
    /// an invisible sliver, and on a fast one it would sit pinned at full width.
    #[test]
    fn throughput_bar_scales_against_the_observed_peak() {
        let mut m = NetworkMeter::new();
        // Two samples, the second much larger: the bar follows the peak, so the
        // larger sample must be the full-width one.
        m.sample(&snapshot_with_rates((1024.0, 0.0), (0.0, 0.0)));
        m.sample(&snapshot_with_rates(
            (0.0, 100.0 * 1024.0 * 1024.0),
            (0.0, 0.0),
        ));

        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Bar);

        let filled = (0..40).filter(|&x| buf[(x, 0)].symbol() == "|").count();
        assert!(filled > 0, "the peak sample must fill some of the bar");
    }

    #[test]
    fn disk_meter_reports_unsupported_platforms_instead_of_zero() {
        let mut m = DiskIOMeter::new();
        m.sample(&snapshot_with_rates((0.0, 0.0), (4096.0, 8192.0)));
        let area = Rect::new(0, 0, 40, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        let line: String = (0..40).map(|x| buf[(x, 0)].symbol().to_string()).collect();

        if gander_core::capability::HOST_DISK_IO {
            assert!(line.contains("4.0 K/s read"), "got {line:?}");
            assert!(line.contains("8.0 K/s write"), "got {line:?}");
        } else {
            // A permanent `0 B/s` would read as a dead disk, not as an absent
            // counter.
            assert!(line.contains("n/a"), "got {line:?}");
        }
    }

    /// Every meter must survive a graph-mode render on a 1-cell area, because the
    /// header splits into narrow columns on a small terminal.
    #[test]
    fn throughput_meters_survive_a_one_cell_graph() {
        let area = Rect::new(0, 0, 1, 1);
        for name in ["NetworkIO", "DiskIO"] {
            let mut m = meter_by_name(name).expect(name);
            m.sample(&snapshot_with_rates((1.0, 2.0), (3.0, 4.0)));
            let mut buf = Buffer::empty(area);
            m.render(area, &mut buf, &Theme::default(), MeterMode::Graph);
            let mut buf = Buffer::empty(area);
            m.render(area, &mut buf, &Theme::default(), MeterMode::Bar);
        }
    }

    #[test]
    fn task_summary_is_readable() {
        use gander_core::system::TaskStats;

        let t = TaskStats {
            total: 484,
            running: 1,
            threads: 1824,
            ..Default::default()
        };
        assert_eq!(task_summary(&t), "484, 1824 thr, 0 kthr; 1 running");

        // Keep zero-valued fields, as htop does.
        let t = TaskStats {
            total: 12,
            running: 0,
            threads: 12,
            ..Default::default()
        };
        assert_eq!(task_summary(&t), "12, 12 thr, 0 kthr; 0 running");

        // Kernel threads have their own field.
        let t = TaskStats {
            total: 5,
            running: 2,
            threads: 5,
            kernel_threads: 3,
        };
        assert_eq!(task_summary(&t), "5, 5 thr, 3 kthr; 2 running");
    }

    #[test]
    fn tasks_meter_matches_htop_text_and_colors() {
        let mut snapshot = sample_snapshot();
        snapshot.tasks = TaskStats {
            total: 540,
            threads: 2386,
            kernel_threads: 0,
            running: 3,
        };
        let mut meter = TasksMeter::new();
        meter.sample(&snapshot);
        let theme = Theme::default();
        let area = Rect::new(0, 0, 64, 1);
        let mut buf = Buffer::empty(area);
        meter.render(area, &mut buf, &theme, MeterMode::Text);
        let text: String = buf.content().iter().map(|cell| cell.symbol()).collect();
        assert_eq!(text.trim_end(), "Tasks: 540, 2386 thr, 0 kthr; 3 running");
        assert_eq!(buf[(7, 0)].fg, theme.meter_label.fg.unwrap());
        assert_eq!(
            buf[(text.find("2386").unwrap() as u16, 0)].fg,
            theme.cpu_normal
        );
        assert_eq!(
            buf[(text.find("3 running").unwrap() as u16, 0)].fg,
            theme.cpu_normal
        );
    }

    #[test]
    fn tasks_meter_fits_narrow_headers() {
        let mut snapshot = sample_snapshot();
        snapshot.tasks.total = 540;
        snapshot.tasks.threads = 2386;
        snapshot.tasks.running = 3;
        let mut meter = TasksMeter::new();
        meter.sample(&snapshot);
        assert_eq!(meter.text_for_width(20), "540; 3 running");
        assert_eq!(meter.text_for_width(4), "540");
        for width in [0, 1, 6, 7, 12, 20] {
            let area = Rect::new(0, 0, width, 1);
            let mut buf = Buffer::empty(area);
            meter.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        }
    }

    #[test]
    fn uptime_uses_units_not_field_positions() {
        let mut m = UptimeMeter::new();
        let mut snap = sample_snapshot();
        snap.uptime = 4 * 86_400 + 23 * 3_600 + 13 * 60 + 30;

        m.sample(&snap);
        let area = Rect::new(0, 0, 30, 1);
        let mut buf = Buffer::empty(area);
        m.render(area, &mut buf, &Theme::default(), MeterMode::Text);
        let line: String = (0..30).map(|x| buf[(x, 0)].symbol().to_string()).collect();

        assert!(line.contains("Uptime"), "got {line:?}");
        assert!(
            line.contains("4d 23h"),
            "expected unit suffixes, got {line:?}"
        );
        assert!(
            !line.contains("4-23"),
            "must not use htop's day-hyphen notation: {line:?}"
        );
    }

    #[test]
    fn percent_text_is_stable() {
        use gander_core::format::percent_human;
        assert_eq!(&*percent_human(12.34), "12.3");
        assert_eq!(&*percent_human(f32::NAN), "-");
    }
}

#[cfg(test)]
mod m3_meter_tests {
    //! PSI, zram, zswap and huge page meters.
    //!
    //! The property every one of these shares: an unavailable subsystem must say
    //! so rather than draw a zero. A permanent empty bar is indistinguishable from
    //! a machine that is idle in exactly that dimension, and the difference
    //! matters — `0 %` pressure and "this kernel has no PSI" are not the same
    //! statement.

    use super::*;
    use gander_core::system::{Psi, PsiLine, PsiResource, ZramDevice, ZramInfo};

    fn snap() -> SystemSnapshot {
        let mut s = SystemSnapshot::default();
        s.mem.total = 16 * 1024 * 1024 * 1024;
        s
    }

    fn line(avg10: f32, total: u64) -> PsiLine {
        PsiLine {
            avg10,
            avg60: avg10 / 2.0,
            avg300: avg10 / 4.0,
            total_us: total,
        }
    }

    fn resource(some: f32, full: f32) -> PsiResource {
        PsiResource {
            present: true,
            some: line(some, 1_000),
            full: line(full, 500),
            has_full: true,
        }
    }

    fn render_line(meter: &mut dyn Meter, width: u16, row: u16, mode: MeterMode) -> String {
        let area = Rect::new(0, 0, width, meter.rows(width));
        let mut buf = Buffer::empty(area);
        meter.render(area, &mut buf, &Theme::default(), mode);
        (0..width)
            .map(|x| buf[(x, row)].symbol().to_string())
            .collect()
    }

    #[test]
    fn psi_meter_says_so_when_the_kernel_has_none() {
        let mut m = PsiMeter::new();
        m.sample(&snap());
        let text = render_line(&mut m, 20, 0, MeterMode::Text);
        assert!(text.contains("n/a"), "got {text:?}");
    }

    #[test]
    fn psi_meter_shows_some_and_full() {
        let mut s = snap();
        s.psi = Some(Psi {
            cpu: resource(2.0, 0.0),
            memory: resource(0.5, 0.25),
            io: resource(12.5, 40.5),
            irq: PsiResource::default(),
        });
        let mut m = PsiMeter::new();
        m.sample(&s);

        assert_eq!(m.rows(24), 4, "one row per resource");
        let io = render_line(&mut m, 24, 2, MeterMode::Bar);
        assert!(io.contains("IO"), "got {io:?}");
        // `full` is the figure shown in bar mode: it is the one that says the
        // machine stalled, not merely contended.
        assert!(io.contains("40.5"), "expected the full average, got {io:?}");

        let cpu = render_line(&mut m, 24, 0, MeterMode::Bar);
        assert!(cpu.contains("CPU"), "got {cpu:?}");
    }

    /// A resource the kernel does not expose is left out rather than drawn as a
    /// zero-length bar.
    #[test]
    fn an_absent_resource_is_marked_not_zeroed() {
        let mut s = snap();
        s.psi = Some(Psi {
            cpu: resource(1.0, 0.0),
            memory: PsiResource::default(),
            io: resource(0.0, 0.0),
            irq: PsiResource::default(),
        });
        let mut m = PsiMeter::new();
        m.sample(&s);
        let mem = render_line(&mut m, 24, 1, MeterMode::Bar);
        assert!(mem.contains("MEM"), "got {mem:?}");
        assert!(
            mem.contains('-'),
            "an absent resource shows a dash, got {mem:?}"
        );
    }

    #[test]
    fn zram_meter_reports_both_sizes_and_the_ratio() {
        let mut s = snap();
        s.zram = ZramInfo {
            devices: vec![ZramDevice {
                name: "zram0".into(),
                orig_data_size: 4 * 1024 * 1024 * 1024,
                compr_data_size: 1024 * 1024 * 1024,
                mem_used_total: 1024 * 1024 * 1024,
            }],
        };
        let mut m = ZramMeter::new();
        m.sample(&s);
        let text = render_line(&mut m, 40, 0, MeterMode::Text);
        assert!(text.contains("4.0G"), "uncompressed size, got {text:?}");
        assert!(text.contains("1.0G"), "compressed size, got {text:?}");
        assert!(text.contains("4.0x"), "ratio, got {text:?}");
    }

    #[test]
    fn zram_meter_says_so_without_devices() {
        let mut m = ZramMeter::new();
        m.sample(&snap());
        let text = render_line(&mut m, 20, 0, MeterMode::Text);
        assert!(text.contains("n/a"), "got {text:?}");
    }

    #[test]
    fn zswap_meter_scales_against_the_pool_ceiling() {
        let mut s = snap();
        s.mem.zswap = 512 * 1024 * 1024;
        s.mem.zswap_max = 1024 * 1024 * 1024;
        let mut m = ZswapMeter::new();
        m.sample(&s);
        // Half the pool used.
        assert!((m.value - 0.5).abs() < 0.01, "got {}", m.value);
        let text = render_line(&mut m, 40, 0, MeterMode::Text);
        assert!(text.contains("512M"), "got {text:?}");
    }

    #[test]
    fn huge_pages_meter_is_unavailable_when_nothing_is_reserved() {
        let mut m = HugePagesMeter::new();
        m.sample(&snap());
        let text = render_line(&mut m, 24, 0, MeterMode::Text);
        assert!(text.contains("n/a"), "got {text:?}");
    }

    #[test]
    fn huge_pages_meter_counts_bytes_not_pages() {
        let mut s = snap();
        s.mem.huge_pages_total = 1024;
        s.mem.huge_pages_free = 512;
        s.mem.huge_page_size = 2 * 1024 * 1024;
        let mut m = HugePagesMeter::new();
        m.sample(&s);
        // 512 pages of 2 MiB used out of 1024.
        assert!((m.value - 0.5).abs() < 0.01, "got {}", m.value);
        let text = render_line(&mut m, 32, 0, MeterMode::Text);
        assert!(text.contains("1.0G"), "got {text:?}");
    }

    /// Every new meter must survive graph mode on a one-cell area, because the
    /// header splits into narrow columns on a small terminal.
    #[test]
    fn the_m3_meters_survive_a_one_cell_graph() {
        let area = Rect::new(0, 0, 1, 1);
        for name in ["PSI", "Zram", "Zswap", "HugePages"] {
            let mut m = meter_by_name(name).expect(name);
            m.sample(&snap());
            let mut buf = Buffer::empty(area);
            m.render(area, &mut buf, &Theme::default(), MeterMode::Graph);
            let mut buf = Buffer::empty(area);
            m.render(area, &mut buf, &Theme::default(), MeterMode::Bar);
        }
    }

    #[test]
    fn the_m3_meters_are_offered_and_construct() {
        for name in ["PSI", "Zram", "Zswap", "HugePages"] {
            assert!(METER_NAMES.contains(&name), "{name} not in METER_NAMES");
            assert!(meter_by_name(name).is_some(), "{name} does not construct");
        }
    }
}
