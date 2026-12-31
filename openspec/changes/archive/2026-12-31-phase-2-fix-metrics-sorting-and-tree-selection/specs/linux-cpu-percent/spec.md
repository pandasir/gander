# Spec Delta

## ADDED Requirements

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

## MODIFIED Requirements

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
