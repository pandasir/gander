use super::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PgUp,
    PgDn,
    Tab,
    BackTab,
    Enter,
    Esc,
    Backspace,
    Delete,
    /// `Shift+Left` / `Shift+Right`: move the header meter cursor.
    HeaderPrev,
    HeaderNext,
    F(u8),
}

// ---------------------------------------------------------------------------
// Field rendering
// ---------------------------------------------------------------------------

/// Column widths in cells.
///
/// Two things happen here, and the second one is why horizontal scrolling works
/// at all.
///
/// 1. Every field has a fixed width except the last (normally Command), which
///    absorbs the slack so the table fills the terminal.
///
/// 2. The last column is then widened to fit `widest_last_cell`, the longest
///    value actually present in it. Without this step the table could never be
///    wider than the screen: the absorbed width is bounded by
///    `total - fixed`, so `total_width` was always `<= area.width`, the
///    `total_width - area.width` clamp below always produced 0, and `Left`/`Right`
///    changed `h_offset` while the renderer threw it away. A long command line
///    was silently cut at the screen edge with no way to reach the rest of it.
///
/// `MAX_EXPAND` therefore only bounds how much *empty* slack a very wide terminal
/// hands to the last column. The measured content is not capped by it, because
/// capping it is precisely what hid the text.
pub(super) fn column_widths(fields: &[Field], total: u16, widest_last_cell: u16) -> Vec<u16> {
    // Longest stretch the last column takes purely because the terminal is wide,
    // before any measured content is considered.
    const MAX_EXPAND: u16 = 120;

    let mut widths: Vec<u16> = fields.iter().map(|f| default_width(*f)).collect();
    let fixed: u16 = widths.iter().sum();
    if let Some(last) = widths.last_mut() {
        let slack = total.saturating_sub(fixed).min(MAX_EXPAND);
        *last = last
            .saturating_add(slack)
            .max(6)
            // The measured width wins when it is larger: that is the whole point.
            .max(widest_last_cell);
    }
    widths
}

/// How wide a cell of `field` is when rendered, ignoring the rest of the row.
///
/// Only the last column can scroll, so this is asked of the Command column; the
/// helper is written against a field rather than hardcoding `Field::Comm` so a
/// configuration that ends with, say, `CGROUP` still measures something sane.
pub(super) fn cell_width(row: &Row, field: Field, prefix: &str) -> u16 {
    // A command line is a few hundred cells at most in practice. The cap keeps
    // the sum of all column widths from overflowing `u16`, and stops one absurd
    // `/proc/<pid>/cmdline` from letting `Right` scroll into empty space.
    const MAX_LAST_CELL: u16 = 1000;

    // Control characters are painted as one cell each (`put_str` sanitises them),
    // so counting chars is the right measure rather than counting bytes.
    let text = match field {
        Field::Comm => row.display_command(),
        _ => return 0,
    };
    let n = prefix.chars().count() + text.chars().count();
    u16::try_from(n).unwrap_or(MAX_LAST_CELL).min(MAX_LAST_CELL)
}

pub(super) fn default_width(field: Field) -> u16 {
    match field {
        Field::Pid => 7,
        Field::Ppid | Field::Pgrp => 7,
        Field::Comm => 16,
        Field::State => 2,
        Field::User => 10,
        Field::Priority | Field::Nice => 4,
        Field::PercentCpu | Field::PercentNormCpu | Field::PercentMem => 6,
        Field::Time => 9,
        Field::Elapsed => 10,
        Field::VirtMem | Field::ResMem => 6,
        Field::Nlwp => 5,
        Field::Processor => 4,
        Field::MinFlt | Field::MajFlt => 8,
        // A cgroup path is long and mostly identical between processes; the
        // container id is what distinguishes them, so CGROUP gets a readable
        // slice rather than the whole path and CONTAINER fits `runtime:` plus a
        // 12-character id. CGROUP is the narrower of the two: `CONTAINER` is the
        // column that actually distinguishes rows, and the path is context.
        #[cfg(target_os = "linux")]
        Field::Cgroup => 20,
        #[cfg(target_os = "linux")]
        Field::Container => 22,
        // Same width as RES/VIRT: these are byte counts formatted by
        // `bytes_human`, which tops out at 6 cells (`1023.9G`).
        #[cfg(target_os = "linux")]
        Field::Pss | Field::Epss | Field::Private | Field::Swap => 6,
        #[cfg(target_os = "linux")]
        Field::GpuPercent => 6,
        #[cfg(target_os = "linux")]
        Field::GpuTime => 9,
        // `100.0` at worst, which is 5 cells plus the `%` that
        // `percent_human` appends.
        #[cfg(target_os = "linux")]
        Field::CpuDelayPercent | Field::IoDelayPercent | Field::SwapDelayPercent => 6,
        _ => 8,
    }
}

/// Render one field to text. Formatting happens here, never during a scan.
pub fn render_field(
    row: &Row,
    field: Field,
    snapshot: &SystemSnapshot,
    users: &mut gander_core::users::Users,
) -> String {
    if !row.availability.field(field).is_available() {
        return "-".into();
    }
    match field {
        Field::Pid => row.pid.to_string(),
        Field::Ppid => row.ppid.to_string(),
        Field::Pgrp => row.pgrp.to_string(),
        Field::Comm => row.display_command().to_string(),
        Field::State => (row.state as char).to_string(),
        Field::User if !row.uid_known() => "-".into(),
        Field::User => users.name(row.uid).to_string(),
        Field::Priority => row.priority.to_string(),
        Field::Nice => row.nice.to_string(),
        Field::PercentCpu => format::percent_human(row.percent_cpu).to_string(),
        Field::PercentNormCpu => {
            let cores = snapshot.cpu_count().max(1) as f32;
            format::percent_human(row.percent_cpu / cores).to_string()
        }
        Field::PercentMem => format::percent_human(row.percent_mem).to_string(),
        Field::Time => format::cpu_time_human(row.time_ticks, snapshot.clk_tck).to_string(),
        Field::Elapsed => format::duration_human(row.elapsed).to_string(),
        Field::VirtMem => format::bytes_human(row.virt).to_string(),
        Field::ResMem => format::bytes_human(row.res).to_string(),
        Field::Nlwp => row.nlwp.to_string(),
        Field::Processor => row.processor.to_string(),
        Field::MinFlt => row.min_flt.to_string(),
        Field::MajFlt => row.maj_flt.to_string(),
        Field::Session => dash_if_zero_u32(row.session),
        Field::Tty => tty_name(row.tty_nr),
        Field::Tpgid => {
            // `-1` is the kernel's "no foreground job", not a process group, so
            // it must not be printed as a number.
            if row.tpgid < 0 {
                "-".to_string()
            } else {
                row.tpgid.to_string()
            }
        }
        Field::StartTime => started_at(row, snapshot),
        Field::Tgid => row.tgid.to_string(),
        Field::SchedPolicy => sched_policy_name(row.sched_policy).to_string(),
        Field::ProcComm => row.comm.as_str().to_string(),
        Field::ProcExe => row.exe.as_deref().unwrap_or("-").to_string(),
        Field::Cwd => row.cwd.as_deref().unwrap_or("-").to_string(),
        // Linux-only fields. The `_` arm is still needed because `Field` is
        // `#[non_exhaustive]`, but every variant that can be *selected* on this
        // platform has an arm: a column that renders "-" for every row is a
        // setup-screen entry that does nothing.
        #[cfg(target_os = "linux")]
        Field::Cgroup => row.cgroup.as_deref().unwrap_or("-").to_string(),
        #[cfg(target_os = "linux")]
        Field::Container => match (&row.container_runtime, &row.container) {
            // An identified container: `docker:1f2e3d4c5b6a`.
            (Some(runtime), Some(id)) if !id.is_empty() && id.as_ref() != "?" => {
                let end = id.len().min(12);
                format!("{runtime}:{}", &id[..end])
            }
            // Known to be in a child container, but cgroup could not name it
            // (a container with its own cgroup namespace). Say so instead of
            // inventing an id.
            (Some(_), _) => "container:?".to_string(),
            _ => "-".to_string(),
        },
        // The PSS family. A `None` is "not read" or "not readable" (another
        // user's process without CAP_SYS_PTRACE), and both are `-`: a zero would
        // claim the process uses no memory, which is a different and wrong
        // statement. `Some(0)` does render `0B`, because that is a real answer.
        #[cfg(target_os = "linux")]
        Field::Pss => bytes_or_dash(row.pss),
        #[cfg(target_os = "linux")]
        Field::Epss => bytes_or_dash(row.epss),
        #[cfg(target_os = "linux")]
        Field::Private => bytes_or_dash(row.private),
        #[cfg(target_os = "linux")]
        Field::Swap => bytes_or_dash(row.swap_bytes),
        // GPU. A process with no DRM descriptor renders `-`, not `0.0`: it is not
        // using no GPU, it is not using the GPU at all, and those read differently
        // in a sorted list.
        #[cfg(target_os = "linux")]
        Field::GpuPercent => row
            .gpu_percent
            .map(|p| format::percent_human(p).to_string())
            .unwrap_or_else(|| "-".into()),
        #[cfg(target_os = "linux")]
        Field::GpuTime => row
            .gpu_ns
            .map(|ns| format::duration_human(ns / 1_000_000_000).to_string())
            .unwrap_or_else(|| "-".into()),
        // Delay accounting. `-` for unread, and it is the common case: reading
        // these needs `CAP_NET_ADMIN`, which an ordinary `gander` does not have.
        #[cfg(target_os = "linux")]
        Field::CpuDelayPercent => opt_percent(row.cpu_delay_percent),
        #[cfg(target_os = "linux")]
        Field::IoDelayPercent => opt_percent(row.io_delay_percent),
        #[cfg(target_os = "linux")]
        Field::SwapDelayPercent => opt_percent(row.swap_delay_percent),
        _ => "-".to_string(),
    }
}

/// Render an optional percentage, with `-` for "not measured".
///
/// The same distinction `bytes_or_dash` makes, for the same reason: a delay of
/// `0.0%` is a measurement of a process that never waited, while `-` means the
/// figure was never obtained — usually because the kernel refused
/// `TASKSTATS` without `CAP_NET_ADMIN`. Showing `0.0%` there would claim every
/// process is waiting on nothing, which is exactly the condition the column
/// exists to detect.
#[cfg(target_os = "linux")]
pub(super) fn opt_percent(value: Option<f32>) -> String {
    value
        .map(|p| format::percent_human(p).to_string())
        .unwrap_or_else(|| "-".into())
}

/// Render an optional byte count, with `-` for "not read".
///
/// The distinction is the whole reason these columns carry `Option<u64>` rather
/// than `u64`: `Some(0)` is a measurement and renders `0B`, while `None` means the
/// figure was never obtained — another user's process without `CAP_SYS_PTRACE`, or
/// a column the sampler was not asked to fill. Rendering both as `0B` would turn
/// "we did not look" into a false claim about the process.
#[cfg(target_os = "linux")]
pub(super) fn bytes_or_dash(value: Option<u64>) -> String {
    value
        .map(|v| format::bytes_human(v).to_string())
        .unwrap_or_else(|| "-".into())
}

/// `0` is the "unknown" sentinel for the session-id fields, not a session id.
pub(super) fn dash_if_zero_u32(value: u32) -> String {
    if value == 0 {
        "-".to_string()
    } else {
        value.to_string()
    }
}

/// Render the controlling terminal from `/proc/<pid>/stat`'s `tty_nr`.
///
/// The kernel encodes the device in a `dev_t`-shaped integer, and the "encoded"
/// form libc and htop use is `major = (tty >> 8) & 0xfff`, `minor = (tty & 0xff) |
/// ((tty >> 12) & 0xfff00)`. `0` means no controlling terminal, which renders `?`
/// — the convention `ps` uses, and the one that distinguishes "a tty with minor 0"
/// from "no tty at all".
///
/// Only the common pseudo-terminal range is decoded: `tty*(4)` is major 136, where
/// minor `N` is `/dev/pts/N`; anything else shows the raw `major:minor` pair rather
/// than a name this code invented.
pub(super) fn tty_name(tty_nr: i64) -> String {
    if tty_nr == 0 {
        return "?".to_string();
    }
    tty_name_platform(tty_nr)
}

/// Linux: decode the encoded `dev_t` that `/proc/<pid>/stat` field 7 carries.
///
/// The kernel's "new" encoding is `major = (dev >> 8) & 0xfff`, `minor = (dev &
/// 0xff) | ((dev >> 12) & 0xfff00)`. Only the two common ranges get a name;
/// anything else shows `major:minor` rather than a path this code invented.
#[cfg(target_os = "linux")]
pub(super) fn tty_name_platform(tty_nr: i64) -> String {
    let tty = tty_nr as u64;
    let major = (tty >> 8) & 0xfff;
    let minor = (tty & 0xff) | ((tty >> 12) & 0xfff00);
    match major {
        136 => format!("pts/{minor}"),
        4 => format!("tty{minor}"),
        _ => format!("{major}:{minor}"),
    }
}

/// macOS: `e_tdev` is already a `dev_t`, and the OS ships the name table.
///
/// `devname(3)` is the authority here — it knows `ttys000`, `console` and the
/// rest, which no bit-fiddling in this file would get right. It returns NULL for
/// a device it has no name for, and the raw number is shown instead.
#[cfg(target_os = "macos")]
pub(super) fn tty_name_platform(tty_nr: i64) -> String {
    // SAFETY: `devname` reads a static name table; the returned pointer is either
    // NULL or a NUL-terminated string owned by libc.
    let ptr = unsafe { libc::devname(tty_nr as libc::dev_t, libc::S_IFCHR) };
    if ptr.is_null() {
        return format!("{tty_nr:#x}");
    }
    // SAFETY: non-null means a NUL-terminated string.
    let name = unsafe { std::ffi::CStr::from_ptr(ptr) }.to_string_lossy();
    if name.is_empty() {
        format!("{tty_nr:#x}")
    } else {
        name.into_owned()
    }
}

/// FreeBSD: `ki_tdev` is a real `dev_t` and `devname_r(3)` knows the names.
///
/// The value has already been normalised to `0` for "no terminal" by the sampler,
/// so the only question here is whether the OS has a name for the device. A
/// `dev_t` that resolves to nothing (a pty whose master is gone) prints the raw
/// number rather than an empty cell.
#[cfg(target_os = "freebsd")]
pub(super) fn tty_name_platform(tty_nr: i64) -> String {
    let mut buf = [0 as libc::c_char; 128];
    // SAFETY: `buf` is 128 bytes, its length is passed, and `devname_r` writes a
    // NUL-terminated name into it or returns NULL.
    let ptr = unsafe {
        libc::devname_r(
            tty_nr as libc::dev_t,
            libc::S_IFCHR,
            buf.as_mut_ptr(),
            buf.len() as libc::c_int,
        )
    };
    if ptr.is_null() {
        return format!("{tty_nr:#x}");
    }
    // SAFETY: a non-null return points into `buf`.
    let name = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    if name.is_empty() {
        format!("{tty_nr:#x}")
    } else {
        name.into_owned()
    }
}

/// Platforms with neither a `dev_t` in `stat` nor `devname(3)`: show the value.
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
pub(super) fn tty_name_platform(tty_nr: i64) -> String {
    tty_nr.to_string()
}

/// Wall-clock start time.
///
/// `starttime` means two different things per platform, and both are handled here
/// rather than by making one backend lie:
///
/// * Linux stores field 22 of `/proc/<pid>/stat` — **ticks since boot**. It is the
///   PID-reuse key, so it stays in ticks, and the wall clock is `boot + ticks/HZ`.
/// * macOS stores `pbi_start_tvsec * 1e6` — **microseconds since the epoch**. That
///   is already an absolute time, and adding the derived boot time again would put
///   every process a machine-uptime in the future.
/// * FreeBSD stores `ki_start` the same way, so it shares macOS's arm.
///
/// The platform switch is a compile-time `cfg` rather than a runtime flag because
/// `starttime`'s units are fixed by the backend that fills it.
pub(super) fn started_at(_row: &Row, _snapshot: &SystemSnapshot) -> String {
    let at = started_at_unix(_row, _snapshot);
    match at {
        Some(secs) => local_datetime(secs),
        None => "-".to_string(),
    }
}

#[cfg(target_os = "linux")]
pub(super) fn started_at_unix(row: &Row, snapshot: &SystemSnapshot) -> Option<i64> {
    if snapshot.clk_tck == 0 {
        return None;
    }
    let start_secs = row.starttime / snapshot.clk_tck;
    let boot = now_unix_secs().saturating_sub(snapshot.uptime);
    Some(boot.saturating_add(start_secs) as i64)
}

/// macOS: `starttime` is already epoch microseconds, not ticks since boot.
#[cfg(target_os = "macos")]
pub(super) fn started_at_unix(row: &Row, _snapshot: &SystemSnapshot) -> Option<i64> {
    if row.starttime == 0 {
        return None;
    }
    Some((row.starttime / 1_000_000) as i64)
}

/// FreeBSD: `ki_start` is already an absolute `timeval`, so `starttime` carries
/// epoch microseconds exactly as it does on macOS.
///
/// The units are shared with macOS but the *source* is not: macOS multiplies
/// `pbi_start_tvsec` by a million and drops the microseconds (its `pbi_start_tvusec`
/// is available but the identity key only needs seconds), while FreeBSD keeps the
/// full `ki_start.tv_usec`. Both are absolute, so the same division applies and no
/// boot time is added — adding one would push every process a machine-uptime into
/// the future.
#[cfg(target_os = "freebsd")]
pub(super) fn started_at_unix(row: &Row, _snapshot: &SystemSnapshot) -> Option<i64> {
    if row.starttime == 0 {
        return None;
    }
    Some((row.starttime / 1_000_000) as i64)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "freebsd")))]
pub(super) fn started_at_unix(_row: &Row, _snapshot: &SystemSnapshot) -> Option<i64> {
    None
}

/// `YYYY-MM-DD HH:MM:SS` in the local time zone.
///
/// Reuses the civil-date arithmetic the `Date` and `Clock` meters already carry,
/// including the DST-aware offset, so a `STARTTIME` column agrees with the clock in
/// the header instead of silently being UTC.
pub(super) fn local_datetime(unix_secs: i64) -> String {
    let local = unix_secs.saturating_add(local_offset_secs());
    let days = local.div_euclid(86_400);
    let day = local.rem_euclid(86_400);
    let (y, mo, d) = civil_from_days(days);
    // A sanity bound, so a bogus boot time cannot print year 16810.
    if !(1970..=9999).contains(&y) {
        return "-".to_string();
    }
    format!(
        "{y:04}-{mo:02}-{d:02} {:02}:{:02}:{:02}",
        day / 3600,
        (day % 3600) / 60,
        day % 60
    )
}

pub(super) fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Seconds east of UTC for the local time zone, right now.
///
/// The same `localtime_r` round trip `meters_impl` uses, re-read on every call so
/// a long-running gander crosses a DST boundary correctly.
#[cfg(unix)]
pub(super) fn local_offset_secs() -> i64 {
    let t = now_unix_secs() as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `localtime_r` writes one `struct tm` through the pointer and reads
    // the scalar time; both are valid for the call.
    let filled = unsafe { libc::localtime_r(&t, tm.as_mut_ptr()) };
    if filled.is_null() {
        return 0;
    }
    // SAFETY: a non-null return means the struct was filled.
    unsafe { tm.assume_init() }.tm_gmtoff
}

#[cfg(not(unix))]
pub(super) fn local_offset_secs() -> i64 {
    0
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 to Y/M/D.
pub(super) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + i64::from(m <= 2), m, d)
}

/// `sched_policy` decoded to the name `ps -o policy` prints.
/// What `s` should say about ptrace permission, on this platform.
///
/// Linux keeps the answer in `/proc/sys/kernel/yama/ptrace_scope`, and the value
/// matters enough to be worth reading rather than describing in the abstract:
///
/// * `0` — unrestricted; `strace -p` works on any process of yours.
/// * `1` — the default on most distributions: only children may be traced, so
///   attaching to an existing process fails with `EPERM` for every pid on the
///   machine, including your own.
/// * `2` — admin-only.
/// * `3` — no tracing at all.
///
/// The file is absent on kernels built without `CONFIG_SECURITY_YAMA`, which is a
/// different answer from any of the numbers and is said in words.
///
/// macOS and FreeBSD get a one-line note instead: macOS needs SIP disabled (a
/// reboot, not a setting) and FreeBSD's `truss` needs the same privileges as
/// `strace` without the yama layer on top.
pub(super) fn ptrace_scope_note() -> Vec<String> {
    let mut out = vec![
        "Tracing needs ptrace permission: the process must be yours, or you need".to_string(),
        "CAP_SYS_PTRACE (root).".to_string(),
    ];

    #[cfg(target_os = "linux")]
    {
        out.push(String::new());
        match std::fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope") {
            Ok(text) => {
                let value = text.trim();
                out.push(format!("yama/ptrace_scope = {value}"));
                match value {
                    "0" => {
                        out.push("  Unrestricted: attaching to your own processes works.".into())
                    }
                    "1" => {
                        out.push("  Restricted: only *child* processes may be traced, so".into());
                        out.push(
                            "  attaching to an existing pid fails with EPERM even when".into(),
                        );
                        out.push("  it is your own. Either run the program under strace".into());
                        out.push("    strace -f <command>".into());
                        out.push("  or raise the limit for this boot:".into());
                        out.push("    sudo sysctl -w kernel.yama.ptrace_scope=0".into());
                    }
                    "2" => out.push("  Admin-only: needs CAP_SYS_PTRACE for any attach.".into()),
                    "3" => out.push("  Tracing is disabled entirely on this kernel.".into()),
                    other => out.push(format!("  (unrecognised value {other})")),
                }
            }
            Err(_) => {
                out.push(
                    "yama/ptrace_scope is absent, so the kernel has no yama restriction".into(),
                );
                out.push("  and only the usual ownership/CAP_SYS_PTRACE rules apply.".into());
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        out.push(String::new());
        out.push("On macOS, `dtruss` needs SIP disabled (csrutil disable, then reboot).".into());
        out.push(
            "That is a system-wide security setting, not something gander can ask for.".into(),
        );
    }

    #[cfg(target_os = "freebsd")]
    {
        out.push(String::new());
        out.push("truss(1) is in the base system; it needs the same privileges as strace".into());
        out.push("and has no additional restriction layer to configure.".into());
    }

    out
}

///
/// The numbers are the kernel's `SCHED_*` constants and are the same on both
/// platforms in the range that matters; the fallback prints the raw value rather
/// than hiding a policy this build does not know.
pub(super) fn sched_policy_name(policy: u8) -> &'static str {
    match policy {
        0 => "other",
        1 => "fifo",
        2 => "rr",
        3 => "batch",
        5 => "idle",
        6 => "deadline",
        _ => "?",
    }
}

/// Mark the table's header row when it is scrolled off either edge.
///
/// Without this, scrolling right far enough leaves a blank header row, which
/// looks like a rendering fault rather than "there is more table to the left".
/// The markers overwrite one header cell each, which is why they are only drawn
/// while that edge is actually off screen.
pub(super) fn draw_scroll_edges(
    buf: &mut Buffer,
    area: Rect,
    more_left: bool,
    more_right: bool,
    theme: &Theme,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    if more_left {
        crate::meters::put_str(buf, area.x, area.y, "‹", theme.column_header, 1);
    }
    if more_right {
        crate::meters::put_str(
            buf,
            area.right().saturating_sub(1),
            area.y,
            "›",
            theme.column_header,
            1,
        );
    }
}

pub(super) fn fit(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    while out.chars().count() < width {
        out.push(' ');
    }
    out
}

pub(super) fn pad_right(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    while out.chars().count() < width {
        out.push(' ');
    }
    out
}

/// The environment of `pid`, as `KEY=value` lines.
///
/// `None` means "not read" — the process is another user's, or the platform has
/// no such interface — and the caller shows the reason with
/// [`env_unavailable_reason`].
#[cfg(target_os = "linux")]
pub(super) fn env_of(pid: gander_core::Pid) -> Option<Vec<String>> {
    read_limited(&format!("/proc/{pid}/environ"), |bytes| {
        bytes
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect()
    })
}

/// FreeBSD: `sysctl(KERN_PROC_ENV)`, the same NUL-separated payload.
#[cfg(target_os = "freebsd")]
pub(super) fn env_of(pid: gander_core::Pid) -> Option<Vec<String>> {
    // No size query for this selector (it answers `ENOMEM` instead of a length),
    // so `ARG_MAX` is requested the way `ps` does.
    let raw = gander_core::freebsd::scan::proc_string(libc::KERN_PROC_ENV, pid, 256 * 1024)?;
    let lines: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect();
    (!lines.is_empty()).then_some(lines)
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub(super) fn env_of(_pid: gander_core::Pid) -> Option<Vec<String>> {
    None
}

pub(super) fn env_unavailable_reason() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "Another user's environment needs CAP_SYS_PTRACE (root)."
    }
    #[cfg(target_os = "freebsd")]
    {
        "Another user's environment needs root, and a process inside a jail is\
         not readable from outside it."
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        "macOS exposes the environment only through KERN_PROCARGS2, interleaved \
         with argv, and only for your own processes."
    }
}

/// The open file descriptors of `pid`, as `fd  path` lines.
#[cfg(target_os = "linux")]
pub(super) fn open_files_of(pid: gander_core::Pid) -> Option<Vec<String>> {
    let dir = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    Some(
        dir.filter_map(|e| e.ok())
            .map(|e| {
                let fd = e.file_name().to_string_lossy().into_owned();
                let target = std::fs::read_link(e.path())
                    .map(|t| t.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| "?".into());
                format!("{fd:>4}  {target}")
            })
            .collect(),
    )
}

/// FreeBSD: `sysctl(KERN_PROC_FILEDESC)` returns `struct kinfo_file` records.
///
/// Three details make this different from walking `/proc/<pid>/fd`, and each one
/// is a trap:
///
/// * **The records are variable-length.** The kernel truncates each one after the
///   `kf_path` field, so a real record is 376–408 bytes while `libc`'s
///   `kinfo_file` is 1392. The stride is the record's own `kf_structsize`, and a
///   check of `stride >= size_of::<kinfo_file>()` — the natural thing to write —
///   silently rejects every record and shows an empty panel.
/// * **`kf_path` is at a fixed offset (368) inside the record**, not at
///   `offset_of!(kinfo_file, kf_path)`, because everything after the record's end
///   was cut before `copyout`. Reading it through `libc`'s struct would read far
///   past the 384 bytes the kernel actually wrote.
/// * **Descriptors that are not files appear too.** `kf_fd` is `-1` for the cwd,
///   `-2` for the root directory, `-5` for the executable text and `-6` for the
///   controlling terminal. `procstat -f` prints all of them, and hiding them
///   would leave out exactly the entries a reader is looking for when a process
///   is stuck in a deleted directory.
#[cfg(target_os = "freebsd")]
pub(super) fn open_files_of(pid: gander_core::Pid) -> Option<Vec<String>> {
    /// `offsetof(struct kinfo_file, kf_path)` — the *truncated* record's end, not
    /// `libc`'s full struct. Verified against `procstat -f` on FreeBSD 14.5.
    const PATH_OFF: usize = 368;
    /// The smallest record that can still carry a path.
    const MIN_RECORD: usize = PATH_OFF + 1;

    let mut size = 0usize;
    let mut mib = [
        libc::CTL_KERN,
        libc::KERN_PROC,
        libc::KERN_PROC_FILEDESC,
        pid as i32,
    ];
    // SAFETY: a null buffer with a zero length asks for the size only.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as u32,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || size < MIN_RECORD {
        return None;
    }
    // Headroom: a process can open descriptors between the size query and the
    // read, and this selector genuinely reports a size (unlike ARGS/ENV).
    let mut buf = vec![0u8; size + 8192];
    let mut got = buf.len();
    // SAFETY: `buf` is `got` bytes and `got` is passed as its length.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            mib.len() as u32,
            buf.as_mut_ptr().cast(),
            &mut got,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || got == 0 {
        return None;
    }

    let mut out = Vec::new();
    let mut offset = 0usize;
    while offset + MIN_RECORD <= got {
        let i32_at = |o: usize| i32::from_ne_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
        let stride = i32_at(offset) as usize;
        if stride < MIN_RECORD || offset + stride > got {
            break; // a short or overlong record: stop rather than misread
        }
        let fd = i32_at(offset + 8);
        let start = offset + PATH_OFF;
        let end = buf[start..offset + stride]
            .iter()
            .position(|b| *b == 0)
            .map(|e| start + e)
            .unwrap_or(offset + stride);
        let path = String::from_utf8_lossy(&buf[start..end]).into_owned();
        out.push(format!(
            "{fd:>4}  {}",
            if path.is_empty() { "-" } else { &path }
        ));
        offset += stride;
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub(super) fn open_files_of(_pid: gander_core::Pid) -> Option<Vec<String>> {
    None
}

pub(super) fn fd_unavailable_reason() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "Another user's descriptors need CAP_SYS_PTRACE (root)."
    }
    #[cfg(target_os = "freebsd")]
    {
        "Another user's descriptors need root."
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        "macOS has proc_pidinfo(PROC_PIDLISTFDS) plus proc_pidfdinfo, which is \
         not wired up here; use `lsof -p <pid>` meanwhile."
    }
}

/// `flock(2)`/`fcntl(2)` locks held by `pid`.
#[cfg(target_os = "linux")]
pub(super) fn file_locks_of(pid: gander_core::Pid) -> Option<Vec<String>> {
    read_limited("/proc/locks", |bytes| {
        let text = String::from_utf8_lossy(bytes);
        let pid_marker = format!(" {pid} ");
        text.lines()
            .filter(|l| l.contains(&pid_marker))
            .map(|l| l.to_string())
            .collect()
    })
}

/// FreeBSD has no `/proc/locks` and no `sysctl` that lists locks by owner; the
/// kernel's lock list is only reachable with `lsof`, which is a port.
#[cfg(target_os = "freebsd")]
pub(super) fn file_locks_of(_pid: gander_core::Pid) -> Option<Vec<String>> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub(super) fn file_locks_of(_pid: gander_core::Pid) -> Option<Vec<String>> {
    None
}

pub(super) fn locks_unavailable_reason() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "No locks are recorded for this process."
    }
    #[cfg(target_os = "freebsd")]
    {
        "FreeBSD does not expose the lock table: `/proc/locks` does not exist and \
         there is no `sysctl` for it. `lsof` (from ports) can show it."
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        "macOS does not expose a per-process lock table to unprivileged callers."
    }
}

/// Read a `/proc` file, refusing anything pathologically large.
///
/// Only the Linux arms use it, so it is gated with them rather than being dead
/// code on the other platforms.
#[cfg(target_os = "linux")]
pub(super) fn read_limited<T>(path: &str, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    // Guard against pathological files (environ can be large but bounded).
    if bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    Some(f(&bytes))
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

/// Draw the incremental search/filter prompt.
///
/// # Why this exists
///
/// The prompt was never drawn. `F3`, `F4` and every character typed went into
/// `App::input`, the filter was applied live, and the screen showed nothing —
/// so a filter that hid every row looked like a bug in the sampler, and there
/// was no way to see what was being typed or that a filter was active at all.
/// It is drawn on the table's own first row rather than as a separate line,
/// because the process list has no spare row and htop's prompt occupies the
/// same space.
pub(super) fn draw_prompt(area: Rect, buf: &mut Buffer, theme: &Theme, input: &Input) {
    if !input.active || area.height == 0 || area.width == 0 {
        return;
    }
    let label = match input.kind {
        InputKind::Search => "Search: ",
        InputKind::Filter => "Filter: ",
        InputKind::None => return,
    };

    // Clear the row first: the prompt sits on top of the column header, and
    // leaving the header text visible behind a short query makes the prompt read
    // as `PID USER Search: ng`.
    for x in area.x..area.right() {
        if let Some(cell) = buf.cell_mut((x, area.y)) {
            cell.set_char(' ');
            cell.set_style(theme.header);
        }
    }

    let mut text = String::from(label);
    text.push_str(&input.buffer);

    // A cursor block after the last character, so an empty prompt is visibly
    // waiting for input instead of looking like a static label.
    let cursor_x = area.x + text.chars().count() as u16;
    crate::meters::put_str(buf, area.x, area.y, &text, theme.header_value, area.width);
    if cursor_x < area.right() {
        if let Some(cell) = buf.cell_mut((cursor_x, area.y)) {
            cell.set_char(' ');
            cell.set_style(theme.header_value);
        }
    }
}

pub(super) fn draw_help(area: Rect, buf: &mut Buffer, theme: &Theme) {
    // Every binding that has a handler belongs here. `L`, `H`, `O`, `Z`, `b`, `s`
    // and the navigation keys were missing, so the only way to find them was
    // `docs/KEYS.md` — which is not on the machine the user is looking at.
    let lines = [
        "gander — keys",
        "",
        "  F1 h ?   help            F2       setup",
        "  F3 /     search          F4 \\     filter",
        "  F5 t     tree view       F6        sort picker",
        "  I        reverse sort    < > .     cycle sort",
        "  F7 F8    nice -/+        F9 k     kill",
        "  Space    tag process     c        tag children",
        "  U        untag all       u         user picker",
        "  Up Down  move            PgUp PgDn  page",
        "  Home End g G  first/last row      Left Right  scroll sideways",
        "  Tab      next tab        Shift-Tab  previous tab",
        "  L        layout          m         meter mode",
        "  B V      sidebars        + - *     tree folds",
        "  K        toggle kernel threads   H   toggle thread rows",
        "  O        hide containers   Shift-Left/Right  move meter cursor",
        "  a        affinity        i        I/O priority",
        "  e        environment     w        command line",
        "  l        open files      x        file locks",
        "  Z        security ctx    s        trace (explains itself)",
        "  b        backtrace       [ ]       slower/faster",
        "  F10 q    quit",
        "",
        "Filter terms are fixed strings, case-insensitive, separated by |.",
    ];
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme.dialog_border)
        .title(span_title("Help", theme));
    let inner = block.inner(area);
    Widget::render(block, area, buf);
    let para = Paragraph::new(lines.join("\n")).style(theme.row_normal);
    ratatui::widgets::Widget::render(para, inner, buf);
}

pub fn span_title<'a>(text: &'a str, theme: &Theme) -> ratatui::text::Span<'a> {
    ratatui::text::Span::styled(text, theme.dialog_title)
}

pub(super) fn draw_info(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    title: &str,
    lines: &[String],
    scroll: usize,
) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme.dialog_border)
        .title(span_title(title, theme));
    let inner = block.inner(area);
    ratatui::widgets::Widget::render(block, area, buf);

    let visible = inner.height as usize;
    let text: Vec<Line> = lines
        .iter()
        .skip(scroll)
        .take(visible)
        .map(|l| Line::from(l.clone()))
        .collect();
    let para = Paragraph::new(text).style(theme.row_normal);
    ratatui::widgets::Widget::render(para, inner, buf);
}

pub(super) fn draw_signal_picker(
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    targets: &[ProcessTarget],
    cursor: usize,
) {
    let w = 40.min(area.width);
    let h = (gander_core::action::SIGNALS.len() as u16 + 4).min(area.height);
    let rect = Rect::new(
        area.x + (area.width.saturating_sub(w)) / 2,
        area.y + (area.height.saturating_sub(h)) / 2,
        w,
        h,
    );
    Widget::render(Clear, rect, buf);
    let title = match targets {
        [target] => format!("Send signal to {}", target.pid),
        [] => "Send signal".to_string(),
        _ => format!("Send signal to {} processes", targets.len()),
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(theme.dialog_border)
        .title(span_title(&title, theme));
    let inner = block.inner(rect);
    ratatui::widgets::Widget::render(block, rect, buf);

    // Scroll so the cursor stays visible in a short terminal.
    let visible = inner.height as usize;
    let first = cursor.saturating_sub(visible.saturating_sub(1));

    let lines: Vec<Line> = gander_core::action::SIGNALS
        .iter()
        .enumerate()
        .skip(first)
        .take(visible.max(1))
        .map(|(i, (num, name))| {
            let marker = if i == cursor { ">" } else { " " };
            let text = format!("{marker} {num:>2}  {name}");
            if i == cursor {
                Line::styled(text, theme.panel_selected)
            } else {
                Line::from(text)
            }
        })
        .collect();
    let para = Paragraph::new(lines).style(theme.row_normal);
    ratatui::widgets::Widget::render(para, inner, buf);
}

#[allow(dead_code)]
pub(super) fn _style_helper(theme: &Theme) -> Style {
    theme.row_normal
}
