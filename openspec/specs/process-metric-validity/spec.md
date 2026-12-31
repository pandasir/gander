# process-metric-validity Specification

## Purpose

Make process resource measurements trustworthy by distinguishing real zero values from unavailable data across platforms, presentation surfaces, and sort orders.

## Requirements

### Requirement: Resource availability is explicit per field

Process and thread CPU percentage, memory percentage, RSS, virtual size, CPU time, priority, and thread count SHALL distinguish a measured value from unavailable data. Reasons SHALL distinguish `warming_up`, `permission_denied`, `unsupported`, and `read_error`. A failed read SHALL NOT invalidate independently readable identity or metrics, or produce a fabricated zero measurement.

#### Scenario: A process cannot be inspected
- **WHEN** a process is enumerated but the operating system denies its task-information read
- **THEN** its identity remains visible and affected metrics are marked `permission_denied`, rather than zero

#### Scenario: A measured idle process
- **WHEN** a readable process consumes no CPU over a valid interval
- **THEN** CPU is available and its measured value is numeric zero

#### Scenario: Partial information is available
- **WHEN** resource counters fail but UID, PID, command name, and nice are readable
- **THEN** readable facts remain available and only affected resource measurements are unavailable

#### Scenario: Counters reset
- **WHEN** counters regress, a task identity changes, or a baseline is reset
- **THEN** the affected interval measurement is unavailable until a new valid interval exists

### Requirement: Output surfaces preserve missing-value semantics

TUI and batch text SHALL display unavailable metrics as `-` and SHALL NOT draw value bars for them. JSON SHALL use `null` for unavailable existing numeric fields and add an `availability` object keyed by the corresponding exported metric names. Available entries SHALL have status `available`; unavailable entries SHALL identify their reason. Known zero SHALL remain numeric zero.

#### Scenario: Unreadable memory exported
- **WHEN** RSS and memory percentage cannot be read due to permissions
- **THEN** JSON has `rss: null` and `mem_percent: null`, with both entries marked `permission_denied` in `availability`

#### Scenario: CPU baseline is missing
- **WHEN** a readable row has no valid CPU interval because it has not yet established a sampling baseline
- **THEN** TUI ordinary and normalized CPU show `-` and JSON has `cpu_percent: null` with availability `warming_up`

#### Scenario: Genuine zero exported
- **WHEN** a metric was measured as zero
- **THEN** its JSON value is zero and its availability is `available`

### Requirement: Unknown measurements do not rank as measured values

Sorting on a resource metric SHALL place unavailable values after every measured value, including zero, in both directions. This SHALL include Linux processor and scheduling fields, PSS, EPSS, private memory, swap, GPU percentage and time, and CPU, I/O and swap-in delay percentages. Equal available values and unavailable groups SHALL have deterministic identity ordering. Memory and CPU value-bar scaling SHALL exclude unavailable values.

#### Scenario: Ascending RSS with unreadable processes
- **WHEN** rows contain measured RSS values zero and 100 MiB plus an unreadable RSS
- **THEN** ascending order is measured zero, measured 100 MiB, then unreadable

#### Scenario: Descending CPU with a new process
- **WHEN** rows contain available CPU 90 and 0 plus a warming-up process
- **THEN** descending order is 90, 0, then warming-up

#### Scenario: Missing values have smaller PIDs than measured zeros

- **WHEN** a Linux optional metric is unavailable for PID 1, measured as zero for PID 2 and positive for PID 3
- **THEN** the ascending PID sequence is `2, 3, 1` and the descending sequence is `3, 2, 1` in both the flat TUI and batch sorting before limits

#### Scenario: Multiple equal or missing measurements

- **WHEN** multiple rows share an observed value and several other rows lack the selected value
- **THEN** each group follows ascending PID, task identity and start time in either sort direction, with the unavailable group last

### Requirement: macOS priority is independent of nice

On macOS, an available process scheduling priority SHALL reflect native task priority, not a copy of its nice adjustment. Thread rows SHALL use their native thread priority when readable. Nice SHALL retain its existing adjustment semantics. Unavailable priority SHALL follow the same missing-value contract as other metrics.

#### Scenario: Native priority differs from nice
- **WHEN** the system reports task priority 31 and nice zero
- **THEN** gander reports priority 31 and nice zero in the relevant columns and JSON fields

#### Scenario: Process priority is unavailable
- **WHEN** task information is denied but nice is independently readable
- **THEN** priority is unavailable without replacing it with nice, while nice remains available

### Requirement: Linux reports each task's observed processor and scheduling policy

Linux process and thread rows SHALL report the last processor and scheduling policy of the corresponding task from fields 39 and 41 of its stat record. An absent or invalid field SHALL display as `-` and leave all independently readable fields available. Processor zero and normal scheduling policy zero SHALL be treated as observed values.

#### Scenario: A worker has a different policy from its process

- **WHEN** a process reports processor 0 and policy 0 and its worker reports processor 7 and policy 2
- **THEN** the process shows `0` and `other` while the worker shows `7` and `rr`
- **AND** sorting by `PROCESSOR` or `SCHED_POLICY` compares the observed field of each row

#### Scenario: A stat record has only the original required fields

- **WHEN** a stat record ends after field 24 and its command contains spaces and closing parentheses
- **THEN** the row retains its readable identity, CPU counters and RSS, while `PROCESSOR` and `SCHED_POLICY` both show `-`

#### Scenario: Only one trailing field is readable

- **WHEN** the processor field contains 3 and the policy field is missing or malformed
- **THEN** the row shows processor 3 and an unavailable policy

### Requirement: Thread CPU intervals restart after interrupted observation

On macOS and FreeBSD, resuming thread sampling SHALL establish a fresh CPU baseline for each thread. A thread SHALL only report CPU over a positive interval between consecutive readings with matching owner incarnation, matching thread identity and nondecreasing counters. Interrupting thread sampling SHALL preserve valid process CPU history.

#### Scenario: Thread display resumes after hidden work

- **WHEN** a readable thread accumulates CPU during two process-only samples and is observed again
- **THEN** its first new CPU result is `warming_up`, displays as `-` and exports as `null` if emitted
- **AND** the continuously measured owner has an available process CPU percentage

#### Scenario: Two consecutive readings follow the restart

- **WHEN** an observed thread accumulates 0.25 CPU-seconds over the next one-second interval and remains idle over a further valid interval
- **THEN** it reports 25 percent and then an available zero

#### Scenario: An owner is replaced or a counter regresses

- **WHEN** a thread identifier recurs with a different owner start time or a lower accumulated CPU counter
- **THEN** the current observation establishes a new baseline with CPU marked `warming_up`
