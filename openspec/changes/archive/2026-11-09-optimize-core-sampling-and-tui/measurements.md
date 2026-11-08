# Measurements

## Initial tree rendering

- Platform: macOS arm64, sandboxed environment.
- Command from a directory outside `/Users/panda` with the local crates.io cache: `CARGO_HOME=/tmp/gander-cargo-review cargo bench --manifest-path /Users/panda/www/gander/Cargo.toml -p gander-tui --bench render --offline`.
- Workload: 10,000 synthetic rows in a binary tree, 120×40 viewport, 100 explicitly requested redraws, default config; release build. Mean per requested frame: **1.511 ms** (151.072 ms total). This measures rendering, not real terminal I/O or idle CPU.
- The pre-existing release binary was version 0.6.6, so the baseline was built instead from a clean `git archive HEAD` checkout in `/tmp/gander-before`.

## Cached tree rendering

The same synthetic benchmark after caching view decorations and bar maxima: 100 explicitly requested redraws in 15.428 ms, or **154.3 µs/frame**. This excludes the one-time work to rebuild the view and is not a claim about overall application CPU usage.

## Metadata clone allocation experiment

Command: `CARGO_HOME=/tmp/gander-cargo-review cargo bench --manifest-path /Users/panda/www/gander/Cargo.toml -p gander-core --bench metadata --offline`. On macOS arm64, 100,000 clones of an owned three-string `Stable` produced 300,000 allocations and took 10.31 ms. Cloning an `Arc<Stable>` prototype instead produced zero allocations and took 2.23 ms. This isolates clone overhead; it is not a sampler benchmark and does not account for changing public `Row` field types.

The same benchmark scanned the four-process fixture 1,000 times with a warmed cache. A separate build of the original `HEAD` under `/tmp/gander-before` took 265.5 ms and 71,000 allocations; the current build took 287.9 ms and 72,000 allocations. The additional allocation per sample comes from checking cache liveness regardless of row count. These short, sequential single runs are noisy and are not representative of a live system. The user chose to keep public `Box<str>` fields despite the prototype's lower allocation count.

With real macOS process inspection enabled, the same benchmark sampled 10 times after warm-up. Original: 540 processes, 15,840 allocations and 16.52 ms without threads; 2,324 thread rows, 108,080 allocations and 37.84 ms with threads. Current: 543 processes, 16,000 allocations and 12.15 ms without threads; 2,336 thread rows, 108,878 allocations and 39.64 ms with threads. Process counts and system activity varied, so these are not controlled speedup estimates.

## Idle TUI and batch sampling

Run `python3 -u openspec/changes/archive/2026-11-09-optimize-core-sampling-and-tui/benchmark_idle.py <release-binary>` with access to process inspection. The script uses a temporary config and a 120×40 pseudo-terminal for six seconds at a 1,500 ms sample interval, then quits normally. Original: 499 processes / 2,248 threads, 0.1979 CPU seconds, 10,273 output bytes, exit 0. Current: 515 processes / 2,271 threads, 0.0553 CPU seconds, 7,119 output bytes, exit 0. Terminal bytes measure changed output, not the number of application redraws; the deterministic redraw test verifies that idle polls alone cause none. The first current run exposed a terminal cleanup panic and is excluded after its fix; the final run above verifies normal exit.

Run `python3 -u openspec/changes/archive/2026-11-09-optimize-core-sampling-and-tui/benchmark_scan.py <release-binary>` for ten batch samples at 100 ms delay. Original (528 processes / 2,323 threads): 0.0465 CPU seconds without threads and 0.0953 with threads. Current (554 processes / 2,402 threads): 0.0549 without threads and 0.0948 with threads. These single runs include startup and do not isolate sampling from process churn.

## Validation

The workspace test suite passed on macOS with process inspection enabled and in an offline Linux Rust container with a read-only source mount. The full workspace also passed `cargo check --target x86_64-unknown-freebsd`; no FreeBSD live host was available. New Rust files passed `rustfmt --check`. The workspace-wide `cargo fmt --check` reports pre-existing formatting differences with the installed rustfmt, including in unchanged `affinity.rs`; the original `HEAD` checkout reports the same class of differences, so unrelated files were not reformatted. Existing config and CLI tests passed, and JSON retains existing fields while adding the authorized `uid_known` flag.
