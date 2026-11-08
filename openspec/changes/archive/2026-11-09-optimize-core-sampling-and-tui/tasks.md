## 1. Baselines

- [x] 1.1 Record reproducible scan, allocation and idle TUI baselines for process-only and thread-enabled workloads, including process/thread counts, refresh settings and platform; retain commands and results for comparison.
- [x] 1.2 Establish a large synthetic table/tree rendering benchmark and capture baseline redraw count and time for a representative viewport.

## 2. Linux Thread CPU Correctness

- [x] 2.1 Introduce separate thread history with incarnation checks and clear it when thread sampling is disabled; verify an idle thread's accumulated ticks yield zero over two samples.
- [x] 2.2 Verify numerical interval CPU values, first observation, thread ID reuse, counter decrease, and disable/re-enable behavior with deterministic multi-sample tests.
- [x] 2.3 Replace the thread identity self-comparison in the live test with assertions against its actual leader; run the Linux thread tests and existing CPU conversion tests.

## 3. Metadata Freshness and Cache Ownership

- [x] 3.1 Add bounded refresh scheduling and retry of failed mutable metadata reads on Linux, macOS and FreeBSD where available; verify changes and failed-then-successful reads with controlled time and fixtures or platform-specific tests.
- [x] 3.2 Ensure a reused process ID cannot inherit the preceding incarnation's metadata; verify with a changed-starttime fixture.
- [x] 3.3 Make Linux threads inherit current leader metadata and evict cache entries against live process incarnations; test late-started threads, exited processes and a large surviving thread count.
- [x] 3.4 Measure metadata allocation costs and compare allocation counts and sampling time with the baseline; preserve the public Rust field types as requested after evaluating shared metadata.
- [x] 3.5 Verify refreshed command, executable deletion, cwd, owner and Linux cgroup/container values across multiple samples, including unavailable fields and permissions.

## 4. TUI Redraw and Rendering

- [x] 4.1 Implement dirty-state redraw and time-dependent display deadlines while retaining prompt sample delivery and input responsiveness; test idle polls, new samples, input, resize and a visible clock.
- [x] 4.2 Cache table-wide bar maxima and tree decorations by sample/view generation; verify invalidation on data, filter, tree mode and sort changes with rendering tests.
- [x] 4.3 Compare idle redraw count, CPU use and large-tree rendering against baseline; record conditions and results, including any regressions.

## 5. Terminal Lifecycle

- [x] 5.1 Guard partial terminal initialization and independently attempt cleanup of successful steps; inject failures after raw mode and alternate-screen setup and verify cleanup attempts.
- [x] 5.2 Guard worker shutdown and preserve the original operation error if cleanup also fails; test initialization and event-loop failure paths for worker termination and cleanup.

## 6. Maintainability and Integration

- [x] 6.1 Extract TUI input handling, rendering and platform information queries into focused modules without changing interfaces; run existing key handling and rendering tests after each extraction.
- [x] 6.2 Run formatting, workspace tests and relevant platform-specific live tests; record unavailable platforms or dependencies and confirm existing config, CLI and JSON fields remain compatible, with the authorized additive `uid_known` field.
- [x] 6.3 Update design/performance documentation to describe the implemented cache freshness, CPU history and redraw behavior; verify it matches the final code and recorded measurements.
