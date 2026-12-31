# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
