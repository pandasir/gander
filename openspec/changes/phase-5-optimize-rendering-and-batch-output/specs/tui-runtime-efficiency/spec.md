# Spec Delta

## ADDED Requirements

### Requirement: Tree redraw cost is independent of scroll depth

When the sampled rows, tree order, visibility and folds are unchanged, the TUI SHALL limit prefix lookup and display work to the viewport and selected row. The position of the viewport in the list SHALL NOT require traversing earlier rows again.

#### Scenario: Scroll to the bottom of a large tree
- **WHEN** the user scrolls from the first to the last page of a 10,000-row tree and moves the selection before another sample arrives
- **THEN** the displayed branch lines, fold markers and command widths match a fresh rendering without rebuilding off-screen prefixes or scanning earlier rows to find each prefix

#### Scenario: A tree changes between draws
- **WHEN** a fold, filter, search expansion or new sample changes the visible tree
- **THEN** the next draw uses the current ancestry, order and fold markers, including when a PID is reused with a new start time

### Requirement: Value bars share a scale for each sample

The TUI SHALL derive CPU and memory bar maxima at most once per adopted snapshot from all rows with available values for the respective metric. Scrolling, filtering, resizing and moving the selection SHALL reuse the same scales.

#### Scenario: The highest CPU value leaves the viewport
- **WHEN** the row with the highest measured CPU value scrolls out of view or is hidden by a filter
- **THEN** a remaining row retains its relative CPU bar length without another full-table scan for maxima

#### Scenario: Availability changes on the next sample
- **WHEN** the former maximum becomes unavailable and another row has the largest measured value
- **THEN** that measured value sets the new scale and the unavailable row has no bar

### Requirement: Searching and filtering avoid per-row allocation

F3 and F4 SHALL match command text without heap allocations per candidate row. F3 SHALL treat its query as one literal and wrap to the next match. F4 SHALL accept trimmed, nonempty alternatives separated by a vertical bar. Both SHALL ignore ASCII case and preserve other characters literally.

#### Scenario: Literal search wraps
- **WHEN** the selected row follows the only command containing `Go|café` and F3 searches for `go|café`
- **THEN** selection wraps to that command and skips commands containing only one side of the literal vertical bar

#### Scenario: Multi-term filtering
- **WHEN** a user enters ` Go | | café ` in F4
- **THEN** the matching rows include commands containing either nonempty term under the existing ASCII case rules, without allocating a lowercase command for each candidate

### Requirement: Filter counts reflect the current selection criteria

The TUI SHALL reuse eligible and matching counts across repaints of the same filtered snapshot. Counts SHALL reflect thread and container visibility first, then owner and text filters, before tree folding.

#### Scenario: Navigate a filtered tree
- **WHEN** a filter matches three of fifty eligible rows and a tree fold hides two matching descendants
- **THEN** the filter still reports three of fifty, and further cursor movement or resizing does not rescan commands to recompute the counts

#### Scenario: A filter or sample changes
- **WHEN** a visibility setting, owner, text filter or adopted sample changes the matched or eligible set
- **THEN** the next draw shows the updated counts and the existing empty state if no rows match
