# platform-sampling-efficiency Specification

## Purpose

Bound the per-task cost of collecting macOS and Linux process snapshots while preserving readable data, task counts and failure reasons.

## Requirements

### Requirement: Bounded macOS task queries

For each process enumerated in a sample, the macOS sampler SHALL issue one combined BSD and task query. It SHALL use the returned task counters on success and issue exactly one task-only query if the combined read fails or is incomplete. Metadata refresh and thread enumeration SHALL stay within this budget.

#### Scenario: Combined query succeeds
- **WHEN** the combined query returns a complete record for a process with several threads
- **THEN** its memory, CPU counters, priority and thread counts come from that record with zero task-only queries, including when the thread list is empty

#### Scenario: Only the task query succeeds
- **WHEN** the combined query fails or is short and the task-only query succeeds
- **THEN** the process retains its enumerated identity and uses the fallback task counters and native priority

#### Scenario: Both queries fail
- **WHEN** the task-only query also fails
- **THEN** the enumerated PID, owner, name and nice value remain visible and the affected metrics carry the fallback error reason, including `permission_denied` for a denied read

### Requirement: Consistent macOS task counts

The macOS sampler SHALL count each enumerated process once, including PID 0. It SHALL sum thread counts and running thread counts once per readable task, cap the running total at the logical CPU count and report zero separate kernel threads.

#### Scenario: Mixed access and expanded threads
- **WHEN** a four-core host lists an unreadable PID 0, a combined record with six threads and three running, and a fallback record with four threads and two running
- **THEN** the totals are three processes, ten threads, four running and zero kernel threads with thread rows both hidden and shown

### Requirement: Shared macOS identity within a sample

The sampler SHALL resolve a process identity at most once per sample and issue at most one session query per process. Thread rows SHALL inherit the owning process row's identity, session, process group, foreground group, terminal and memory availability from that sample while retaining their own name, CPU counters and native priority when available.

#### Scenario: Metadata is due for refresh
- **WHEN** a process with multiple threads is first seen or its metadata expires
- **THEN** a single refresh supplies command line, executable and working directory to the process and all its threads, including unavailable fields

#### Scenario: Cached identity with a new foreground group
- **WHEN** the current combined record reports a changed foreground group for a process with cached paths
- **THEN** the process and thread rows reflect the new group and reuse the cached paths

### Requirement: Reusable Linux stat input buffers

Linux process and thread sampling SHALL reuse path and input storage independently on each worker. After warm-up, successful reads whose paths and data fit existing capacity SHALL require no new allocation for path construction or input buffers. Every read SHALL parse only the bytes obtained for that task in the current sample.

#### Scenario: Variable-length inputs on the same worker
- **WHEN** a worker reads a long process record followed by a shorter thread record and then receives changed counters on a later pass
- **THEN** each result matches the current file contents and the shorter and repeated in-capacity reads reuse the existing storage

#### Scenario: Independent workers
- **WHEN** concurrent workers process distinct process and thread records from a fixed snapshot
- **THEN** the names, counters and identities match sequential sampling for each PID and TID

### Requirement: Linux stat failures remain distinguishable

Linux sampling SHALL distinguish missing process records, denied reads and malformed data. Failed reads SHALL discard any partial or previously buffered data. An unreadable thread record SHALL be skipped without affecting other rows.

#### Scenario: Process disappears
- **WHEN** a process stat file disappears after enumeration
- **THEN** the sampler omits the vanished process

#### Scenario: Process access is denied
- **WHEN** access to a process stat file is denied while the status file is readable
- **THEN** the sampler keeps the PID and available status fields and reports `permission_denied` for affected metrics

#### Scenario: Process data is malformed
- **WHEN** a successful read is followed by an invalid process stat record on the same worker
- **THEN** the affected metrics of the invalid record report `read_error` and contain no measurements from the prior record

#### Scenario: A thread exits during sampling
- **WHEN** one thread record is missing or unreadable and another is readable
- **THEN** the sampler keeps the process and readable thread rows and emits no row for the failed thread
