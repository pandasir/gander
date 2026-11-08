# tui-runtime-efficiency Specification

## Purpose

Keep the terminal interface responsive and restore terminal state while avoiding repeated work when displayed state has not changed.

## Requirements

### Requirement: Interface redraw follows observable changes

The TUI SHALL redraw after new sample data, relevant input, and terminal resize, and SHALL update time-dependent displays at their required cadence. An unchanged interface with no time-dependent display due SHALL NOT be redrawn periodically solely because the input polling interval elapsed. Input responsiveness and existing key behavior SHALL be preserved.

#### Scenario: No visible change is due
- **WHEN** multiple input polls expire without a sample, user input, resize, or time-dependent update
- **THEN** the interface does not redraw for those polls

#### Scenario: Sample arrives while idle
- **WHEN** a new sample arrives while the user is not pressing keys
- **THEN** the interface renders the sample without waiting for further input

#### Scenario: Clock is displayed
- **WHEN** a visible clock's displayed value changes without a new sample or input
- **THEN** the interface redraws to show the updated value

### Requirement: Terminal changes are rolled back on errors

If TUI initialization or its event loop returns an error, the application SHALL attempt to undo each terminal state change that succeeded, including raw mode and the alternate screen, and SHALL stop any sampling worker it started before returning. Failure of one cleanup step SHALL NOT prevent attempts at the remaining cleanup steps.

#### Scenario: Alternate screen initialization fails
- **WHEN** enabling raw mode succeeds and entering the alternate screen fails
- **THEN** raw mode restoration is attempted and any started sampler is stopped before the error is returned

#### Scenario: An event-loop operation fails
- **WHEN** the event loop returns an error after terminal initialization
- **THEN** cleanup attempts to leave the alternate screen, disable raw mode, restore cursor visibility, and stop the sampler
