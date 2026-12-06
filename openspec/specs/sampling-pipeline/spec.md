# Spec Delta

## Purpose

Defines the cross-platform process sampling pipeline, buffer-reusing row assembly, and shared process identity caching behavior across Linux, macOS, and FreeBSD backends.

## ADDED Requirements

### Requirement: Reusable row buffer across sampling ticks
The sampler SHALL populate a caller-provided row buffer rather than allocating a new collection on every tick.

#### Scenario: Subsequent tick reuses capacity
- **WHEN** the front end invokes sampling with an existing row buffer from a previous tick
- **THEN** the sampler clears prior entries and reuses the underlying buffer capacity without reallocating unless process count exceeds capacity

### Requirement: Shared immutable process identity strings
Cached immutable process identity fields (`cmdline`, `exe`, `cwd`, `cgroup`) SHALL be shared across rows and ticks without deep string cloning.

#### Scenario: Process with multiple threads shares identity metadata
- **WHEN** thread enumeration is enabled and a process has multiple threads
- **THEN** all thread rows and the process row reference the same cached identity string allocation

### Requirement: Unified cross-platform cache lifecycle and metric derivation
All platform backends SHALL use a shared cache eviction and CPU/memory percentage derivation pipeline.

#### Scenario: Process exits between ticks
- **WHEN** a previously cached `(pid, starttime)` is absent from the current platform scan
- **THEN** the shared pipeline evicts its stale cache entry regardless of platform backend
