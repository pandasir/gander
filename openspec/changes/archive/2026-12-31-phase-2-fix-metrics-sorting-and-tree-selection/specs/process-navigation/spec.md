# Spec Delta

## ADDED Requirements

### Requirement: State ordering compares task state characters

Flat process lists and batch output SHALL order `STATE` by the displayed state character's byte value. Reversing the direction SHALL reverse only the primary comparison. Equal states SHALL retain ascending PID, task identity and start time as tie-breakers.

#### Scenario: State and PID orders disagree

- **WHEN** PID 1 has state `S` and PIDs 2 and 3 have state `R`
- **THEN** ascending `STATE` order is `2, 3, 1` and descending order is `1, 2, 3`
- **AND** batch `--sort STATE --limit 1` selects PID 2 from this sample

### Requirement: Hidden sort keys request complete observations

On Linux, selecting a PSS, GPU or delay-accounting sort key SHALL request its measurements for every candidate process, including off-screen processes, even if that column is hidden. The first completed sample using the new settings SHALL rank the full candidate set by that metric in flat view. The active tab's columns and committed sort key SHALL determine which metric families are requested.

#### Scenario: F6 selects a hidden PSS column

- **WHEN** a user confirms `M_PSS` with F6 while only PID and command columns are visible and an off-screen process has the largest measured PSS
- **THEN** the next full sample with that key puts the process first in descending order and preserves the selected live row and column layout

#### Scenario: A saved or switched tab sorts by GPU or delay

- **WHEN** the active tab restores a hidden `GPU_TIME` or `IOD%` sort key
- **THEN** the corresponding measurements cover all candidate processes and unreadable values sort last
- **AND** a metric needed only by an inactive tab incurs no reads

#### Scenario: Cancel or replace an expensive sort key

- **WHEN** the user cancels a pending change from hidden PSS sorting to GPU sorting
- **THEN** the active sort and collection needs remain those of the original tab
- **WHEN** the user then selects CPU sorting by clicking its header and no current column needs PSS
- **THEN** the next sample using those settings stops requesting PSS

### Requirement: Subtree tagging follows process relationships

Pressing `c` on a process SHALL add the selected process and all sampled descendant processes exactly once per PID and start time, including descendants hidden by a fold. On macOS and FreeBSD a selected thread sharing its process PID SHALL use the owning process as the subtree root. Thread rows SHALL NOT introduce process parent edges. Existing valid tags SHALL be retained.

#### Scenario: Same-PID threads follow real children in the sample

- **WHEN** process 10 has children 11 and 12, process 11 has a folded child 13, and several macOS thread rows with PID and parent PID 10 follow the process rows
- **THEN** pressing `c` on process 10 or one of its threads adds exactly the process instances 10, 11, 12 and 13, independent of sample order

#### Scenario: A parent cycle has another reachable branch

- **WHEN** a selected process has a self-parent edge or participates in a parent cycle and has another reachable child
- **THEN** tagging terminates, includes the reachable child and visits each reachable process once

#### Scenario: A tagged PID is reused while the signal picker is open

- **WHEN** a tagged descendant exits and another process reuses the PID with a different start time
- **THEN** the new process inherits no tag and confirmation still checks the original frozen targets, rejecting the replaced instance

### Requirement: Selection distinguishes threads sharing a process PID

A visible selected thread SHALL retain selection by task identity and start time across samples, sorting, filtering and tab changes even when siblings share its PID. Folding that hides the thread SHALL select its nearest visible process ancestor. Tagging the subtree SHALL preserve the selected row while using process identities for shared-PID action targets.

#### Scenario: Siblings change position

- **WHEN** two threads of PID 10 share a start time, the second is selected, and a new sample reverses their CPU ranking
- **THEN** the same thread remains selected after reordering and after pressing `c`
- **AND** the tagged owner appears once in the action target set

#### Scenario: Folding hides a selected thread

- **WHEN** the selected thread becomes hidden by folding and the owning process stays visible
- **THEN** selection moves to the owning process row
