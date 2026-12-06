# Proposal

## Why

As `gander` has grown to support Linux, macOS, and FreeBSD alongside richer TUI features and gated per-process metrics (`threads`, `smaps`, `gpu`, `delayacct`), core and TUI modules have accumulated structural duplication, oversized single files (e.g. `app.rs` at 6.5k+ lines), and avoidable per-tick heap allocations when cloning cached process metadata into `Vec<Row>`. Addressing these now improves runtime efficiency, incremental compile times, and cross-platform maintainability.

## What Changes

- **Zero/low-allocation sampling**: Reuse `Vec<Row>` buffers across ticks and share immutable process identity strings (`cmdline`, `exe`, `cwd`, `cgroup`) via `Arc<str>` or cache references instead of per-row `Box<str>` clones.
- **Modularize oversized files**: Split `crates/tui/src/app.rs`, `crates/tui/src/meters_impl.rs`, and `crates/core/src/row.rs` into cohesive submodules with clear boundaries.
- **Unify cross-platform scan pipeline**: Extract shared cache lifecycle, delta/CPU% calculation, and row assembly skeleton from `linux/scan.rs`, `darwin/scan.rs`, and `freebsd/scan.rs` into a common core pipeline.
- **On-demand / parallel expensive column sampling**: Optimize `smaps_rollup`, `fdinfo` (GPU), and `delayacct` collection with viewport-aware on-demand sampling or bounded parallelism where appropriate.

## Capabilities

### New Capabilities

- `sampling-pipeline`: Shared cross-platform process sampling, cache lifecycle, and buffer-reusing row assembly contracts.
- `on-demand-metrics`: Viewport-aware or parallelized collection rules for expensive per-process metrics (`smaps`, `gpu`, `delayacct`).

### Modified Capabilities

<!-- None: existing user-facing TUI/CLI behavior remains compatible; internal architecture and sampling contracts are being formalized. -->

## Impact

- `crates/core/src/lib.rs`, `row.rs`, `table.rs`, `system.rs`
- `crates/core/src/{linux,darwin,freebsd}/scan.rs`
- `crates/tui/src/app.rs`, `meters_impl.rs`
