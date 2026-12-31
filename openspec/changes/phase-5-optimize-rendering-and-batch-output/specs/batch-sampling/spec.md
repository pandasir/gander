# Spec Delta

## ADDED Requirements

### Requirement: Batch warm-up retains only sampling state

Batch warm-up SHALL establish interval history without filtering, sorting or formatting rows for output. The baseline row contents SHALL be released before the first wait. The sampler MAY retain its history, metadata cache and reusable storage.

#### Scenario: Measured result differs from the baseline
- **WHEN** a filter with a limit matches different processes during warm-up and the first measured snapshot
- **THEN** no baseline output work occurs, and the first output contains only measured matches with CPU validity based on their sampling history

#### Scenario: Repeated snapshots with threads
- **WHEN** two snapshots are requested with thread rows enabled
- **THEN** one unreported baseline and two wait-then-measure cycles produce two outputs, retaining history for continuing threads and reporting newly observed threads as warming up

### Requirement: Limited output avoids ordering discarded rows

For a small positive limit relative to the matched row count, batch output SHALL avoid fully sorting all matches. Text and JSON SHALL return the exact prefix of the complete filtered ordering for the same measured snapshot, including metric validity and deterministic identity tie-breaks.

#### Scenario: Ties near the cutoff
- **WHEN** a filter leaves 10,000 matches and equal measured values, threads sharing a PID or unavailable values straddle the cutoff for `--limit 10`
- **THEN** the ordered identities match the first ten entries from the unrestricted run on those rows without fully ordering the discarded matches

#### Scenario: Empty result
- **WHEN** the limit is zero or no rows match
- **THEN** each requested snapshot yields a text header alone or an empty JSON array

#### Scenario: Unrestricted result
- **WHEN** the limit is omitted or at least the number of matches
- **THEN** each requested snapshot contains every match in the complete sort order

### Requirement: Export streams one measured snapshot at a time

Batch output SHALL emit selected rows from one measured snapshot without retaining another complete copy of its rows. JSON serialization SHALL use bounded auxiliary storage for the fixed metadata of each emitted row. Each snapshot SHALL be flushed before the next wait.

#### Scenario: Large filtered snapshot with repeated output
- **WHEN** the selected rows or their order change between two measured snapshots
- **THEN** each output reflects only its own measured data, with no duplicate full row collection, and the two JSON arrays can be decoded independently in sequence

#### Scenario: Metadata and escaping round trip
- **WHEN** JSON output includes commands with quotes, backslashes or control characters, measured zeroes and unavailable metrics
- **THEN** the parsed command, numeric types, rounding, nulls, identity, `uid_known` and availability reasons match the existing protocol
- **AND** `memory` retains its Linux object with nullable fields on Linux and is null elsewhere

#### Scenario: Output fails before the next snapshot
- **WHEN** a write or flush fails in a multi-snapshot run
- **THEN** sampling stops immediately, a broken pipe exits successfully and another output error reports failure
