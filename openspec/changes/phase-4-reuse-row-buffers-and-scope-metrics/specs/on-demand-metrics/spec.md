# Spec Delta

## MODIFIED Requirements

### Requirement: Expensive metrics are skipped when not needed

Linux sampling SHALL determine demand independently for the `smaps_rollup`, GPU `fdinfo` and `TASKSTATS` metric families from the active columns and sort key. A family in use only on an inactive tab SHALL incur zero per-process reads. Sorting by any member SHALL include all eligible process candidates, even when the column is hidden or the requested output is limited.

#### Scenario: Default column layout active
- **WHEN** the active UI layout displays only default columns and does not sort by an expensive metric
- **THEN** the sampler skips `smaps_rollup`, `fdinfo` and delay accounting queries for all processes

#### Scenario: Batch output requests a limited ranking
- **WHEN** batch output sorts by PSS with a limit of one and the highest PSS belongs to the last candidate
- **THEN** the measured ranking includes that candidate and returns it first without requesting GPU or delay data

### Requirement: Parallel or viewport-scoped collection for enabled expensive metrics

For each family used only by a displayed column, the TUI SHALL request data solely for distinct owning processes in the latest published viewport. A pending or empty viewport SHALL trigger zero display-only reads. Full-scope memory and GPU reads SHALL support bounded concurrency with equivalent sequential results. A failed or skipped read SHALL leave the affected fields unavailable for the current sample.

#### Scenario: Visible-only smaps collection when unsorted by smaps
- **WHEN** a `smaps`-derived column is visible, sorting is by CPU%, and only a subset of rows is in the viewport
- **THEN** the sampler avoids scanning `smaps_rollup` for off-screen processes

#### Scenario: Several families have different scopes
- **WHEN** PSS orders the table and only GPU and delay columns require additional data for the current viewport
- **THEN** PSS covers all candidate processes while GPU and delay reads are restricted to distinct visible owners
- **AND** multiple columns or threads of one process cause at most one collection per family for that process in the sample

#### Scenario: No rows are visible
- **WHEN** the first layout is pending or a filter produces an empty viewport
- **THEN** display-only metrics cause zero reads and any sort family still covers its candidate set

#### Scenario: Parallel results arrive out of order
- **WHEN** a full-scope scan completes reads in a different order and one process denies access
- **THEN** the values, missing fields and ranked order for the same input match sequential collection
- **AND** the denied read affects only that process and family

## ADDED Requirements

### Requirement: A sample uses one coherent view request

Sampling SHALL honor one consistent set of active columns, sort key, thread visibility and viewport identities per pass. Changes to these inputs SHALL take effect by the next pass started after publication. Data from an earlier request or process incarnation SHALL NOT supply a missing metric or rank an incompletely sampled view as a full result.

#### Scenario: The user scrolls or resizes
- **WHEN** a new viewport exposes a previously off-screen process while collection is in flight
- **THEN** newly requested values can show the unavailable placeholder until the next matching sample and that sample attempts reads for the newly visible owners

#### Scenario: A hidden sort key becomes active during a scoped sample
- **WHEN** the user changes sort via keyboard, mouse or a tab switch while an older scoped pass is in flight
- **THEN** the next pass uses the new sort scope and the older partial values cannot be presented as the new complete ranking

#### Scenario: A visible PID is recycled
- **WHEN** the observed start time for a PID differs from the identity in the viewport request
- **THEN** the replacement cannot inherit readings from the former process and a display-only lookup waits for a matching identity
