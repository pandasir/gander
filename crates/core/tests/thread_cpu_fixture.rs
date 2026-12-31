//! Deterministic interval and owner tests for the Linux sampler, runnable on any Unix.
#![cfg(unix)]

use gander_core::metrics::{Availability, Metric};
use gander_core::row::{Field, Row};
use gander_core::table::Visibility;
use gander_core::{linux::system::Sampler, PlatformSampler, ScanOptions};
use std::fs;
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("gander-thread-cpu-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("42/task/43")).unwrap();
        fs::write(root.join("42/stat"), Self::stat(42, 1, 100)).unwrap();
        fs::write(root.join("42/status"), "Uid:\t1000\t1000\t1000\t1000\n").unwrap();
        fs::write(root.join("42/cmdline"), b"leader\0").unwrap();
        Self(root)
    }

    fn stat(pid: u32, ticks: u64, start: u64) -> String {
        format!("{pid} (worker) R 1 42 42 0 -1 0 0 0 0 0 {ticks} 0 0 0 20 0 2 0 {start} 4096 1 0\n")
    }

    fn sample_data(&self, host: u64, ticks: u64, start: u64) {
        fs::write(self.0.join("stat"), format!("cpu {host} 0 0 0 0 0 0 0 0 0\ncpu0 {} 0 0 0 0 0 0 0 0 0\ncpu1 {} 0 0 0 0 0 0 0 0 0\n", host / 2, host / 2)).unwrap();
        fs::write(self.0.join("42/task/43/stat"), Self::stat(43, ticks, start)).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[track_caller]
fn assert_family_owner(rows: &[Row], expected: Option<u32>) {
    assert_eq!(rows.len(), 2);
    for pid in [42, 43] {
        let row = rows.iter().find(|row| row.pid == pid).unwrap();
        assert_eq!(row.is_thread, pid == 43);
        assert_eq!(row.uid, expected.unwrap_or(0), "PID {pid}");
        assert_eq!(row.uid_known(), expected.is_some(), "PID {pid}");
        for uid in [0, 1000] {
            let filter = Visibility {
                uid: Some(uid),
                ..Default::default()
            };
            assert_eq!(
                filter.allows(row),
                expected == Some(uid),
                "PID {pid}, UID {uid}"
            );
        }
    }
}

#[test]
fn thread_cpu_uses_consecutive_observations_only() {
    let fixture = Fixture::new();
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    for (host, ticks, start, percent, status) in [
        (1000, 500, 200, 0.0, Availability::WarmingUp), // first observation
        (1200, 500, 200, 0.0, Availability::Available), // idle
        (1400, 600, 200, 100.0, Availability::Available), // one core
        (1600, 700, 201, 0.0, Availability::WarmingUp), // reused TID
        (1800, 1, 201, 0.0, Availability::WarmingUp),   // counter reset
        (2000, 26, 201, 25.0, Availability::Available), // new baseline
    ] {
        fixture.sample_data(host, ticks, start);
        let rows = sampler.sample().1;
        let thread = rows.iter().find(|r| r.pid == 43).unwrap();
        assert_eq!(thread.percent_cpu, percent, "host ticks {host}");
        assert_eq!(
            thread.availability.get(Metric::Cpu),
            status,
            "host ticks {host}"
        );
    }
    sampler.set_scan_options(ScanOptions::none().with_threads(false));
    fixture.sample_data(2200, 100, 201);
    assert!(sampler.sample().1.iter().all(|row| !row.is_thread));
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    fixture.sample_data(2400, 200, 201);
    let rows = sampler.sample().1;
    let row = rows.iter().find(|r| r.pid == 43).unwrap();
    assert_eq!(row.percent_cpu, 0.0);
    assert_eq!(row.availability.get(Metric::Cpu), Availability::WarmingUp);
    assert_eq!(row.uid, 1000);
    assert_eq!(row.cmdline.as_deref(), Some("leader"));
    fixture.sample_data(2600, 225, 201);
    let rows = sampler.sample().1;
    let row = rows.iter().find(|r| r.pid == 43).unwrap();
    assert_eq!(row.percent_cpu, 25.0);
    assert_eq!(row.availability.get(Metric::Cpu), Availability::Available);
    assert_eq!(
        sampler.cache_len(),
        1,
        "thread start time must not create a leader cache entry"
    );
}

#[test]
fn thread_and_process_use_their_own_processor_and_policy() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 0, 200);
    for (path, cpu, policy) in [("42/stat", "0", "0"), ("42/task/43/stat", "7", "2")] {
        let path = fixture.0.join(path);
        let stat = fs::read_to_string(&path).unwrap();
        let mut fields: Vec<_> = stat.split_ascii_whitespace().collect();
        fields.resize(38, "0");
        // Fields 39-42 are processor, real-time priority, policy and I/O delay.
        fields.extend([cpu, "9", policy, "17"]);
        fs::write(path, fields.join(" ")).unwrap();
    }

    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    let rows = sampler.sample().1;
    for (pid, cpu, policy) in [(42, 0, 0), (43, 7, 2)] {
        let row = rows.iter().find(|r| r.pid == pid).unwrap();
        assert!(row.availability.field(Field::Processor).is_available());
        assert!(row.availability.field(Field::SchedPolicy).is_available());
        assert_eq!(row.processor, cpu);
        assert_eq!(row.sched_policy, policy);
    }
}

#[test]
fn missing_and_invalid_threads_leave_readable_siblings_intact() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 50, 200);
    let task = fixture.0.join("42/task");
    fs::create_dir(task.join("44")).unwrap(); // vanished between enumeration and open
    fs::create_dir(task.join("45")).unwrap();
    fs::write(task.join("45/stat"), "45 ").unwrap();
    fs::create_dir_all(task.join("46/stat")).unwrap(); // read fails, even as root
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    assert_family_owner(&sampler.sample().1, Some(1000));

    fixture.sample_data(1200, 75, 200);
    let rows = sampler.sample().1;
    assert_family_owner(&rows, Some(1000));
    let thread = rows.iter().find(|r| r.pid == 43).unwrap();
    assert_eq!(thread.time_ticks, 75);
    assert_eq!(thread.percent_cpu, 25.0);
    assert_eq!(
        thread.availability.get(Metric::Cpu),
        Availability::Available
    );
}

#[test]
fn serial_and_rayon_scans_match_for_every_process_and_thread() {
    // Reach PAR_THRESHOLD in both the PID pass and the non-leader TID pass.
    const COUNT: u32 = 512;
    let fixture = Fixture::new();
    let root = fixture.0.join("parallel");
    fs::create_dir(&root).unwrap();
    let mut serial = Sampler::new(&root);
    let mut parallel = Sampler::new(&root);
    serial.use_rayon = false;
    parallel.use_rayon = true;
    let options = ScanOptions::none().with_threads(true);
    serial.set_scan_options(options);
    parallel.set_scan_options(options);
    let workers = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .unwrap();
    let padding = " 0".repeat(14); // stat fields 25-38

    for pass in 0..=1 {
        let core_ticks = 100 * (pass + 1);
        let host = format!(
            "cpu {} 0 0 0\ncpu0 {core_ticks} 0 0 0\ncpu1 {core_ticks} 0 0 0\n",
            2 * core_ticks
        );
        fs::write(root.join("stat"), host).unwrap();
        for pid in 1..=COUNT {
            let tid = pid + COUNT;
            let process = root.join(pid.to_string());
            let thread = process.join("task").join(tid.to_string());
            if pass == 0 {
                fs::create_dir_all(&thread).unwrap();
                fs::write(process.join("cmdline"), format!("process-{pid}\0")).unwrap();
                fs::write(
                    process.join("status"),
                    format!("Uid:\t{pid}\t{pid}\t{pid}\t{pid}\n"),
                )
                .unwrap();
            }
            for (id, path) in [(pid, process), (tid, thread)] {
                let ticks = id + pass * (id % 7);
                let cpu = id % 2;
                let policy = id % 3;
                let stat = format!(
                    "{id} (task-{id}) R 1 {pid} 1 0 -1 0 0 0 0 0 {ticks} 0 0 0 20 0 2 0 {id} 4096 1{padding} {cpu} 0 {policy}\n"
                );
                fs::write(path.join("stat"), stat).unwrap();
            }
        }

        // Compare both modes to the same independent expectations by PID/TID,
        // regardless of filesystem or worker discovery order.
        let sequential = serial.sample().1;
        let concurrent = workers.install(|| parallel.sample().1);
        for mut rows in [sequential, concurrent] {
            rows.sort_unstable_by_key(|row| row.pid);
            assert_eq!(rows.len(), 2 * COUNT as usize);
            for (id, row) in (1..=2 * COUNT).zip(&rows) {
                let pid = if id > COUNT { id - COUNT } else { id };
                assert_eq!(row.pid, id);
                assert_eq!(row.tgid, pid);
                assert_eq!(row.is_thread, id > COUNT);
                assert_eq!(row.thread_id, (id > COUNT).then_some(u64::from(id)));
                assert_eq!(row.identity(), u64::from(id));
                assert_eq!(row.starttime, u64::from(id));
                assert_eq!(row.comm.as_str(), format!("task-{id}"));
                assert_eq!(row.cmdline.as_deref().unwrap(), format!("process-{pid}"));
                assert!(row.uid_known());
                assert_eq!(row.uid, pid);
                assert_eq!(row.processor, (id % 2) as i32);
                assert_eq!(row.sched_policy, (id % 3) as u8);
                assert!(row.availability.get(Metric::Processor).is_available());
                assert!(row.availability.get(Metric::SchedPolicy).is_available());
                assert_eq!(row.time_ticks, u64::from(id + pass * (id % 7)));
                assert_eq!(row.percent_cpu, (pass * (id % 7)) as f32);
                let status = if pass == 0 {
                    Availability::WarmingUp
                } else {
                    Availability::Available
                };
                assert_eq!(row.availability.get(Metric::Cpu), status);
            }
        }
    }
}

#[test]
fn stale_cache_entries_are_removed_even_when_live_set_is_larger() {
    use gander_core::table::{Cache, Stable};
    let mut cache = Cache::new();
    cache.insert(1, 10, Stable::default());
    cache.insert(2, 20, Stable::default());
    let live: Vec<_> = std::iter::once((2, 20))
        .chain((3..1003).map(|pid| (pid, 30)))
        .collect();
    cache.retain_live(&live);
    assert!(cache.get(1, 10).is_none());
    assert!(cache.get(2, 20).is_some());
}

#[test]
fn damaged_stat_preserves_independently_readable_owners() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 0, 200);
    fs::write(fixture.0.join("42/stat"), "invalid stat").unwrap();
    let status = fixture.0.join("42/status");
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));

    // The second UID is effective, even when the real UID differs.
    for (contents, expected) in [
        (Some("Uid:\t1000\t0\t0\t0\n"), Some(0)),
        (Some("Uid:\t0\t1000\t1000\t1000\n"), Some(1000)),
        (None, None),
        (Some("Name:\tworker\n"), None),
        (Some("Uid:\t0\tinvalid\t0\t0\n"), None),
    ] {
        match contents {
            Some(text) => fs::write(&status, text).unwrap(),
            None => fs::remove_file(&status).unwrap(),
        }
        let rows = sampler.sample().1;
        assert_family_owner(&rows, expected);
        let leader = rows.iter().find(|row| !row.is_thread).unwrap();
        assert_eq!(
            leader.availability.get(Metric::Cpu),
            Availability::ReadError
        );
        assert_eq!(
            leader.availability.get(Metric::Rss),
            Availability::ReadError
        );
    }
}

#[test]
fn missing_stat_skips_exited_process_and_its_threads() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 0, 200);
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    assert_family_owner(&sampler.sample().1, Some(1000));

    // Keep the directory and status so the PID is still enumerated.
    fs::remove_file(fixture.0.join("42/stat")).unwrap();
    assert!(sampler.sample().1.is_empty());
    assert_eq!(sampler.cache_len(), 0);
}

#[test]
fn unreadable_owner_is_not_treated_as_root() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.0.join("42/status")).unwrap();
    fixture.sample_data(1000, 0, 200);
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    let rows = sampler.sample().1;
    assert_family_owner(&rows, None);
    for row in &rows {
        assert_eq!(row.availability.get(Metric::Rss), Availability::Available);
    }

    // Losing the stat record invalidates the cached incarnation. The next
    // successful read must refresh both rows even with the same start time.
    fs::write(fixture.0.join("42/stat"), "invalid stat").unwrap();
    assert_family_owner(&sampler.sample().1, None);
    fs::write(
        fixture.0.join("42/status"),
        "Uid:\t1000\t1000\t1000\t1000\n",
    )
    .unwrap();
    fs::write(fixture.0.join("42/stat"), Fixture::stat(42, 2, 100)).unwrap();
    assert_family_owner(&sampler.sample().1, Some(1000));
}

#[test]
fn reused_pid_reads_new_metadata() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 0, 200);
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    let first = sampler.sample().1;
    assert_family_owner(&first, Some(1000));
    assert!(first.iter().all(|r| r.cmdline.as_deref() == Some("leader")));

    fs::write(fixture.0.join("42/stat"), Fixture::stat(42, 1, 101)).unwrap();
    fs::write(fixture.0.join("42/cmdline"), b"replacement\0").unwrap();
    fs::remove_file(fixture.0.join("42/status")).unwrap();
    fixture.sample_data(1200, 0, 201);
    let second = sampler.sample().1;
    assert_family_owner(&second, None);
    assert!(second
        .iter()
        .all(|r| r.cmdline.as_deref() == Some("replacement")));
    assert_eq!(sampler.cache_len(), 1);

    fs::write(fixture.0.join("42/stat"), Fixture::stat(42, 1, 102)).unwrap();
    fs::write(fixture.0.join("42/status"), "Uid:\t0\t0\t0\t0\n").unwrap();
    fixture.sample_data(1400, 0, 202);
    assert_family_owner(&sampler.sample().1, Some(0));
    assert_eq!(sampler.cache_len(), 1);
}
