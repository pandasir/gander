# linux-cpu-percent Specification

## Purpose

Define Linux task CPU percentages so users can compare gander with htop and interpret ordinary and machine-normalized values consistently across the terminal interface and batch exports.

## Requirements

### Requirement: Ordinary CPU percentage uses one core as 100 percent

Given a valid task CPU tick delta, an aggregate CPU tick delta over the same interval, and N sampled logical CPUs, Linux task CPU percentage SHALL equal `100 * N * task_delta / aggregate_delta`. N SHALL be the number of logical CPUs represented in the host CPU sample, not a task's affinity mask or container CPU quota. The same conversion convention SHALL apply to process rows and thread rows supplied with valid deltas. Ordinary process CPU percentage MUST support values above 100 when a process uses multiple cores.

#### Scenario: One occupied core on a two-core host
- **WHEN** a process advances by 100 CPU ticks while a two-core host advances by 200 aggregate CPU ticks
- **THEN** its ordinary CPU percentage is 100, within floating-point rounding tolerance

#### Scenario: Two occupied cores in one process
- **WHEN** a process advances by 200 CPU ticks while a two-core host advances by 200 aggregate CPU ticks
- **THEN** its ordinary CPU percentage is 200 rather than being capped at 100

#### Scenario: CPU count does not reduce the meaning of one core
- **WHEN** a process advances by 100 CPU ticks while an eight-core host advances by 800 aggregate CPU ticks
- **THEN** its ordinary CPU percentage is 100

#### Scenario: Thread conversion uses the same scale
- **WHEN** a thread has a valid 50-tick interval delta while a two-core host advances by 200 aggregate ticks
- **THEN** the conversion yields an ordinary CPU percentage of 50

### Requirement: Normalized CPU percentage divides by CPU count exactly once

The TUI `PERCENT_NORM_CPU` field SHALL display the ordinary task CPU percentage divided by the sampled logical CPU count exactly once. The ordinary `PERCENT_CPU` field SHALL display the task value without machine normalization.

#### Scenario: Single-core load displayed in both columns
- **WHEN** a process has an ordinary CPU percentage of 100 on a two-core host
- **THEN** `PERCENT_CPU` displays 100 percent and `PERCENT_NORM_CPU` displays 50 percent, subject to existing display precision

#### Scenario: Whole-machine load displayed in both columns
- **WHEN** a process has an ordinary CPU percentage of 200 on a two-core host
- **THEN** `PERCENT_CPU` displays 200 percent and `PERCENT_NORM_CPU` displays 100 percent

### Requirement: Missing or zero sampling intervals are safe

Without an aggregate CPU tick delta, or when that delta is zero, CPU percentage conversion SHALL produce a safe internal numeric zero rather than NaN, infinity, or a division error, but the interval SHALL be marked unavailable and SHALL NOT be presented as measured zero. If an aggregate delta exists without per-core entries, conversion and normalization SHALL use a one-core fallback. Initial and CPU-topology-reset samples SHALL remain unavailable until a valid interval exists.

#### Scenario: First host sample
- **WHEN** the sampler has no previous host counters
- **THEN** process CPU percentages retain safe internal zero values with unavailable interval status, render as `-`, and export as JSON null if emitted

#### Scenario: No aggregate progress
- **WHEN** the aggregate CPU tick delta is zero
- **THEN** the calculated internal CPU percentage is zero even if a task counter has advanced, and the interval is unavailable rather than a measured zero

#### Scenario: Aggregate-only CPU sample
- **WHEN** an aggregate-only sample advances by 100 ticks and a task advances by 50 ticks
- **THEN** its ordinary CPU percentage is an available 50 using the one-core fallback

#### Scenario: CPU topology changes
- **WHEN** a change in the sampled CPU topology causes the existing host interval to be reset
- **THEN** task CPU percentages are unavailable for that reset sample and resume the corrected convention once a valid interval is available

### Requirement: Output surfaces preserve the ordinary percentage convention

For the same valid sampled process, TUI ordinary CPU%, batch text CPU%, and JSON `cpu_percent` SHALL expose the same ordinary percentage convention, allowing existing rounding differences. Invalid intervals SHALL render as `-` and export as null with additive availability metadata. Configuration field names, JSON metric names, and top-level array framing SHALL remain unchanged; consumers MUST support nullable metrics. JSON SHALL retain the numeric `uid` field and add `uid_known` to distinguish an unknown owner.

#### Scenario: Single-core load exported as JSON
- **WHEN** a Linux process occupies one core on a two-core host over a valid sampling interval
- **THEN** its JSON `cpu_percent` is approximately 100, consistent with ordinary TUI and text CPU% rather than approximately 50

#### Scenario: Existing configuration remains valid
- **WHEN** a user starts gander with an existing configuration containing `PERCENT_CPU` and `PERCENT_NORM_CPU`
- **THEN** both fields remain available without a configuration migration

#### Scenario: An unmeasured row is exported
- **WHEN** a process lacks a valid interval in an emitted snapshot
- **THEN** `cpu_percent` is null and its availability reason is present without renaming the field or changing the snapshot array framing

### Requirement: Other platform sampling and host CPU meters retain their conventions

The correction SHALL preserve macOS and FreeBSD sampler CPU percentage conventions and SHALL NOT rescale host-wide CPU usage meters using the process percentage correction.

#### Scenario: macOS wall-clock calculation
- **WHEN** a macOS process consumes one CPU-second over a one-second interval
- **THEN** its ordinary CPU percentage remains approximately 100

#### Scenario: Linux host meter on a half-busy machine
- **WHEN** one core is busy and one is idle over a two-core host interval
- **THEN** the aggregate host CPU usage remains approximately 50 percent while the busy process has approximately 100 ordinary CPU percent

### Requirement: Linux thread CPU uses matching interval history

Linux thread CPU percentage SHALL use consecutive observations of the same thread and the matching host interval, with one core equal to 100 percent. A missing baseline, new incarnation or counter decrease SHALL establish a new baseline with an internal zero and unavailable CPU marked `warming_up`. Thread history SHALL be discarded when thread sampling stops.

#### Scenario: An idle thread has accumulated CPU time
- **WHEN** the same thread reports 500 CPU ticks in two consecutive samples and host ticks advance
- **THEN** its CPU percentage is an available numeric zero

#### Scenario: A thread uses one core
- **WHEN** the same thread advances by 100 ticks over a two-core host interval of 200 aggregate ticks
- **THEN** its ordinary CPU percentage is 100 within floating-point tolerance

#### Scenario: A thread appears or its identifier is reused
- **WHEN** a thread has no preceding observation with the same incarnation
- **THEN** CPU remains unavailable until a subsequent valid interval, with `-` in the TUI and `null` plus `warming_up` in JSON

#### Scenario: Thread display is re-enabled
- **WHEN** thread sampling is disabled and later enabled
- **THEN** the first new observation has unavailable CPU marked `warming_up` and subsequent samples use consecutive counters

### Requirement: Linux guest time contributes once to CPU totals

Linux aggregate and per-core CPU accounting SHALL count guest time exactly once. The guest and guest-nice contributions included in user and nice time SHALL remain identifiable as guest work in the meters. Task CPU percentages SHALL use the resulting aggregate interval for both processes and threads.

#### Scenario: One guest occupies one core on a two-core host

- **WHEN** aggregate user, guest and idle counters each advance by 100 ticks, all other counters stay fixed and a task advances by 100 ticks
- **THEN** the aggregate interval is 200 ticks, host usage is 50 percent, the task reports 100 percent ordinary CPU and 50 percent normalized CPU
- **AND** ordinary CPU in batch text and JSON agrees with the TUI within display precision

#### Scenario: Nice guest work shares a core with native work

- **WHEN** one core advances by 60 nice ticks including 40 guest-nice ticks and by 40 idle ticks with all other counters fixed
- **THEN** the core meter reports 60 percent busy with 20 percent native nice work and 40 percent guest work

#### Scenario: Host omits guest counters

- **WHEN** Linux supplies user, nice and other host counters without guest fields
- **THEN** the full user and nice counters contribute to the total and the guest contribution is zero
