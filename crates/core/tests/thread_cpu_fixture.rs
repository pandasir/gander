//! Deterministic interval tests for the Linux sampler, runnable on any Unix.
#![cfg(unix)]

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

#[test]
fn thread_cpu_uses_consecutive_observations_only() {
    let fixture = Fixture::new();
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    let mut sample = |host, ticks, start| {
        fixture.sample_data(host, ticks, start);
        sampler
            .sample()
            .1
            .into_iter()
            .find(|r| r.pid == 43)
            .unwrap()
            .percent_cpu
    };
    assert_eq!(sample(1000, 500, 200), 0.0); // first observation
    assert_eq!(sample(1200, 500, 200), 0.0); // idle
    assert_eq!(sample(1400, 600, 200), 100.0); // one core
    assert_eq!(sample(1600, 700, 201), 0.0); // reused TID
    assert_eq!(sample(1800, 1, 201), 0.0); // counter reset
    drop(sample);
    sampler.set_scan_options(ScanOptions::none().with_threads(false));
    fixture.sample_data(2000, 100, 201);
    sampler.sample();
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    fixture.sample_data(2200, 200, 201);
    let row = sampler
        .sample()
        .1
        .into_iter()
        .find(|r| r.pid == 43)
        .unwrap();
    assert_eq!(row.percent_cpu, 0.0);
    assert_eq!(row.uid, 1000);
    assert_eq!(row.cmdline.as_deref(), Some("leader"));
    assert_eq!(
        sampler.cache_len(),
        1,
        "thread start time must not create a leader cache entry"
    );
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
fn unreadable_owner_is_not_treated_as_root() {
    let fixture = Fixture::new();
    fs::remove_file(fixture.0.join("42/status")).unwrap();
    fixture.sample_data(1000, 0, 200);
    let mut sampler = Sampler::new(&fixture.0);
    sampler.set_scan_options(ScanOptions::none().with_threads(true));
    let rows = sampler.sample().1;
    let row = rows.iter().find(|r| r.pid == 42).unwrap();
    assert!(!row.uid_known());
    assert!(!rows.iter().find(|r| r.pid == 43).unwrap().uid_known());
    let visibility = gander_core::table::Visibility {
        uid: Some(0),
        ..Default::default()
    };
    assert!(!visibility.allows(row));
}

#[test]
fn reused_pid_reads_new_metadata() {
    let fixture = Fixture::new();
    fixture.sample_data(1000, 0, 200);
    let mut sampler = Sampler::new(&fixture.0);
    let first = sampler
        .sample()
        .1
        .into_iter()
        .find(|r| r.pid == 42)
        .unwrap();
    assert_eq!(first.cmdline.as_deref(), Some("leader"));
    fs::write(fixture.0.join("42/stat"), Fixture::stat(42, 1, 101)).unwrap();
    fs::write(fixture.0.join("42/cmdline"), b"replacement\0").unwrap();
    fixture.sample_data(1200, 0, 200);
    let second = sampler
        .sample()
        .1
        .into_iter()
        .find(|r| r.pid == 42)
        .unwrap();
    assert_eq!(second.cmdline.as_deref(), Some("replacement"));
    assert_eq!(sampler.cache_len(), 1);
}
