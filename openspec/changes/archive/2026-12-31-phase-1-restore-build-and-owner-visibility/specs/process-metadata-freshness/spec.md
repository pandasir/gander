# Spec Delta

## ADDED Requirements

### Requirement: Owner availability survives partial reads and presentation

Each retained process row SHALL distinguish an observed UID, including zero, from an unknown owner, independently of resource availability. Linux thread rows SHALL inherit both the UID and its known state from their leader. The table, inspector, owner controls and JSON export SHALL respect that state.

#### Scenario: Unknown owner and root occur in the same snapshot
- **WHEN** a snapshot contains a process with observed UID 0 and a process whose owner could not be read
- **THEN** the USER column shows `-` for the unknown owner and the inspector shows its unknown placeholder
- **AND** only the observed UID 0 row matches the root filter and contributes to its count
- **AND** both rows export numeric `uid` 0 with `uid_known` true for root and false for the unknown owner

#### Scenario: All owners are unknown
- **WHEN** the user opens the owner picker or cycles owner filters with only unknown owners present
- **THEN** the picker offers only All users and cycling selects no specific UID
- **AND** the unfiltered view retains the otherwise eligible rows

#### Scenario: A retained Linux process has unreadable resource counters
- **WHEN** a Linux process row is retained after a failed `stat` read and its `status` supplies a valid UID
- **THEN** the exported UID is marked known and its owner filter matches even though the affected counters are unavailable

#### Scenario: Both the primary read and owner lookup fail
- **WHEN** a retained Linux process has a failed `stat` read and its `status` is missing, unreadable or lacks a valid UID
- **THEN** its owner is unknown in the UI and JSON reports `uid_known` false

#### Scenario: A later refresh discovers the leader's owner
- **WHEN** a successful Linux metadata refresh supplies UID 1000 after the owner was unknown
- **THEN** the process and its sampled threads report known UID 1000 in the same snapshot and match the corresponding owner filter
