use super::{CommBuf, CpuTicks, Row, RowFlags};
use crate::Pid;

impl Row {
    /// Construct an unread production row; successful reads mark their fields.
    pub fn new(pid: Pid) -> Self {
        Row {
            availability: crate::metrics::MetricAvailability::all(
                crate::metrics::Availability::ReadError,
            ),
            pid,
            ppid: 0,
            pgrp: 0,
            session: 0,
            tty_nr: 0,
            tpgid: -1,
            starttime: 0,
            tgid: pid,
            is_thread: false,
            thread_id: None,
            comm: CommBuf::new(),
            state: b'R',
            uid: 0,
            user: None,
            priority: 20,
            nice: 0,
            processor: 0,
            nlwp: 1,
            sched_policy: 0,
            ticks: CpuTicks::default(),
            prev_ticks: CpuTicks::default(),
            min_flt: 0,
            maj_flt: 0,
            virt: 0,
            res: 0,
            percent_cpu: 0.0,
            percent_mem: 0.0,
            time_ticks: 0,
            elapsed: 0,
            cmdline: None,
            exe: None,
            cwd: None,
            #[cfg(target_os = "linux")]
            pss: None,
            #[cfg(target_os = "linux")]
            epss: None,
            #[cfg(target_os = "linux")]
            private: None,
            #[cfg(target_os = "linux")]
            swap_bytes: None,
            #[cfg(target_os = "linux")]
            gpu_percent: None,
            #[cfg(target_os = "linux")]
            gpu_ns: None,
            cpu_delay_percent: None,
            io_delay_percent: None,
            swap_delay_percent: None,
            cgroup: None,
            #[cfg(target_os = "linux")]
            container: None,
            #[cfg(target_os = "linux")]
            container_runtime: None,
            depth: 0,
            has_children: false,
            is_last_child: false,
            flags: RowFlags::empty(),
        }
    }

    /// Fixtures explicitly contain measured values, including real zeroes.
    pub fn default_for_test(pid: Pid) -> Self {
        let mut row = Self::new(pid);
        row.availability =
            crate::metrics::MetricAvailability::all(crate::metrics::Availability::Available);
        row
    }

    /// Major page faults.
    ///
    /// Exposed as a method so sort keys and renderers read symmetrically.
    pub const fn maj_flt_count(&self) -> u64 {
        self.maj_flt
    }

    /// Total CPU ticks consumed by the process.
    pub const fn time_ticks_total(&self) -> u64 {
        self.time_ticks
    }

    pub fn is_kernel_thread(&self) -> bool {
        self.flags.contains(RowFlags::KERNEL_THREAD)
    }

    /// Whether the owner was observed, including a real UID of zero.
    pub fn uid_known(&self) -> bool {
        !self.flags.contains(RowFlags::UNKNOWN_UID)
    }

    /// The value that identifies this row across samples.
    ///
    /// `pid` for a process, a thread-specific id for a thread. Used wherever a
    /// row must be told apart from another row with the same `pid`, which on
    /// macOS every thread of a process shares.
    pub fn identity(&self) -> u64 {
        match self.thread_id {
            Some(id) => id,
            None => self.pid as u64,
        }
    }

    /// Text for the command column: `cmdline` if known, else `comm`, with
    /// kernel threads bracketed per htop's convention.
    pub fn display_command(&self) -> &str {
        match &self.cmdline {
            Some(c) if !c.is_empty() => c,
            _ => self.comm.as_str(),
        }
    }

    /// The executable's base name, and where it sits in [`Self::display_command`].
    ///
    /// Returns `(start, end)` byte offsets into `display_command()` so the renderer
    /// can emphasise those cells without re-deriving the text or allocating.
    ///
    /// # Why this is not just "the last path component"
    ///
    /// The command line is `argv` joined by spaces, so a naive split on `/` finds
    /// a path in an *argument* too (`grep /usr/lib/foo`). The base name is taken
    /// from `exe` when the sampler has it, and located in the command text as a
    /// prefix match on that path; when `exe` is unavailable (another user's
    /// process) it falls back to the first word of the command, which is what
    /// argv[0] is.
    ///
    /// Returns `None` when there is nothing worth highlighting — a kernel thread
    /// in brackets, or a command whose base name is the whole string.
    pub fn base_name_span(&self) -> Option<(usize, usize)> {
        self.base_name_span_in(self.display_command())
    }

    /// [`Self::base_name_span`] against `text` instead of the command column text.
    ///
    /// The renderer prepends the tree branch prefix to the command column, so the
    /// span it needs is offset by that prefix's length. Searching the *finished*
    /// text is simpler and more robust than adding an offset to the span: the
    /// prefix can only appear before the command, and the exe path search below
    /// does not match it.
    pub fn base_name_span_in(&self, text: &str) -> Option<(usize, usize)> {
        if text.is_empty() {
            return None;
        }

        // Prefer the real exe path: a prefix of the command line, when we have it.
        if let Some(exe) = self.exe.as_deref() {
            if !exe.is_empty() {
                if let Some(pos) = text.find(exe) {
                    let start = pos + exe.rfind('/').map_or(0, |i| i + 1);
                    let end = pos + exe.len();
                    if end > start {
                        return Some((start, end));
                    }
                }
            }
        }

        // Fall back to argv[0]: everything up to the first space.
        let end = text.find(' ').unwrap_or(text.len());
        let word = &text[..end];
        // A bracketed name is a kernel thread, and htop does not highlight those.
        if word.starts_with('[') {
            return None;
        }
        let start = word.rfind('/').map_or(0, |i| i + 1);
        // Nothing to gain from highlighting the entire string.
        if start == 0 && end == text.len() {
            return None;
        }
        if end > start {
            Some((start, end))
        } else {
            None
        }
    }
}
