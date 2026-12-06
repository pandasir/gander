//! Field identifiers and their presentation metadata.

use std::sync::Arc;

use crate::Pid;

/// A displayable per-process column.
///
/// Variants mirror htop's `RowField.h` / `<platform>/ProcessField.h` semantics.
/// The numeric IDs deliberately do *not* match htop: only the `htoprc` importer
/// needs name-level compatibility.
///
/// Render with `match`, never `dyn` dispatch — thousands of rows times dozens of
/// columns per frame makes dynamic dispatch measurable.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Field {
    Pid,
    Comm,
    State,
    Ppid,
    Pgrp,
    Session,
    Tty,
    Tpgid,
    MinFlt,
    MajFlt,
    Priority,
    Nice,
    StartTime,
    Processor,
    VirtMem,
    ResMem,
    User,
    PercentCpu,
    PercentMem,
    Time,
    Nlwp,
    Tgid,
    PercentNormCpu,
    Elapsed,
    SchedPolicy,
    ProcComm,
    ProcExe,
    Cwd,

    // Linux-only fields (see docs/DESIGN.md, milestone M3).
    #[cfg(target_os = "linux")]
    Pss,
    #[cfg(target_os = "linux")]
    Swap,
    #[cfg(target_os = "linux")]
    Private,
    #[cfg(target_os = "linux")]
    Epss,
    #[cfg(target_os = "linux")]
    Cgroup,
    #[cfg(target_os = "linux")]
    Container,
    #[cfg(target_os = "linux")]
    GpuPercent,
    #[cfg(target_os = "linux")]
    GpuTime,
    #[cfg(target_os = "linux")]
    CpuDelayPercent,
    #[cfg(target_os = "linux")]
    IoDelayPercent,
    #[cfg(target_os = "linux")]
    SwapDelayPercent,
}

impl Field {
    /// Whether reading this column requires `/proc/<pid>/smaps_rollup`.
    ///
    /// The sampler consults this before spending tens of milliseconds per tick on
    /// a kernel VMA walk: a column that is not on screen must not cost anything.
    /// Kept next to the `Field` definition so a future PSS-derived column cannot
    /// be added without answering the question.
    pub const fn needs_smaps_rollup(self) -> bool {
        #[cfg(target_os = "linux")]
        {
            matches!(
                self,
                Field::Pss | Field::Epss | Field::Private | Field::Swap
            )
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self;
            false
        }
    }

    /// Whether reading this column requires a `TASKSTATS` netlink query.
    ///
    /// Same contract as [`Self::needs_smaps_rollup`], with a higher price: every
    /// query is a syscall pair and a kernel task lookup, per process, per tick.
    pub const fn needs_delayacct(self) -> bool {
        #[cfg(target_os = "linux")]
        {
            matches!(
                self,
                Field::CpuDelayPercent | Field::IoDelayPercent | Field::SwapDelayPercent
            )
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self;
            false
        }
    }

    /// Whether reading this column requires scanning `/proc/<pid>/fdinfo`.
    ///
    /// Same contract as [`Self::needs_smaps_rollup`]: a column that is not on
    /// screen must not cost a directory walk per process per tick.
    pub const fn needs_gpu_fdinfo(self) -> bool {
        #[cfg(target_os = "linux")]
        {
            matches!(self, Field::GpuPercent | Field::GpuTime)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self;
            false
        }
    }
}

/// Horizontal alignment of a column.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Right,
}

/// Static description of a field, used by the setup screen and by the renderer.
pub struct FieldMeta {
    pub field: Field,
    /// Stable identifier used in config files (`"M_PSS"`).
    pub name: &'static str,
    /// Header cell text (`" PSS "`).
    pub title: &'static str,
    /// Human description shown in the setup screen.
    pub description: &'static str,
    /// Whether this column sorts descending by default.
    pub default_sort_desc: bool,
    pub align: Align,
}

impl Field {
    pub fn meta(self) -> Option<&'static FieldMeta> {
        FIELD_META.iter().find(|m| m.field == self)
    }

    /// Stable config name, e.g. `PercentCpu` -> `"PERCENT_CPU"`.
    pub fn name(self) -> &'static str {
        self.meta().map_or("UNKNOWN", |m| m.name)
    }

    /// Header text, e.g. `PercentCpu` -> `" CPU% "`.
    pub fn title(self) -> &'static str {
        self.meta().map_or(" ? ", |m| m.title)
    }

    pub fn default_sort_desc(self) -> bool {
        self.meta().is_some_and(|m| m.default_sort_desc)
    }

    /// All fields available on this platform, in setup-screen order.
    pub fn all() -> impl Iterator<Item = Field> {
        FIELD_META.iter().map(|m| m.field)
    }

    pub fn from_name(name: &str) -> Option<Field> {
        FIELD_META.iter().find(|m| m.name == name).map(|m| m.field)
    }
}

const fn m(
    field: Field,
    name: &'static str,
    title: &'static str,
    description: &'static str,
    default_sort_desc: bool,
    align: Align,
) -> FieldMeta {
    FieldMeta {
        field,
        name,
        title,
        description,
        default_sort_desc,
        align,
    }
}

const FIELD_META: &[FieldMeta] = &[
    m(
        Field::Pid,
        "PID",
        "   PID ",
        "Process ID",
        false,
        Align::Right,
    ),
    m(
        Field::Comm,
        "COMM",
        " COMMAND ",
        "Command name from /proc/<pid>/comm",
        false,
        Align::Left,
    ),
    m(
        Field::State,
        "STATE",
        " S ",
        "Process state",
        false,
        Align::Left,
    ),
    m(
        Field::Ppid,
        "PPID",
        "  PPID ",
        "Parent process ID",
        false,
        Align::Right,
    ),
    m(
        Field::Pgrp,
        "PGRP",
        "  PGRP ",
        "Process group ID",
        false,
        Align::Right,
    ),
    m(
        Field::User,
        "USER",
        " USER ",
        "Effective user",
        false,
        Align::Left,
    ),
    m(
        Field::Priority,
        "PRIORITY",
        " PRI ",
        "Kernel scheduling priority",
        false,
        Align::Right,
    ),
    m(
        Field::Nice,
        "NICE",
        " NI ",
        "Nice value",
        false,
        Align::Right,
    ),
    m(
        Field::PercentCpu,
        "PERCENT_CPU",
        " CPU% ",
        "CPU usage in percent",
        true,
        Align::Right,
    ),
    m(
        Field::PercentMem,
        "PERCENT_MEM",
        " MEM% ",
        "Memory usage in percent",
        true,
        Align::Right,
    ),
    m(
        Field::PercentNormCpu,
        "PERCENT_NORM_CPU",
        " NCPU% ",
        "CPU usage normalized by core count",
        true,
        Align::Right,
    ),
    m(
        Field::Time,
        "TIME",
        "  TIME+ ",
        "Cumulative CPU time",
        true,
        Align::Right,
    ),
    m(
        Field::Elapsed,
        "ELAPSED",
        " ELAPSED ",
        "Time since the process started",
        false,
        Align::Right,
    ),
    m(
        Field::ResMem,
        "M_RESIDENT",
        "  RES ",
        "Resident set size",
        true,
        Align::Right,
    ),
    m(
        Field::VirtMem,
        "M_VIRT",
        "  VIRT ",
        "Virtual memory size",
        true,
        Align::Right,
    ),
    m(
        Field::Nlwp,
        "NLWP",
        " NLWP ",
        "Number of threads",
        false,
        Align::Right,
    ),
    m(
        Field::Processor,
        "PROCESSOR",
        " CPU ",
        "Last used CPU",
        false,
        Align::Right,
    ),
    m(
        Field::MinFlt,
        "MINFLT",
        " MINFLT ",
        "Minor page faults",
        false,
        Align::Right,
    ),
    m(
        Field::MajFlt,
        "MAJFLT",
        " MAJFLT ",
        "Major page faults",
        false,
        Align::Right,
    ),
    // Session and the controlling terminal. Both are in `/proc/<pid>/stat` (fields
    // 4 and 5) and in Darwin's `kinfo_proc`, so they are real on every platform;
    // they were declared as `Field` variants with no metadata, which made them
    // unreachable: no name, no header, no setup entry, and an `htoprc` that named
    // them imported to the string `"UNKNOWN"` and was silently dropped.
    m(
        Field::Session,
        "SESSION",
        " SID ",
        "Session ID: the login session this process belongs to",
        false,
        Align::Right,
    ),
    m(
        Field::Tty,
        "TTY",
        " TTY      ",
        "Controlling terminal, or `?` when there is none",
        false,
        Align::Left,
    ),
    // The process group a *terminal* is currently sending its signals to. Equal to
    // PGRP unless one of the jobs is in the foreground.
    m(
        Field::Tpgid,
        "TPGID",
        "  TPGID ",
        "Process group of the foreground job on this terminal",
        false,
        Align::Right,
    ),
    // Wall-clock start, not the `starttime` ticks kept for PID-reuse detection:
    // ticks since boot mean nothing without the boot time next to them.
    m(
        Field::StartTime,
        "STARTTIME",
        " START     ",
        "Wall-clock time this process started",
        false,
        Align::Left,
    ),
    m(
        Field::Tgid,
        "TGID",
        "  TGID ",
        "Thread group ID: the pid of the process a thread row belongs to",
        false,
        Align::Right,
    ),
    m(
        Field::SchedPolicy,
        "SCHED_POLICY",
        " POL ",
        "Scheduling policy: other, fifo, rr, batch, idle, deadline",
        false,
        Align::Left,
    ),
    // The two PROC_* fields exist because `COMM` is the *command line* here (what
    // htop's Command column shows), so the kernel's own short name needs its own
    // column. htop draws the same distinction: `COMM` vs `PROC_COMM`.
    m(
        Field::ProcComm,
        "PROC_COMM",
        " COMMAND       ",
        "Kernel's short command name, always the executable's base name",
        false,
        Align::Left,
    ),
    m(
        Field::ProcExe,
        "PROC_EXE",
        " EXE                ",
        "Path to the executable, as the kernel resolved it",
        false,
        Align::Left,
    ),
    m(
        Field::Cwd,
        "CWD",
        " CWD                ",
        "Working directory of the process",
        false,
        Align::Left,
    ),
    // Linux-only: cgroup membership, and the container derived from it.
    #[cfg(target_os = "linux")]
    m(
        Field::Cgroup,
        "CGROUP",
        " CGROUP ",
        "Full cgroup path",
        false,
        Align::Left,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::Container,
        "CONTAINER",
        " CONTAINER ",
        "Container id, prefixed with its runtime",
        false,
        Align::Left,
    ),
    // The PSS family. All four come from `/proc/<pid>/smaps_rollup`, which is why
    // they share `Field::needs_smaps_rollup` — the sampler reads it only when one
    // of these is on screen.
    #[cfg(target_os = "linux")]
    m(
        Field::Pss,
        "M_PSS",
        "  PSS ",
        "Proportional set size: shared pages divided between sharers",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::Epss,
        "M_EPSS",
        " EPSS ",
        "Effective PSS: PSS plus the swapped-out equivalent",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::Private,
        "M_PRIVATE",
        " PRIV ",
        "Private memory: what would be freed if this process exited",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::Swap,
        "M_SWAP",
        "  SWP ",
        "Memory this process has pushed to swap",
        true,
        Align::Right,
    ),
    // GPU, from `drm-usage-stats` keys in `fdinfo`. No vendor SDK is involved:
    // the kernel exports these for every driver that opts in, which today means
    // amdgpu, i915/xe, nouveau and (partially) nvidia.
    #[cfg(target_os = "linux")]
    m(
        Field::GpuPercent,
        "GPU%",
        " GPU% ",
        "Share of GPU time this process used, from drm-usage-stats",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::GpuTime,
        "GPU_TIME",
        "  GPUT ",
        "Cumulative GPU time, across every engine class",
        true,
        Align::Right,
    ),
    // Delay accounting, from `TASKSTATS` over generic netlink. The figures are
    // shares of the task's lifetime spent *waiting*: runnable but not on a CPU;
    // blocked on synchronous I/O; waiting for a page to be swapped back in.
    //
    // htop names these `PERCENT_CPU_DELAY`, `PERCENT_IO_DELAY` and
    // `PERCENT_SWAP_DELAY`; the ids match htop's `ProcessField.h` so an htoprc
    // imports.
    #[cfg(target_os = "linux")]
    m(
        Field::CpuDelayPercent,
        "CPUD%",
        "CPUD% ",
        "Share of this task's life spent runnable but waiting for a CPU",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::IoDelayPercent,
        "IOD%",
        " IOD% ",
        "Share of this task's life spent waiting for synchronous block I/O",
        true,
        Align::Right,
    ),
    #[cfg(target_os = "linux")]
    m(
        Field::SwapDelayPercent,
        "SWPD%",
        "SWPD% ",
        "Share of this task's life spent waiting for a page to be swapped in",
        true,
        Align::Right,
    ),
];

/// Names of the fields shown in the default M0 layout.
pub const DEFAULT_COLUMNS: &[Field] = &[
    Field::Pid,
    Field::User,
    Field::Priority,
    Field::Nice,
    Field::PercentCpu,
    Field::PercentMem,
    Field::Time,
    Field::Comm,
];


