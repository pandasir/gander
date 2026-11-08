## Context

See the proposal for motivation. The Linux sampler replaces the process history map before reading threads; thread identity lookup uses the thread start time with the leader PID. `Stable` contains mutable fields and is cloned on hits. The TUI polls every 33 ms and draws on the same cadence; tree prefixes and table-wide maxima are recomputed in drawing. Terminal setup is fallible after raw mode is enabled. Existing `linux-cpu-percent` specifies the conversion but intentionally left thread history out of scope.

## Goals / Non-Goals

**Goals:** Preserve interval and process identity, bound metadata staleness, remove measured idle work, and make ordinary error cleanup reliable while retaining current public behavior and output formats.

**Non-Goals:** Change CPU normalization, introduce a daemon or platform-specific notifications, redesign the UI, guarantee terminal restoration after SIGKILL or `panic = abort`, or promise an unmeasured performance percentage.

## Decisions

1. **Keep a dedicated Linux thread history.** Key it by thread ID plus its start time, use the preceding sampled interval only, clear it when thread sampling is disabled, and replace it after the thread pass. Missing, reused, or decreasing counters establish a zero baseline. This mirrors other backends' separate histories and avoids the ordering hazards of a shared map. Preserving stale histories across hidden intervals was rejected because the host denominator covers only the latest interval.

2. **Refresh process metadata on a bounded schedule.** Keep `(pid, process starttime)` as the cache key and refresh mutable fields at most 30 seconds after their last attempted refresh, on the next sample; retain permission-aware `Option` results and retry failures. Use the currently sampled leader row for Linux thread inheritance, and evict against live process identities rather than row counts. Avoid synchronized refresh spikes by staggering deadlines or spreading due work without missing the specified deadline. Refresh all relevant platforms where the fields exist. An infinite cache is incorrect; reading all expensive metadata on every sample would discard the intended syscall savings.

3. **Preserve the public metadata field types.** A clone benchmark confirms that shared metadata would reduce allocations, but the user chose to retain the existing public `Box<str>` fields. Retain the owned representation for this change and document the measured trade-off; changing these fields to `Arc<str>` would break callers that construct or replace them. A future compatible representation can be considered separately.

4. **Drive painting from dirty state and deadlines.** Continue bounded event polling or use a wakeup mechanism so a new sampler result is noticed without user input. Mark dirty for samples, input that changes visible state, and resize; schedule only visible time-sensitive meters at their required cadence. Cache bar maxima and tree decorations by sample/view generation, invalidating on row, filtering, tree, and ordering changes. A fixed 30 Hz repaint is simpler but repeats whole-table work while idle. Compare timings and idle CPU before and after.

5. **Own terminal and worker lifetime explicitly.** Track successful terminal setup steps and use a guard or equivalent rollback on all ordinary `Result` paths, attempting every cleanup step even after one fails. A worker guard signals stop and joins on early return. Test error injection through a small terminal operations boundary; cleanup must not mask the original operational error. Panic-abort and uncatchable termination are outside the guarantee.

6. **Split the TUI in behavior-preserving steps.** Extract input handling, rendering and platform information queries into focused modules, retaining state ownership and public interfaces. Keep refactoring separate from the semantic changes where possible and retain existing rendering and key tests. A wholesale architectural rewrite adds avoidable regression risk.

## Risks / Trade-offs

- [Metadata refresh increases syscalls] → benchmark refresh passes at realistic process counts, stagger work, and retain optional expensive-read gates.
- [Identity can change between reads] → continue checking process incarnation, discard inconsistent refreshes where detectable, and never claim a race-free OS snapshot.
- [Dirty rendering misses updates] → exercise samples without input, clock deadlines, resize, setup and prompt interactions, both layouts and scrolling.
- [Sharing changes Rust-facing types] → assess downstream API impact and use internal sharing or adapters when needed. JSON adds `uid_known` while keeping numeric `uid`; config remains unchanged.
- [Broad refactor complicates attribution] → stage CPU correctness, metadata, rendering, cleanup, and module extraction independently with focused checks and before/after measurements.
- [Platform coverage varies] → run fixture tests everywhere possible and live tests on Linux, macOS, and FreeBSD; record unavailable environments rather than claiming coverage.

## Migration Plan

No config or data migration is required. JSON consumers should consult the added `uid_known` boolean before interpreting `uid`; the existing field stays numeric. Land the phases in priority order with regression tests, record benchmark methodology and results, and roll back an individual phase if it regresses behavior. Refreshed metadata and corrected Linux thread CPU values can differ from previous output by design.
