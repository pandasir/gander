//! Field identifiers, process row model, and presentation formatting.

mod field;
mod render;

pub use field::{Align, Field, FieldMeta, DEFAULT_COLUMNS};

use std::sync::Arc;

use crate::Pid;

/// A process name, bounded to avoid any heap allocation during a scan.
pub type CommBuf = arrayvec::ArrayString<64>;

/// Raw, monotonically increasing CPU tick counters for one process.
///
/// CPU percent can only be derived from two samples; see `docs/DESIGN.md` §3.5.
#[derive(Copy, Clone, Default, Debug)]
pub struct CpuTicks {
    /// `utime + stime` of the process, in clock ticks.
    pub proc: u64,
    /// System-wide total ticks across all CPUs at the same instant.
    pub total: u64,
}

bitflags_like::flags! {
    /// Properties of a row that affect rendering and filtering.
    pub struct RowFlags: u16 {
        const KERNEL_THREAD = 1 << 0;
        const USERLAND_THREAD = 1 << 1;
        const STALE_EXE = 1 << 2;
        const STALE_LIB = 1 << 3;
        const NEW = 1 << 4;
        const UNKNOWN_UID = 1 << 5;
    }
}

/// Internal shim: a tiny bitflags implementation, to avoid a dependency.
mod bitflags_like {
    macro_rules! flags {
        (
            $(#[$meta:meta])*
            pub struct $name:ident: $ty:ty {
                $(
                    const $flag:ident = $value:expr;
                )*
            }
        ) => {
            $(#[$meta])*
            #[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
            pub struct $name(pub $ty);

            impl $name {
                $(pub const $flag: $name = $name($value);)*

                pub const fn empty() -> Self { $name(0) }

                pub const fn contains(self, other: Self) -> bool {
                    (self.0 & other.0) == other.0
                }

                pub const fn intersects(self, other: Self) -> bool {
                    (self.0 & other.0) != 0
                }

                pub const fn insert(self, other: Self) -> Self {
                    $name(self.0 | other.0)
                }

                pub const fn remove(self, other: Self) -> Self {
                    $name(self.0 & !other.0)
                }

                pub const fn set(self, other: Self, on: bool) -> Self {
                    if on { self.insert(other) } else { self.remove(other) }
                }
            }
        };
    }

    pub(crate) use flags;
}

/// One process, as sampled during a single tick.
///
/// **Invariant: `Row` stores raw scalars and interned strings only.** Any
/// `String` produced by `format!` during a scan is a bug — see
/// `docs/DESIGN.md` §9.4. Human-readable text is produced by the renderer
/// through `crate::format`.
#[derive(Clone, Debug)]
pub struct Row {
    pub availability: crate::metrics::MetricAvailability,
    pub pid: Pid,
    pub ppid: Pid,
    pub pgrp: Pid,
    pub session: Pid,
    pub tty_nr: i64,
    /// The process group the controlling terminal is currently signalling.
    ///
    /// Equal to `pgrp` unless a job has the terminal in the foreground, which is
    /// the one distinction this column exists to show.
    ///
    /// `-1` is what the kernel reports when the terminal has no foreground job,
    /// and it is also what a thread row carries. The renderer shows `-` for it
    /// rather than the number: `-1` is a wire value, not a process group.
    pub tpgid: i64,
    /// Field 22 of `/proc/<pid>/stat`: cache key and PID-reuse detector.
    pub starttime: u64,
    /// Thread group id: the pid of the process this row belongs to.
    ///
    /// For a process this equals `pid`. For a thread it is the leader's pid,
    /// which is what lets the table nest threads under their process and keep
    /// the selection stable while thread enumeration is toggled.
    pub tgid: Pid,
    /// True when this row is a thread rather than a process.
    ///
    /// Kept separate from `RowFlags::USERLAND_THREAD` because that flag answers
    /// "is this a userland thread" for display purposes, while this answers a
    /// structural question the table has to get right.
    pub is_thread: bool,
    /// Identity of a thread row, unique across the whole table.
    ///
    /// For a process row this is `None` and `pid` is the identity. For a thread it
    /// is `Some`, because on macOS a thread has no pid of its own: `pth` handles
    /// are 64-bit (95% exceed `u32`) and are *not* globally unique (every process
    /// reports the same handle for its main thread). Linux threads do have a tid
    /// that fits in `pid`, but it can coincide with an unrelated process's pid, so
    /// thread rows use this on both platforms.
    pub thread_id: Option<u64>,

    /// `ArrayString<64>`: no heap allocation per scanned process.
    pub comm: CommBuf,
    pub state: u8,

    pub uid: u32,
    pub user: Option<u32>, // index into the user-name table

    pub priority: i8,
    pub nice: i8,
    pub processor: i32,
    pub nlwp: i32,
    pub sched_policy: u8,

    /// Raw tick counters, current and previous sample.
    pub ticks: CpuTicks,
    pub prev_ticks: CpuTicks,

    pub min_flt: u64,
    pub maj_flt: u64,

    /// Virtual and resident size in bytes.
    pub virt: u64,
    pub res: u64,

    /// Derived values, computed at sample time (not at render time).
    pub percent_cpu: f32,
    pub percent_mem: f32,
    /// `utime + stime` in ticks, kept for the TIME column.
    pub time_ticks: u64,
    /// Seconds since process start.
    pub elapsed: u64,

    /// Lazily loaded, cached until the process exits.
    pub cmdline: Option<Arc<str>>,
    pub exe: Option<Arc<str>>,
    /// The process's working directory, read from `/proc/<pid>/cwd` or, on macOS,
    /// from `proc_pidinfo(PROC_PIDVNODEPATHINFO)`.
    ///
    /// Cached with the identity because a `readlink` per row per tick is
    /// thousands of syscalls for a value that changes rarely — even though, unlike
    /// `exe`, it *can* change. Accepting a stale value until the process exits is
    /// the same trade htop makes.
    pub cwd: Option<Arc<str>>,
    /// Proportional set size, from `/proc/<pid>/smaps_rollup`, in bytes.
    ///
    /// `None` means "not read", not "zero": the file is expensive enough that
    /// it is only opened when a column needing it is visible, and another user's
    /// process may refuse to be read at all. The renderer shows `-` for `None`
    /// and a real figure for `Some(0)`.
    ///
    /// RSS counts a shared page once per process, so two processes sharing 100 MB
    /// of libraries report 100 MB each and the machine appears to use 200 MB.
    /// PSS splits that page between them, which is the only figure that adds up
    /// across the table.
    #[cfg(target_os = "linux")]
    pub pss: Option<u64>,
    /// `Pss` + `SwapPss`: what the process costs including what it pushed to swap.
    #[cfg(target_os = "linux")]
    pub epss: Option<u64>,
    /// Memory exclusively this process's (`Private_Clean + Private_Dirty`).
    ///
    /// The complement of the shared part: PSS minus this is what would be freed
    /// if the process exited and nothing else changed.
    #[cfg(target_os = "linux")]
    pub private: Option<u64>,
    /// Bytes of this process's memory currently in swap (`Swap` from rollup).
    #[cfg(target_os = "linux")]
    pub swap_bytes: Option<u64>,
    /// GPU utilisation in percent, from `drm-usage-stats` keys in `fdinfo`.
    ///
    /// `None` when the process holds no DRM descriptor, or holds one whose driver
    /// reports no `drm-busy`, or the `fdinfo` files are unreadable. Those are
    /// three different reasons for the same thing — "no percentage is available"
    /// — and none of them is zero.
    #[cfg(target_os = "linux")]
    pub gpu_percent: Option<f32>,
    /// Cumulative GPU nanoseconds, across every engine class the driver reports.
    #[cfg(target_os = "linux")]
    pub gpu_ns: Option<u64>,
    /// Share of this task's life spent runnable but waiting for a CPU.
    ///
    /// From `TASKSTATS`; see `linux::delayacct`. `None` means unread — no
    /// `CAP_NET_ADMIN`, no `CONFIG_TASKSTATS`, or no delay column visible — and
    /// renders `-`, never `0.0`.
    pub cpu_delay_percent: Option<f32>,
    /// Share of this task's life spent waiting for synchronous block I/O.
    pub io_delay_percent: Option<f32>,
    /// Share of this task's life spent waiting for a page to be swapped in.
    pub swap_delay_percent: Option<f32>,
    /// The process's cgroup path, e.g. `/system.slice/docker-1f2e….scope`.
    ///
    /// The *path*, not the raw `/proc/<pid>/cgroup` line: the raw line is
    /// `12:cpuset:/docker/abc` and carries the hierarchy id and controller list,
    /// which no column wants. The v2 entry (empty controller list) is preferred
    /// when present, because that is the hierarchy the whole machine shares.
    pub cgroup: Option<Arc<str>>,
    /// The container this process belongs to, if any.
    ///
    /// Derived from `cgroup` once per process and cached with it. Linux-only
    /// because the detection is cgroup-based; `None` everywhere else.
    #[cfg(target_os = "linux")]
    pub container: Option<Arc<str>>,
    /// The runtime that owns the container (`docker`, `kubepods`, …), kept apart
    /// from `container` so the `CONTAINER` column can show `docker:1f2e…` without
    /// re-parsing the path at render time.
    #[cfg(target_os = "linux")]
    pub container_runtime: Option<Arc<str>>,

    /// Tree bookkeeping, filled by `tree::build`.
    pub depth: u16,
    pub has_children: bool,
    pub is_last_child: bool,

    pub flags: RowFlags,
}

#[test]
fn owner_availability_is_independent_of_uid_and_other_flags() {
    let mut row = Row::default_for_test(42);
    row.flags = RowFlags::USERLAND_THREAD.insert(RowFlags::STALE_EXE);
    let other_flags = row.flags;
    assert_eq!(row.uid, 0);
    assert!(row.uid_known());

    row.flags = row.flags.insert(RowFlags::UNKNOWN_UID);
    assert!(!row.uid_known());

    row.uid = 1000;
    row.flags = row.flags.remove(RowFlags::UNKNOWN_UID);
    assert!(row.uid_known());
    assert_eq!(row.flags, other_flags);
}

#[cfg(test)]
mod base_name_tests {
    use super::*;

    fn row_with(cmdline: &str, exe: Option<&str>) -> Row {
        let mut r = Row::default_for_test(1);
        r.cmdline = Some(cmdline.into());
        r.exe = exe.map(Into::into);
        r
    }

    #[test]
    fn finds_the_basename_inside_a_full_path() {
        let r = row_with(
            "/Applications/iTerm.app/Contents/MacOS/iTerm2 --server",
            Some("/Applications/iTerm.app/Contents/MacOS/iTerm2"),
        );
        let text = r.display_command();
        let (s, e) = r.base_name_span().expect("span");
        assert_eq!(&text[s..e], "iTerm2");
    }

    /// The exe path is authoritative, so an argument that looks like a path must
    /// not win. `grep /usr/lib/foo` should highlight `grep`.
    #[test]
    fn an_argument_path_does_not_win_over_the_exe() {
        let r = row_with("grep /usr/lib/foo", Some("/usr/bin/grep"));
        let text = r.display_command();
        let (s, e) = r.base_name_span().expect("span");
        assert_eq!(&text[s..e], "grep");
    }

    /// Without `exe` (another user's process) fall back to argv[0].
    #[test]
    fn falls_back_to_argv0_without_an_exe() {
        let r = row_with("/usr/bin/python3 script.py", None);
        let text = r.display_command();
        let (s, e) = r.base_name_span().expect("span");
        assert_eq!(&text[s..e], "python3");
    }

    #[test]
    fn a_bare_command_name_gets_no_span() {
        // Nothing to emphasise: the name is the whole string already.
        let r = row_with("launchd", None);
        assert_eq!(r.base_name_span(), None);
    }

    #[test]
    fn a_kernel_thread_gets_no_span() {
        let r = row_with("[kworker/0:1]", None);
        assert_eq!(r.base_name_span(), None);
    }

    #[test]
    fn an_empty_command_gets_no_span() {
        let mut r = Row::default_for_test(1);
        r.cmdline = None;
        r.comm.try_push_str("").unwrap();
        assert_eq!(r.base_name_span(), None);
    }

    /// The renderer passes the *finished* column text, which in tree mode carries
    /// a branch prefix. The span has to move with it.
    #[test]
    fn the_span_tracks_a_prepended_tree_prefix() {
        let r = row_with("/usr/bin/nginx -g daemon", Some("/usr/bin/nginx"));
        let plain = r.display_command();
        let (s, e) = r.base_name_span().expect("span");
        assert_eq!(&plain[s..e], "nginx");

        let prefixed = format!("├─ {plain}");
        let (ps, pe) = r.base_name_span_in(&prefixed).expect("span");
        assert_eq!(&prefixed[ps..pe], "nginx");
        assert_eq!(ps, s + "├─ ".len(), "offset by the prefix");
    }

    /// A base name containing a space would make the argv[0] fallback wrong, but
    /// the exe path still locates it correctly.
    #[test]
    fn an_exe_with_spaces_is_located_by_path_not_by_word() {
        let r = row_with(
            "/Users/x/My App.app/Contents/MacOS/My App --flag",
            Some("/Users/x/My App.app/Contents/MacOS/My App"),
        );
        let text = r.display_command();
        let (s, e) = r.base_name_span().expect("span");
        assert_eq!(&text[s..e], "My App");
    }
}

#[cfg(test)]
mod field_meta_tests {
    use super::*;

    /// Every `Field` variant must have a `FieldMeta`.
    ///
    /// This is the guard for a real bug: `Session`, `Tty`, `Tpgid`, `StartTime`,
    /// `Tgid`, `SchedPolicy`, `ProcComm`, `ProcExe` and `Cwd` were declared as
    /// variants with no metadata, which made them unreachable in three ways at
    /// once — `name()` returned `"UNKNOWN"`, so an `htoprc` that named them
    /// imported to a column string that `TabConfig::fields` silently dropped;
    /// they never appeared in the setup screen, which iterates `Field::all()`; and
    /// the header title was `" ? "`. Nothing failed loudly, so it went unnoticed.
    ///
    /// The list below is written out rather than derived, because `Field` has no
    /// `strum`-style enumeration and adding a derive for one test is not worth the
    /// dependency. A new variant therefore requires editing this list too — which
    /// is the point: the test is a checklist, not an oracle.
    #[test]
    fn every_variant_has_metadata() {
        let all = [
            Field::Pid,
            Field::Comm,
            Field::State,
            Field::Ppid,
            Field::Pgrp,
            Field::Session,
            Field::Tty,
            Field::Tpgid,
            Field::MinFlt,
            Field::MajFlt,
            Field::Priority,
            Field::Nice,
            Field::StartTime,
            Field::Processor,
            Field::VirtMem,
            Field::ResMem,
            Field::User,
            Field::PercentCpu,
            Field::PercentMem,
            Field::Time,
            Field::Nlwp,
            Field::Tgid,
            Field::PercentNormCpu,
            Field::Elapsed,
            Field::SchedPolicy,
            Field::ProcComm,
            Field::ProcExe,
            Field::Cwd,
        ];
        #[allow(unused_mut)]
        let mut all = all.to_vec();
        #[cfg(target_os = "linux")]
        all.extend([
            Field::Pss,
            Field::Swap,
            Field::Private,
            Field::Epss,
            Field::Cgroup,
            Field::Container,
            Field::GpuPercent,
            Field::GpuTime,
            Field::CpuDelayPercent,
            Field::IoDelayPercent,
            Field::SwapDelayPercent,
        ]);

        for field in all {
            let meta = field
                .meta()
                .unwrap_or_else(|| panic!("{field:?} has no FieldMeta"));
            assert_ne!(meta.name, "UNKNOWN", "{field:?} has no name");
            assert_ne!(meta.title.trim(), "?", "{field:?} has no header title");
            assert!(
                !meta.description.is_empty(),
                "{field:?} has no description for the setup screen"
            );
            // The name is the config key and the `--sort` argument, so it must
            // resolve back to the same field.
            assert_eq!(
                Field::from_name(meta.name),
                Some(field),
                "{field:?} does not round-trip through {}",
                meta.name
            );
        }
    }

    /// The same check for `Field::all()`: a variant with metadata but not in the
    /// table is equally invisible, because the setup screen iterates the table.
    #[test]
    fn every_metadata_entry_is_offered_by_all() {
        let offered: Vec<Field> = Field::all().collect();
        for field in &offered {
            assert!(field.meta().is_some());
        }
        for wanted in [Field::Session, Field::Tty, Field::Cwd, Field::ProcComm] {
            assert!(
                offered.contains(&wanted),
                "{wanted:?} must be selectable in the setup screen"
            );
        }
    }

    /// Names must be unique, or `from_name` would resolve to whichever came first.
    #[test]
    fn names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for field in Field::all() {
            assert!(seen.insert(field.name()), "duplicate name {}", field.name());
        }
    }
}
