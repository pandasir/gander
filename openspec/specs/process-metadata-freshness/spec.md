# process-metadata-freshness Specification

## Purpose

Keep displayed and exported process metadata representative of the current process incarnation while respecting unavailable information and platform permissions.

## Requirements

### Requirement: Mutable process metadata is refreshed

For an observable live process, the sampler SHALL refresh cached mutable command line, executable path and deletion status where available, working directory, owner, and Linux cgroup/container information at least once every 30 seconds of elapsed sampling time. A change SHALL be reflected no later than the first completed sampling pass after that refresh becomes due, provided the corresponding read succeeds. An unavailable field SHALL remain unavailable rather than being represented as a fabricated value, and failed reads SHALL be retried by a later refresh.

#### Scenario: Working directory changes
- **WHEN** a live process changes its working directory and a refresh after the 30-second deadline succeeds
- **THEN** the current directory is shown on the resulting sample

#### Scenario: Executable is deleted after initial sampling
- **WHEN** the platform exposes executable deletion and a later refresh observes the executable has been deleted
- **THEN** the resulting sample marks it as deleted

#### Scenario: A previously inaccessible field becomes readable
- **WHEN** a metadata read fails and a subsequent refresh succeeds
- **THEN** the resulting sample exposes the newly read value

#### Scenario: The process owner cannot be read
- **WHEN** the owner cannot be observed
- **THEN** the TUI shows an unknown owner and excludes the row from owner-specific filters, while JSON keeps numeric `uid` and includes `uid_known: false`

### Requirement: Process incarnation and thread metadata remain coherent

Cached process metadata SHALL be associated with a process incarnation, so a reused PID cannot inherit its predecessor's metadata. Linux thread rows SHALL use the metadata of their currently sampled owning process. Cache eviction SHALL remove entries for process incarnations no longer present, irrespective of the number of thread rows.

#### Scenario: A process ID is reused
- **WHEN** the same PID is observed with a different process start time
- **THEN** the new process does not inherit the old process's cached metadata

#### Scenario: A thread starts after its leader
- **WHEN** a thread and its owning process are present in the same Linux sample
- **THEN** the thread's inherited owner, command and container metadata match the owning process

#### Scenario: Thread count masks exited processes
- **WHEN** cached processes exit while many thread rows remain visible
- **THEN** cache entries for the exited process incarnations are removed
