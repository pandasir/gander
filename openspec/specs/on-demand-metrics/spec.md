# Spec Delta

## Purpose

Defines on-demand and parallelized collection rules for expensive per-process metrics (`smaps`, `gpu`, `delayacct`) so off-screen or unselected processes do not incur unnecessary kernel overhead.

## ADDED Requirements

### Requirement: Expensive metrics are skipped when not needed
The sampler SHALL NOT perform per-process `smaps_rollup`, `fdinfo` GPU, or `TASKSTATS` delay accounting reads when no active column or sort key requires them.

#### Scenario: Default column layout active
- **WHEN** the active UI layout displays only default columns and does not sort by an expensive metric
- **THEN** the sampler skips `smaps_rollup`, `fdinfo`, and `delayacct` syscalls for all processes

### Requirement: Parallel or viewport-scoped collection for enabled expensive metrics
When an expensive metric is enabled without being the active sort key, the sampler SHALL support scoping collection to visible rows or executing independent per-process reads concurrently.

#### Scenario: Visible-only smaps collection when unsorted by smaps
- **WHEN** a `smaps`-derived column is visible, sorting is by CPU%, and only a subset of rows is in the viewport
- **THEN** the sampler avoids scanning `smaps_rollup` for off-screen processes
