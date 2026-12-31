//! Check the public paths from outside the modules that define the helpers.

use gander_core::row::DEFAULT_COLUMNS;
use gander_tui::app::render_field;
use gander_tui::meters_impl::{task_summary, task_summary_medium, ThroughputKind};

#[test]
fn display_helpers_are_available_to_downstream_crates() {
    let _ = (
        DEFAULT_COLUMNS,
        render_field,
        task_summary,
        task_summary_medium,
        ThroughputKind::Net,
        ThroughputKind::Disk,
    );
}
