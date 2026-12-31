//! Count allocations for cached metadata, individual stat reads and full scans.
use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn stat_allocations<T>(name: &str, mut read: impl FnMut() -> T) {
    const READS: usize = 10_000;
    black_box(read());
    let start = Instant::now();
    let before = ALLOCS.load(Ordering::Relaxed);
    for _ in 0..READS {
        black_box(read());
    }
    let allocations = ALLOCS.load(Ordering::Relaxed) - before;
    let elapsed = start.elapsed();
    println!("{name}: reads={READS} allocations={allocations} elapsed={elapsed:?}");
}

fn main() {
    let value = gander_core::table::Stable {
        cmdline: Some("/usr/bin/example --serve".into()),
        exe: Some("/usr/bin/example".into()),
        cwd: Some("/tmp/work".into()),
        ..Default::default()
    };
    let shared = Arc::new(value.clone());
    for (name, shared_mode) in [("owned", false), ("shared-record-prototype", true)] {
        let before = ALLOCS.load(Ordering::Relaxed);
        let start = Instant::now();
        for _ in 0..100_000 {
            if shared_mode {
                black_box(shared.clone());
            } else {
                black_box(value.clone());
            }
        }
        let elapsed = start.elapsed();
        let allocations = ALLOCS.load(Ordering::Relaxed) - before;
        println!("{name}: clones=100000 allocations={allocations} elapsed={elapsed:?}");
    }

    use gander_core::PlatformSampler;
    let fixture = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/proc"));
    stat_allocations("fixture-stat", || {
        gander_core::linux::scan::read_stat_checked(fixture, 42).unwrap()
    });
    #[cfg(target_os = "linux")]
    {
        let pid = std::process::id();
        let root = Path::new("/proc");
        stat_allocations("process-stat", || {
            gander_core::linux::scan::read_stat_checked(root, pid).unwrap()
        });
        stat_allocations("thread-stat", || {
            gander_core::linux::scan::read_thread_stat(root, pid, pid).unwrap()
        });
    }

    let mut sampler = gander_core::linux::system::Sampler::new(fixture);
    sampler.sample();
    let before = ALLOCS.load(Ordering::Relaxed);
    let start = Instant::now();
    for _ in 0..1_000 {
        black_box(sampler.sample());
    }
    let elapsed = start.elapsed();
    let allocations = ALLOCS.load(Ordering::Relaxed) - before;
    println!("fixture-scan: rows=4 iterations=1000 allocations={allocations} elapsed={elapsed:?}");

    for threads in [false, true] {
        let mut sampler = gander_core::Sampler::default();
        sampler.set_scan_options(gander_core::ScanOptions::none().with_threads(threads));
        let (_, initial) = sampler.sample();
        let processes = initial.iter().filter(|r| !r.is_thread).count();
        let thread_count = initial.iter().filter(|r| r.is_thread).count();
        drop(initial);
        let before = ALLOCS.load(Ordering::Relaxed);
        let start = Instant::now();
        for _ in 0..10 {
            black_box(sampler.sample());
        }
        let elapsed = start.elapsed();
        let allocations = ALLOCS.load(Ordering::Relaxed) - before;
        println!("live-scan: threads={threads} processes={processes} thread_rows={thread_count} iterations=10 allocations={allocations} elapsed={elapsed:?}");
    }
}
