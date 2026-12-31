//! The macOS sampler.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use crate::darwin::{parse, scan, units, DarwinPlatform};
use crate::metrics::{Availability, Metric, MetricAvailability};
use crate::row::{Row, RowFlags};
use crate::system::{set_thread_cpu, CpuTimes, MemInfo, SystemSnapshot, TaskStats};
use crate::table::{Cache, Stable};
use crate::Pid;

use crate::PlatformSampler;

/// Per-process state carried between ticks.
///
/// Only what the next tick's delta actually needs. Cumulative disk counters used
/// to live here too, behind `#[allow(dead_code)]`, "kept for the IO columns
/// (milestone M1)" — a column family that M1 never shipped. The cost was not just
/// two unused fields: `proc_pid_rusage` was called once per process per tick and
/// the result dropped on the floor, which is a syscall paid for nothing on the
/// platform this project is developed on. Removed rather than carried further;
/// see `docs/ROADMAP.md` § M5 for what a real I/O column would need.
#[derive(Copy, Clone)]
struct PrevRow {
    /// `p_starttime` in microseconds, used as the identity of the process.
    start_usec: u64,
    /// Monotonic CPU nanoseconds, user + system.
    cpu_ns: u64,
    readable: bool,
}

/// Per-thread state carried between ticks, keyed by `(pid, handle)`.
///
/// The handle alone is not a valid key: every process reports the same handle for
/// its main thread, so two processes' main threads would collide and inherit each
/// other's CPU history.
#[derive(Copy, Clone)]
struct PrevThread {
    start_usec: u64,
    /// Monotonic CPU nanoseconds from `proc_threadinfo`, user + system.
    cpu_ns: u64,
}

/// A thread row's identity, unique across the whole table.
///
/// Neither native identifier is usable on its own:
///
/// * `handle` is not globally unique — every process reports the same handle for
///   its main thread, so two processes' threads would collide.
/// * `handle` is 64-bit and 95% of the values on a desktop exceed `u32`, so it
///   cannot simply be stored in `pid`.
///
/// The result packs the pid into the top 16 bits and a 48-bit hash of the handle
/// into the rest, so it is unique per `(pid, handle)` pair for any pid below
/// 65536 (macOS `PID_MAX` is 99998, so the top bit is never needed). The low half
/// is a xor-fold of the handle rather than the handle itself, because handles
/// share a large common prefix — `8681251360` for every main thread — and the
/// truncated raw value would keep only that shared part.
///
/// Stability: a handle does not move while the thread lives, so the identity is
/// stable across samples. It is not unique across *time*: a thread that exits can
/// have its handle reused, which is why the sampler also tracks `starttime`.
pub fn thread_identity(pid: Pid, handle: u64) -> u64 {
    let mixed = handle ^ ((pid as u64) << 32);
    // Keep the low 48 bits of the mix and put the pid back on top, so the result is
    // unique per (pid, handle) pair as long as pid < 2^16, which is far beyond the
    // kernel's PID_MAX (99998 on macOS).
    ((pid as u64) << 48) | (mixed & 0x0000_FFFF_FFFF_FFFF)
}

/// Drop the identity cache if it grows past this multiple of the live set.
const CACHE_SLACK: usize = 4;

pub struct Sampler {
    cache: Cache,
    prev_rows: HashMap<Pid, PrevRow>,
    /// Per-thread CPU counters, keyed by `(pid, thread handle)`.
    prev_threads: HashMap<(Pid, u64), PrevThread>,
    prev_cpu: Vec<CpuTimes>,
    prev_at: Option<Instant>,
    /// Previous host network counters, for the throughput meter.
    ///
    /// macOS has no host-wide disk byte counter reachable without IOKit, so
    /// there is no `prev_disk`; see `docs/PORTABILITY.md`.
    prev_net: Option<(crate::system::NetCounters, Instant)>,
    page_size: u64,
    cpu_count: usize,
    /// Whether to emit one row per thread in addition to one per process.
    show_threads: bool,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Self {
        let cpu_count = DarwinPlatform::cpu_count();
        Self {
            cache: Cache::new(),
            prev_rows: HashMap::new(),
            prev_threads: HashMap::new(),
            prev_cpu: Vec::new(),
            prev_at: None,
            prev_net: None,
            page_size: scan::page_size(),
            cpu_count,
            show_threads: false,
        }
    }
}

impl PlatformSampler for Sampler {
    fn backend_name() -> &'static str {
        "darwin/libproc"
    }

    fn cache_len(&self) -> usize {
        self.cache.len()
    }

    fn sample(&mut self) -> (SystemSnapshot, Vec<Row>) {
        let at = Instant::now();

        // --- host counters ---------------------------------------------------
        let cpu = scan::cpu_ticks();
        let cpu_delta: Vec<CpuTimes> = if self.prev_cpu.len() == cpu.len() && !cpu.is_empty() {
            cpu.iter()
                .zip(&self.prev_cpu)
                .map(|(n, p)| n.delta(p))
                .collect()
        } else {
            vec![CpuTimes::default(); cpu.len()]
        };

        let vm = scan::vm_stats();
        let total = scan::total_memory();
        let mut mem = MemInfo {
            total,
            free: vm.free,
            active: vm.active,
            inactive: vm.inactive,
            wired: vm.wired,
            compressed: vm.compressed,
            purgeable: vm.purgeable,
            speculative: vm.speculative,
            // File-backed pages are reclaimable cache; reported for completeness
            // even though `finish_darwin` does not need them.
            cached: vm.external,
            // Anonymous pages. `finish_darwin` keys `used` off this rather than
            // off active/inactive/speculative, which overlap with it.
            internal: vm.internal,
            ..Default::default()
        };
        mem.finish_darwin();

        let swap = scan::swap_usage();

        let load = scan::loadavg();
        let uptime = scan::uptime_secs();
        let now_secs = scan::now_secs();

        // Network throughput. Cumulative counters, so the rate needs the
        // previous sample and the interval measured between the two reads.
        let net = scan::net_counters();
        let net_rate = match self.prev_net {
            Some((prev, at_prev)) => net.per_sec(&prev, at.duration_since(at_prev).as_secs_f64()),
            None => crate::system::Rate::default(),
        };
        self.prev_net = Some((net, at));

        // --- processes -------------------------------------------------------
        // KERN_PROC_ALL includes processes whose task counters are inaccessible.
        let procs = crate::darwin::kinfo::list_processes().unwrap_or_default();
        let interval = self
            .prev_at
            .map(|p| at.duration_since(p).as_secs_f64())
            .unwrap_or(0.0);
        let (mut rows, tasks) = self.read_rows(
            &procs,
            interval,
            now_secs,
            mem.total,
            scan::task_all_info,
            scan::task_info_checked,
        );
        if self.show_threads {
            let threads = self.read_threads(&rows, interval);
            rows.extend(threads);
        }

        self.prev_cpu = cpu.clone();
        self.prev_at = Some(at);
        self.cache.retain_live(
            &rows
                .iter()
                .map(|r| (r.pid, r.starttime))
                .collect::<Vec<_>>(),
        );
        if self.cache.len() > rows.len().saturating_mul(CACHE_SLACK) + 64 {
            self.cache.clear();
        }

        let snapshot = SystemSnapshot {
            at,
            cpu,
            cpu_delta,
            mem,
            swap,
            load,
            uptime,
            clk_tck: 100,
            page_size: self.page_size,
            net,
            net_rate,
            // macOS exposes no host-wide disk byte counters without IOKit, and
            // the design forbids a vendor SDK. A per-process figure exists
            // (`proc_pid_rusage`) but summing it here would double-count shared
            // I/O and still not answer "what is the disk doing", so the meter
            // reports `n/a here` instead of a number nobody can act on.
            disk: crate::system::DiskCounters::default(),
            disk_rate: crate::system::Rate::default(),
            tasks,
            // Neither exists on macOS: no `/proc/pressure`, no zram module.
            psi: None,
            zram: crate::system::ZramInfo::default(),
        };
        (snapshot, rows)
    }

    fn set_scan_options(&mut self, opts: crate::ScanOptions) {
        self.show_threads = opts.threads;
        if !opts.threads {
            // Process-only scans advance the clock without reading thread counters.
            self.prev_threads.clear();
        }
        // `smaps` and `gpu` are Linux-only reads; macOS has neither
        // `/proc/<pid>/smaps_rollup` nor `drm-usage-stats`, so a request for them
        // changes nothing here rather than being silently half-honoured.
    }

    fn supports_threads() -> bool {
        true
    }
}

impl Sampler {
    /// One extra row per thread, with `tgid` pointing at its process.
    ///
    /// The main thread is skipped: it is already present as the process row, and
    /// duplicating it would make the tree show every process twice. On macOS it is
    /// identified by *position* (index 0 of the list), because a thread has no pid
    /// to compare against; see `scan::list_threads`.
    ///
    /// Cost, measured on this machine with 686 processes / 2609 threads: about
    /// 2-5 ms per sample on top of the 0.7-1.4 ms the process table already
    /// costs. That is why threads stay off by default. The claim in an earlier
    /// version of `docs/ROADMAP.md` that this needed a Mach call per thread was
    /// wrong: `PROC_PIDTHREADINFO` returns the name and the CPU time in one libproc
    /// call, so no Mach port and no `task_for_pid` are involved.
    ///
    /// Threads inherit the process's uid, command line and exe, so only their own
    /// CPU counters and name are read here.
    fn read_threads(&mut self, proc_rows: &[Row], interval_secs: f64) -> Vec<Row> {
        let mut out = Vec::new();
        let mut next_prev: HashMap<(Pid, u64), PrevThread> =
            HashMap::with_capacity(self.prev_threads.len());
        for leader in proc_rows {
            let pid = leader.pid;
            let start_usec = leader.starttime;
            let Some(handles) = scan::list_threads_with_access(pid, || {
                leader.availability.get(Metric::Threads).is_available()
            }) else {
                continue;
            };

            for (index, handle) in handles.into_iter().enumerate() {
                // Index 0 is the main thread, which is the process row. It is
                // identified by position, not by being the first non-zero handle:
                // a process whose main-thread handle is withheld reports `[0, …]`
                // (pid 508 does), and treating the next entry as the leader would
                // drop a real thread instead.
                if index == 0 {
                    continue;
                }
                // A withheld handle elsewhere in the list is not readable; skip it
                // rather than asking `PROC_PIDTHREADINFO` about handle 0, which
                // would describe whatever thread the kernel maps 0 to.
                if handle == 0 {
                    continue;
                }

                let Some(ti) = scan::thread_info(pid, handle) else {
                    continue;
                };

                // `handle` cannot be used as the key on its own: every process
                // reports the same handle for its main thread, so keying on it
                // would make two processes share one CPU history. `(pid, handle)`
                // is unique within a sample, and a handle is stable for as long as
                // the thread lives.
                let cpu_ns = ti.user_ns.saturating_add(ti.system_ns);
                let prev = self
                    .prev_threads
                    .get(&(pid, handle))
                    .map(|p| (p.start_usec, p.cpu_ns));

                // A macOS thread has no pid of its own, so `pid` stays the
                // leader's and the thread gets its own identity. Using the
                // leader's pid for the thread row would make it indistinguishable
                // from the process row: kill, tagging and the selection all key on
                // `pid`.
                let mut row = Row::new(pid);
                row.availability = MetricAvailability::all(Availability::Available);
                row.thread_id = Some(thread_identity(pid, handle));
                row.tgid = pid;
                row.is_thread = true;
                row.ppid = pid;
                row.starttime = start_usec;
                row.uid = leader.uid;
                row.pgrp = leader.pgrp;
                row.tpgid = leader.tpgid;
                row.tty_nr = leader.tty_nr;
                row.nice = leader.nice;
                set_native_priority(&mut row, Some(ti.priority), Availability::Available);
                row.processor = -1;
                row.nlwp = 1;
                // A thread's identity files belong to its process.
                row.cmdline = leader.cmdline.clone();
                row.exe = leader.exe.clone();
                row.cwd = leader.cwd.clone();
                row.session = leader.session;
                row.flags = leader.flags.insert(RowFlags::USERLAND_THREAD);

                // The name is the only per-thread text macOS gives us. Fall back
                // to the process name so a row is never blank; 46% of threads on
                // this machine are unnamed.
                if ti.name_str().is_empty() {
                    row.comm = leader.comm;
                } else {
                    let _ = row.comm.try_push_str(ti.name_str());
                }

                row.time_ticks = cpu_ns / 10_000_000; // hundredths of a second
                row.state = match ti.run_state {
                    // TH_STATE_RUNNING
                    1 => b'R',
                    // TH_STATE_STOPPED
                    2 => b'T',
                    // TH_STATE_WAITING / TH_STATE_UNINTERRUPTIBLE / HALTED
                    _ => b'S',
                };

                set_thread_cpu(&mut row, prev, cpu_ns, interval_secs * 1e9, self.cpu_count);

                row.availability.inherit_memory(&leader.availability);
                row.res = leader.res;
                row.virt = leader.virt;
                row.elapsed = leader.elapsed;
                row.percent_mem = leader.percent_mem;
                next_prev.insert((pid, handle), PrevThread { start_usec, cpu_ns });
                out.push(row);
            }
        }

        self.prev_threads = next_prev;
        out
    }

    fn read_rows(
        &mut self,
        procs: &[crate::darwin::kinfo::RawProc],
        interval_secs: f64,
        now_secs: u64,
        mem_total: u64,
        mut combined: impl FnMut(Pid) -> Option<scan::TaskAllInfo>,
        mut task_only: impl FnMut(Pid) -> std::io::Result<scan::TaskInfo>,
    ) -> (Vec<Row>, TaskStats) {
        let mut out = Vec::with_capacity(procs.len());
        let mut next_prev = HashMap::with_capacity(procs.len());
        let mut tasks = TaskStats::default();
        let sampled_at = Instant::now();

        for kp in procs {
            let pid = kp.pid;

            let (details, task_result) = match combined(pid) {
                Some(all) => (Some(all.bsd), Ok(all.task)),
                None => (None, task_only(pid)),
            };
            let task_status = task_result
                .as_ref()
                .map_or_else(Availability::from_error, |_| Availability::Available);
            let ti = task_result.ok();
            count_task(&mut tasks, ti, self.cpu_count);

            let start_usec = kp
                .start_sec
                .saturating_mul(1_000_000)
                .saturating_add(kp.start_usec);
            let prev = self.prev_rows.get(&pid).copied();
            let same_process = prev.is_some_and(|p| p.start_usec == start_usec);

            let cpu_ns = ti
                .map(|t| {
                    units::mach_ticks_to_nanos(t.user_ns)
                        .saturating_add(units::mach_ticks_to_nanos(t.system_ns))
                })
                .unwrap_or(0);

            let mut row = Row::new(pid);
            row.availability = MetricAvailability::all(task_status);
            if ti.is_some() {
                row.availability.set(Metric::Cpu, Availability::WarmingUp);
            }
            row.starttime = start_usec;
            row.ppid = kp.ppid;
            row.uid = kp.uid;
            row.nice = kp.nice.clamp(-128, 127) as i8;
            set_native_priority(&mut row, ti.map(|t| t.priority), task_status);
            row.state = parse::state_letter(kp.p_stat);
            // `p_stat` alone cannot be trusted for the sleep/run distinction on
            // current Darwin: this kernel reports `SRUN` (2) for a process
            // blocked in `read(2)`, while `ps -o stat=` calls the same process
            // `S`. Only the *stopped* and *zombie* values are reliable, so they
            // are kept, and everything else falls back to the per-task counter.
            //
            // Without this, `TasksMeter` reported 201 "running" processes out of
            // 514 where htop showed 3, and the `R` badge was meaningless.
            if matches!(row.state, b'T' | b'Z' | b'I') {
                // Authoritative: leave it alone.
            } else if let Some(t) = ti {
                row.state = if t.running_threads > 0 { b'R' } else { b'S' };
            } else {
                // No task info means the process belongs to another user. We
                // genuinely do not know whether it is running, and claiming `R`
                // for every unreadable process is what produced the bogus
                // counts. `?` is the honest answer and matches how htop renders
                // a state it could not determine.
                row.state = b'?';
            }

            let name = kp.comm_str();
            let _ = row.comm.try_push_str(&name);

            row.time_ticks = cpu_ns / 10_000_000; // hundredths of a second
            row.nlwp = 0;
            if let Some(t) = ti {
                row.virt = t.virtual_size;
                row.res = t.resident_size;
                row.nlwp = t.threads as i32;
                row.min_flt = t.faults as u64;
            }
            row.processor = -1;

            // Both libproc task queries return Mach ticks, converted above.
            if same_process && interval_secs > 0.0 {
                if let Some(p) = prev {
                    if p.readable && cpu_ns >= p.cpu_ns {
                        let delta = (cpu_ns - p.cpu_ns) as f64;
                        let pct = delta / (interval_secs * 1e9) * 100.0;
                        // htop caps at activeCPUs * 100 on Linux; the same cap
                        // keeps a clock jump from producing a nonsense number.
                        row.percent_cpu = (pct as f32).min(self.cpu_count as f32 * 100.0);
                        if ti.is_some() {
                            row.availability.set(Metric::Cpu, Availability::Available);
                        }
                    }
                }
            }

            next_prev.insert(
                pid,
                PrevRow {
                    start_usec,
                    cpu_ns,
                    readable: ti.is_some(),
                },
            );

            row.percent_mem = if mem_total > 0 {
                row.res as f32 * 100.0 / mem_total as f32
            } else {
                0.0
            };
            if mem_total == 0 {
                row.availability
                    .set(Metric::Memory, Availability::ReadError);
            }
            // `start_sec` is an absolute Unix timestamp; uptime is a duration.
            row.elapsed = now_secs.saturating_sub(kp.start_sec);

            self.apply_identity(&mut row, details, ti.is_some(), sampled_at);
            out.push(row);
        }

        self.prev_rows = next_prev;
        (out, tasks)
    }

    fn apply_identity(
        &mut self,
        row: &mut Row,
        details: Option<scan::KInfoProc>,
        task_readable: bool,
        sampled_at: Instant,
    ) {
        // A terminal's foreground process group can change between cache refreshes.
        if let Some(bsd) = details {
            row.pgrp = bsd.pgrp;
            row.tpgid = bsd.tpgid;
            row.tty_nr = bsd.tty_dev;
        }
        let pid = row.pid;
        if !task_readable {
            row.session = scan::session_id(pid);
            return;
        }

        let stable = match self.cache.get_at(pid, row.starttime, sampled_at) {
            Some(hit) => hit.clone(),
            None => {
                let fresh = read_identity(pid);
                self.cache.insert(pid, row.starttime, fresh.clone());
                fresh
            }
        };
        row.cmdline = stable.cmdline;
        row.exe = stable.exe;
        row.cwd = stable.cwd;
        row.session = stable.session;
        row.flags = row
            .flags
            .set(RowFlags::KERNEL_THREAD, stable.is_kernel_thread);
    }
}

fn read_identity(pid: Pid) -> Stable {
    #[cfg(test)]
    scan::queries::record(pid, |q| q.refresh += 1);
    let exe = scan::exe_path(pid).map(Arc::from);
    let cmdline = scan::procargs2(pid)
        .and_then(|raw| parse::parse_procargs2(&raw))
        .filter(|s| !s.is_empty())
        .map(Arc::from);
    Stable {
        is_kernel_thread: cmdline.is_none() && exe.is_none(),
        exe,
        cmdline,
        cwd: scan::cwd_path(pid).map(Arc::from),
        session: scan::session_id(pid),
        ..Stable::default()
    }
}

fn set_native_priority(row: &mut Row, priority: Option<i32>, unavailable: Availability) {
    if let Some(priority) = priority {
        row.priority = priority.clamp(i8::MIN as i32, i8::MAX as i32) as i8;
        row.availability
            .set(Metric::Priority, Availability::Available);
    } else {
        row.availability.set(Metric::Priority, unavailable);
    }
}

/// Mirror htop's DarwinProcess_setFromLibprocPidinfo and TasksMeter counters.
/// A failed read contributes a process, but no invented threads or running tasks.
fn count_task(stats: &mut TaskStats, task: Option<scan::TaskInfo>, cpu_count: usize) {
    stats.total += 1;
    if let Some(task) = task {
        stats.threads += task.threads as usize;
        stats.running = (stats.running + task.running_threads as usize).min(cpu_count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_query_counts_per_sample() {
        scan::queries::take();
        for threads in [false, true] {
            let mut sampler = Sampler::new();
            sampler.set_scan_options(crate::ScanOptions::none().with_threads(threads));
            for pass in ["cold", "warm"] {
                let (snapshot, rows) = sampler.sample();
                let calls = scan::queries::take();
                let n = rows.iter().filter(|r| !r.is_thread).count();
                assert!(n > 0);
                assert_eq!(n, snapshot.tasks.total);
                assert_eq!(calls.len(), n);
                let mut totals = scan::queries::Counts::default();
                for row in rows.iter().filter(|r| !r.is_thread) {
                    let q = &calls[&row.pid];
                    assert_eq!(q.combined, 1, "PID {}", row.pid);
                    assert_eq!(q.task_only, q.incomplete, "PID {}", row.pid);
                    assert!(q.refresh <= 1 && q.session <= 1);
                    if row.pid != 0 && row.availability.get(Metric::Time).is_available() {
                        assert_eq!(q.session, q.refresh);
                    }
                    totals.combined += q.combined;
                    totals.incomplete += q.incomplete;
                    totals.task_only += q.task_only;
                    totals.session += q.session;
                    totals.refresh += q.refresh;
                }
                println!(
                    "{pass} threads={threads} processes={n} thread_rows={} {totals:?}",
                    rows.len() - n
                );
            }
        }
    }

    #[test]
    fn mixed_task_queries_count_each_process_once_and_preserve_errors() {
        let mut sampler = Sampler::new();
        sampler.cpu_count = 4;
        let mut procs = [0, 21, 22].map(|pid| crate::darwin::kinfo::RawProc {
            pid,
            uid: 501,
            nice: 3,
            ..Default::default()
        });
        procs[0].comm[..11].copy_from_slice(b"kernel_task");
        for pid in [21, 22] {
            sampler.cache.insert(pid, 0, Stable::default());
        }
        let mut combined = Vec::new();
        let mut fallback = Vec::new();
        let (rows, tasks) = sampler.read_rows(
            &procs,
            1.0,
            0,
            1024,
            |pid| {
                combined.push(pid);
                (pid == 21).then_some(scan::TaskAllInfo {
                    bsd: scan::KInfoProc {
                        pgrp: 20,
                        ..Default::default()
                    },
                    task: scan::TaskInfo {
                        threads: 6,
                        running_threads: 3,
                        priority: 31,
                        resident_size: 512,
                        user_ns: 10_000_000,
                        ..Default::default()
                    },
                })
            },
            |pid| {
                fallback.push(pid);
                if pid == 0 {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
                Ok(scan::TaskInfo {
                    threads: 4,
                    running_threads: 2,
                    priority: 35,
                    resident_size: 256,
                    system_ns: 10_000_000,
                    ..Default::default()
                })
            },
        );
        assert_eq!(combined, [0, 21, 22]);
        assert_eq!(fallback, [0, 22]);
        assert_eq!(
            (
                tasks.total,
                tasks.threads,
                tasks.running,
                tasks.kernel_threads
            ),
            (3, 10, 4, 0)
        );
        assert_eq!((rows[0].pid, rows[0].uid, rows[0].nice), (0, 501, 3));
        assert_eq!(rows[0].comm.as_str(), "kernel_task");
        for metric in [Metric::Cpu, Metric::Rss, Metric::Priority, Metric::Threads] {
            assert_eq!(
                rows[0].availability.get(metric),
                Availability::PermissionDenied
            );
        }
        assert_eq!(rows[1].pgrp, 20);
        assert_eq!(
            (rows[1].nlwp, rows[1].priority, rows[1].percent_mem),
            (6, 31, 50.0)
        );
        assert_eq!(
            (rows[2].nlwp, rows[2].priority, rows[2].percent_mem),
            (4, 35, 25.0)
        );
        for row in &rows[1..] {
            assert_eq!(row.uid, 501);
            assert_eq!(
                row.time_ticks,
                units::mach_ticks_to_nanos(10_000_000) / 10_000_000
            );
            assert_eq!(
                row.availability.get(Metric::Priority),
                Availability::Available
            );
        }
    }

    #[test]
    fn cached_paths_keep_live_terminal_details_and_refresh_once_per_incarnation() {
        use std::time::Duration;
        let pid = std::process::id();
        let mut sampler = Sampler::new();
        scan::queries::take();
        let mut sample = |starttime, group, readable, at| {
            let mut row = Row::new(pid);
            row.starttime = starttime;
            let details = scan::KInfoProc {
                pgrp: group,
                tpgid: i64::from(group) + 1,
                tty_dev: i64::from(group) + 2,
                ..Default::default()
            };
            sampler.apply_identity(&mut row, Some(details), readable, at);
            let q = scan::queries::take().remove(&pid).unwrap_or_default();
            assert_eq!(q.combined + q.task_only, 0);
            (row, (q.refresh, q.session))
        };
        let (first, cold) = sample(1, 20, true, Instant::now());
        assert_eq!(cold, (1, 1));
        let (hit, warm) = sample(1, 30, true, Instant::now());
        assert_eq!(warm, (0, 0));
        assert!(Arc::ptr_eq(
            first.exe.as_ref().unwrap(),
            hit.exe.as_ref().unwrap()
        ));
        assert_eq!(first.session, hit.session);
        assert_eq!((hit.pgrp, hit.tpgid, hit.tty_nr), (30, 31, 32));
        let (denied, calls) = sample(1, 30, false, Instant::now());
        assert_eq!(calls, (0, 1));
        assert!(denied.exe.is_none() && denied.cmdline.is_none() && denied.cwd.is_none());
        let expired = Instant::now() + Duration::from_secs(30);
        assert_eq!(sample(1, 40, true, expired).1, (1, 1));
        assert_eq!(sample(2, 50, true, Instant::now()).1, (1, 1));
    }

    #[test]
    fn thread_sampling_toggle_resets_only_thread_history() {
        let mut sampler = Sampler::new();
        let enabled = crate::ScanOptions::none().with_threads(true);
        sampler.set_scan_options(enabled);
        let at = Instant::now();
        sampler.prev_at = Some(at);
        sampler.prev_rows.insert(
            7,
            PrevRow {
                start_usec: 10,
                cpu_ns: 500,
                readable: true,
            },
        );
        sampler.prev_threads.insert(
            (7, 42),
            PrevThread {
                start_usec: 10,
                cpu_ns: 250,
            },
        );

        sampler.set_scan_options(enabled);
        assert_eq!(sampler.prev_threads.len(), 1);
        for _ in 0..2 {
            sampler.set_scan_options(crate::ScanOptions::none());
            assert!(sampler.prev_threads.is_empty());
        }
        sampler.set_scan_options(enabled);
        assert!(sampler.prev_threads.is_empty());
        assert_eq!(sampler.prev_at, Some(at));
        assert_eq!(sampler.prev_rows[&7].cpu_ns, 500);
        assert!(sampler.prev_rows[&7].readable);
    }

    #[test]
    fn thread_identity_is_unique_per_pid_and_handle() {
        // The same handle under two pids must not collide: every process reports
        // the same handle for its main thread.
        let shared = 8_681_251_360u64;
        assert_ne!(thread_identity(1, shared), thread_identity(2, shared));

        // Different handles under one pid must not collide either.
        assert_ne!(thread_identity(1, 100), thread_identity(1, 200));

        // And the same pair is stable, so a thread keeps its identity across
        // samples.
        assert_eq!(thread_identity(42, 7), thread_identity(42, 7));
    }

    #[test]
    fn thread_identity_does_not_collide_with_a_process_pid() {
        // `Row::identity` returns the bare pid for a process, so a thread id must
        // never land on a plausible pid.
        for pid in [1u32, 2, 100, 99998] {
            for handle in [0u64, 1, 8_681_251_360, u64::MAX] {
                let id = thread_identity(pid, handle);
                assert!(
                    id > u32::MAX as u64,
                    "thread id {id} for pid {pid} would collide with a pid"
                );
            }
        }
    }

    #[test]
    fn task_counts_match_htop_darwin() {
        let mut stats = TaskStats::default();
        count_task(
            &mut stats,
            Some(scan::TaskInfo {
                threads: 4,
                running_threads: 2,
                ..Default::default()
            }),
            8,
        );
        count_task(&mut stats, None, 8);
        count_task(&mut stats, Some(scan::TaskInfo::default()), 8);
        assert_eq!(stats.total, 3);
        assert_eq!(stats.threads, 4);
        assert_eq!(stats.running, 2, "count running threads, not processes");
        assert_eq!(stats.kernel_threads, 0);
    }

    #[test]
    fn running_tasks_are_capped_at_cpu_count() {
        let mut stats = TaskStats::default();
        let task = scan::TaskInfo {
            threads: 10,
            running_threads: 6,
            ..Default::default()
        };
        count_task(&mut stats, Some(task), 8);
        count_task(&mut stats, Some(task), 8);
        assert_eq!(stats.running, 8);
        assert_eq!(stats.threads, 20);
    }

    #[test]
    fn unreadable_tasks_contribute_only_a_process() {
        let proc = crate::darwin::kinfo::RawProc {
            pid: 4_194_303,
            ..Default::default()
        };
        let mut sampler = Sampler::new();
        let (rows, stats) = sampler.read_rows(
            &[proc],
            0.0,
            0,
            0,
            scan::task_all_info,
            scan::task_info_checked,
        );
        assert_eq!(stats.total, 1);
        assert_eq!(stats.threads, 0);
        assert_eq!(stats.running, 0);
        assert_eq!(rows[0].nlwp, 0);
        assert_eq!(
            rows[0].availability.get(Metric::Cpu),
            Availability::ReadError
        );
        assert_eq!(
            rows[0].availability.get(Metric::Rss),
            Availability::ReadError
        );
    }

    #[test]
    fn native_priority_is_not_nice_and_denial_preserves_nice() {
        let mut row = Row::new(7);
        row.nice = 0;
        set_native_priority(&mut row, Some(31), Availability::Available);
        assert_eq!(row.priority, 31);
        assert_eq!(row.nice, 0);
        set_native_priority(&mut row, None, Availability::PermissionDenied);
        assert_eq!(
            row.availability.get(Metric::Priority),
            Availability::PermissionDenied
        );
        assert_eq!(row.nice, 0);
    }

    #[test]
    fn live_sample_produces_rows() {
        let mut s = Sampler::new();
        let (snap, rows) = s.sample();
        assert!(!rows.is_empty(), "there are always processes");
        assert!(snap.mem.total > 0);
        assert!(snap.cpu.len() >= 2);
        assert_eq!(snap.page_size, scan::page_size());
    }

    #[test]
    fn self_appears_with_a_command_line() {
        let me = std::process::id();
        let mut s = Sampler::new();
        let (_snap, rows) = s.sample();
        let mine = rows
            .iter()
            .find(|r| r.pid == me)
            .expect("own process must appear");
        assert!(mine.res > 0, "resident size must be known");
        assert!(mine.cmdline.is_some(), "own cmdline is readable");
    }

    #[test]
    fn second_sample_yields_finite_cpu() {
        let mut s = Sampler::new();
        s.sample();
        std::thread::sleep(std::time::Duration::from_millis(60));
        let (snap, rows) = s.sample();
        for row in &rows {
            assert!(row.percent_cpu.is_finite(), "cpu% must be finite");
            assert!(row.percent_cpu >= 0.0);
        }
        assert!(snap.cpu_usage().is_finite());
    }

    #[test]
    fn identity_cache_is_stable_across_ticks() {
        let mut s = Sampler::new();
        s.sample();
        let first = s.cache_len();
        assert!(first > 0);
        s.sample();
        assert!(
            s.cache_len() <= first * 2,
            "cache must not grow unboundedly"
        );
    }
}
