# Spec Delta

## MODIFIED Requirements

### Requirement: Reusable row buffer across sampling ticks

On Linux, macOS and FreeBSD, sampling into caller-provided storage SHALL populate process and thread rows directly. Once capacity covers the current rows, assembling a sample SHALL require no new allocation for row storage, including temporary process or thread row collections. Results SHALL match an ordinary sample taken from the same input and history.

#### Scenario: Subsequent tick reuses capacity
- **WHEN** the front end supplies a buffer from a previous tick with capacity for all current process and thread rows
- **THEN** the sampler clears prior entries and fills that buffer without allocating another row collection
- **AND** every row belongs to the current sample

#### Scenario: Thread count grows and then falls
- **WHEN** enabling thread sampling exceeds the supplied capacity and a later tick returns to a smaller process-only view
- **THEN** storage may grow to accommodate the larger tick and the smaller tick reuses it with no leftover thread rows

### Requirement: Unified cross-platform cache lifecycle and metric derivation

All platform backends SHALL share the rules for cache eviction, consecutive identity matching and CPU and memory validity. Process liveness SHALL be determined from the full process scan independently of threads and the displayed viewport. Each backend SHALL retain its native counter units, interval denominator and error reasons.

#### Scenario: Process exits between ticks
- **WHEN** a previously cached `(pid, starttime)` is absent from the current platform scan
- **THEN** the shared pipeline evicts its stale cache entry regardless of platform backend

#### Scenario: A process leaves the viewport and its PID is later reused
- **WHEN** a live process moves off screen, then a later tick observes its PID with a different start time
- **THEN** scrolling alone preserves the live process's history and metadata refresh schedule
- **AND** the replacement receives its own metadata and establishes a fresh CPU baseline

#### Scenario: Different platforms report the same load
- **WHEN** one task uses 100 of 200 aggregate ticks on two Linux CPUs, or one CPU-second in one elapsed second on macOS or FreeBSD
- **THEN** its ordinary CPU usage is approximately 100 percent in each case
- **AND** an unavailable memory denominator affects memory percentage independently of measured RSS and CPU

## ADDED Requirements

### Requirement: Interactive sampling preserves one continuous history with bounded storage

The interactive session SHALL carry the initial sample's history into its scheduled sampling loop. It SHALL keep the displayed snapshot stable, coalesce pending updates to the newest complete snapshot and recycle released row storage. For a fixed workload, the number of live row buffers SHALL be bounded independently of the number of samples or input events.

#### Scenario: First scheduled refresh
- **WHEN** the initial snapshot contains a readable task that remains measurable through the first scheduled interval
- **THEN** the first scheduled sample reports its valid CPU interval using the initial baseline and startup performs only one initial scan

#### Scenario: The renderer falls behind
- **WHEN** several samples arrive while the UI still displays an earlier snapshot
- **THEN** the displayed rows remain intact, the next adoption takes the latest completed snapshot with its matching host data, and superseded buffers become reusable
- **AND** input and shutdown can proceed without waiting for a free buffer to be returned
