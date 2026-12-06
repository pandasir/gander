# Design

## Context

See `proposal.md` for motivation. Currently `PlatformSampler::sample(&mut self) -> (SystemSnapshot, Vec<Row>)` allocates a fresh `Vec<Row>` per tick and clones `Option<Box<str>>` fields from `table::Cache` (`Stable`). Meanwhile, `crates/tui/src/app.rs` (6,539 lines), `meters_impl.rs` (2,464 lines), and `crates/core/src/row.rs` (1,173 lines) have grown into monolithic files, and `linux/scan.rs`, `darwin/scan.rs`, and `freebsd/scan.rs` duplicate cache lifecycle and derived metric logic.

## Goals / Non-Goals

**Goals:**
- Eliminate per-tick `Vec<Row>` reallocations and per-row `Box<str>` string clones on the hot sampling path.
- Split oversized files into cohesive submodules without changing public CLI/TUI behavior.
- Extract a shared sampling/cache/derivation skeleton across Linux, macOS, and FreeBSD backends.
- Reduce syscall cost for `smaps`, `gpu`, and `delayacct` when enabled.

**Non-Goals:**
- Changing `htoprc` import compatibility or user-facing keybindings/layouts.
- Introducing runtime `dyn` dispatch for `Field` rendering or `PlatformSampler`.

## Decisions

### 1. `sample_into` + `Arc<str>` for `Row` / `Stable`
- **Choice**: Add `sample_into(&mut self, out: &mut Vec<Row>) -> SystemSnapshot` (keeping `sample()` as a convenience wrapper if needed for tests) and switch `cmdline`, `exe`, `cwd`, `cgroup`, `container` from `Option<Box<str>>` to `Option<Arc<str>>`.
- **Rationale**: `Arc<str>` makes cloning across ticks and thread rows an atomic refcount bump instead of a heap allocation, while keeping `Row` self-contained and `'static` (no lifetime viral propagation into `Table` or `TUI`).
- **Alternative considered**: Storing a `Cache` index in `Row` and resolving at render time. Rejected because it couples `Row` formatting/sorting/filtering to `&Cache` everywhere.

### 2. Modularizing `app.rs`, `meters_impl.rs`, and `row.rs`
- **Choice**:
  - `crates/tui/src/app/` (`mod.rs`, `events.rs`, `panels.rs`, `state.rs`)
  - `crates/tui/src/meters_impl/` (`mod.rs`, `cpu.rs`, `memory.rs`, `io_gpu.rs`)
  - `crates/core/src/row/` (`mod.rs`, `field.rs`, `render.rs`)
- **Rationale**: Pure file-level module split preserves all existing types and tests while cutting incremental compile times.

### 3. Shared Sampling Pipeline in `crates/core/src/table.rs` (or `pipeline.rs`)
- **Choice**: Platform backends produce raw per-process/thread records; a shared helper handles `Cache` lookup/eviction, `prev_ticks` matching, and `percent_cpu` / `percent_mem` derivation.
- **Rationale**: Prevents subtle cross-platform drift in CPU% or stale-PID eviction.

### 4. Viewport-Scoped / Parallel Expensive Metrics
- **Choice**: Pass an optional visible-PID slice (or predicate) in `ScanOptions` when sorting does not depend on the expensive metric; use `rayon` for independent `smaps_rollup` / `fdinfo` reads when full-table scan is required (e.g., sorting by `Pss` or `GpuPercent`).
- **Rationale**: `rayon` is already in `Cargo.toml`; combining viewport scoping with parallel full-scans covers both sorted and unsorted cases.

## Risks / Trade-offs

- **Risk**: `Arc<str>` atomic refcount contention if many threads clone/drop concurrently. → **Mitigation**: `Row` assembly is single-threaded or per-chunk, and `Arc<str>` is only cloned once per live process/thread per tick (far fewer ops than heap `malloc`/`free`).
- **Risk**: Viewport-scoped `smaps` leaves off-screen rows with `-` until scrolled into view. → **Mitigation**: Only enable viewport scoping when the active sort key does not depend on that metric, and trigger an immediate refresh on scroll if needed.
