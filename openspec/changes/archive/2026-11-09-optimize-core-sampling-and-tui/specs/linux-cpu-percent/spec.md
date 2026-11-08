## ADDED Requirements

### Requirement: Linux thread CPU uses matching interval history

Linux thread CPU percentage SHALL use the difference between consecutive observations of the same thread incarnation and the host CPU delta for the same sampling interval, following the existing ordinary CPU percentage convention. A missing previous observation, a changed thread incarnation, or a counter decrease SHALL establish a new baseline and report zero for that interval. Thread history SHALL be discarded when threads are not sampled, so enabling thread display again cannot compare counters across an unobserved interval.

#### Scenario: An idle thread has accumulated CPU time
- **WHEN** the same thread reports 500 CPU ticks in two consecutive samples and host ticks advance
- **THEN** its CPU percentage is zero

#### Scenario: A thread uses one core
- **WHEN** the same thread advances by 100 ticks over a two-core host interval of 200 aggregate ticks
- **THEN** its ordinary CPU percentage is 100 within floating-point tolerance

#### Scenario: A thread appears or its identifier is reused
- **WHEN** a thread has no preceding observation with the same incarnation
- **THEN** its CPU percentage is zero until a subsequent valid observation

#### Scenario: Thread display is re-enabled
- **WHEN** thread sampling is disabled and later enabled
- **THEN** the first newly observed thread sample reports zero CPU percentage and subsequent samples use consecutive counters

## MODIFIED Requirements

### Requirement: Output surfaces preserve the ordinary percentage convention

For the same sampled process, TUI ordinary CPU%, batch text CPU%, and JSON `cpu_percent` SHALL expose the same ordinary percentage convention, allowing their existing rounding differences. The fix MUST NOT rename configuration fields or existing JSON keys or add required configuration. JSON SHALL retain the numeric `uid` field and add `uid_known` to distinguish an unknown owner.

#### Scenario: Single-core load exported as JSON
- **WHEN** a Linux process occupies one core on a two-core host over a valid sampling interval
- **THEN** its JSON `cpu_percent` is approximately 100, consistent with ordinary TUI and text CPU% rather than approximately 50

#### Scenario: Existing configuration remains valid
- **WHEN** a user starts gander with an existing configuration containing `PERCENT_CPU` and `PERCENT_NORM_CPU`
- **THEN** both fields remain available without a configuration migration
