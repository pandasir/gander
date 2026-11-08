## Why

The core review found that Linux thread CPU percentages can use lifetime counters as interval deltas, and process metadata can remain stale for the lifetime of a PID. The TUI also repeats work when nothing changes and can leave the terminal altered on an initialization error; these problems affect correctness, responsiveness, and reliability.

## What Changes

- Preserve separate Linux thread CPU history across samples and handle first observations, thread reuse, and visibility changes safely.
- Refresh mutable process metadata with bounded staleness and retry failed reads while preserving process-incarnation identity; make Linux thread rows reuse their leader's metadata and evict stale cache entries correctly.
- Measure repeated string allocations and preserve the existing public Rust metadata field types, as selected by the user after evaluating the sharing trade-off.
- Redraw the TUI when state changes or time-dependent displays need updating, and cache table-wide rendering work between changes.
- Restore terminal state after partial initialization failures and stop the sampling worker on all ordinary return paths.
- Split the large TUI app module along state, input, rendering, and platform-query responsibilities without changing its behavior.
- Add regression coverage for multi-sample behavior and resource cleanup, and establish representative performance baselines before and after optimization.

## Capabilities

### New Capabilities

- `process-metadata-freshness`: Bound stale process metadata and ensure thread rows reflect their leader's identity.
- `tui-runtime-efficiency`: Specify responsive, change-driven rendering and terminal cleanup on initialization and runtime failures.

### Modified Capabilities

- `linux-cpu-percent`: Require thread CPU percentages to use matching consecutive thread observations and define behavior for missing history and reused identities.

## Impact

- Core Linux sampling and shared process cache; metadata handling on macOS and FreeBSD where applicable, preserving platform-specific permissions and unavailable values.
- TUI runtime, table rendering, module organization, and test infrastructure; existing CLI fields, key bindings and configuration remain compatible. JSON retains numeric `uid` and adds `uid_known` so unknown owners can be distinguished from root.
- Corrected values and refreshed metadata can change displayed and exported data. Performance gains are hypotheses until measured; no numeric improvement is asserted in advance.
- Existing tests include a thread identity self-comparison and insufficient multi-sample coverage. Regression tests and reproducible benchmarks will address these gaps.
