# Tasks

## 1. Zero/Low-Allocation Sampling & Shared Identity Strings

- [x] 1.1 Switch `cmdline`, `exe`, `cwd`, `cgroup`, and `container` fields in `Row` and `table::Stable` from `Option<Box<str>>` to `Option<Arc<str>>`, and verify `cargo test -p gander-core` passes.
- [x] 1.2 Add `PlatformSampler::sample_into(&mut self, out: &mut Vec<Row>) -> SystemSnapshot` and update TUI runtime loop to reuse the `Vec<Row>` buffer across ticks; verify with a unit test confirming buffer capacity reuse.

## 2. Modularize Oversized Files

- [x] 2.1 Split `crates/core/src/row.rs` into `row/mod.rs`, `row/field.rs`, and `row/render.rs`, and verify `cargo test -p gander-core` passes.
- [x] 2.2 Split `crates/tui/src/meters_impl.rs` into `meters_impl/` submodules by meter category, and verify `cargo test -p gander-tui` passes.
- [x] 2.3 Split `crates/tui/src/app.rs` into `app/mod.rs`, `app/events.rs`, `app/panels.rs`, and `app/state.rs`, and verify `cargo test -p gander-tui` passes.

## 3. Unify Cross-Platform Sampling Pipeline

- [x] 3.1 Extract shared cache eviction, `prev_ticks` matching, and CPU%/MEM% derivation into a common pipeline helper in `crates/core/src/table.rs` (or `pipeline.rs`), and add unit tests covering eviction and CPU% calculation.
- [x] 3.2 Migrate `linux/scan.rs`, `darwin/scan.rs`, and `freebsd/scan.rs` to use the shared pipeline helper, and verify `cargo check --workspace` and `cargo test --workspace` pass.

## 4. On-Demand & Parallel Expensive Metrics

- [x] 4.1 Extend `ScanOptions` to support optional visible-PID scoping for `smaps`, `gpu`, and `delayacct` when the active sort key does not depend on them, and verify with fixture tests in `gander-core`.
- [x] 4.2 Parallelize independent per-process `smaps_rollup` / `fdinfo` reads using `rayon` when a full-table scan is required, and verify `cargo test -p gander-core` passes.
