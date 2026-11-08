//! Synthetic per-frame table benchmark: cargo bench -p gander-tui --bench render
use std::time::Instant;

use gander_core::{row::Row, system::SystemSnapshot};
use gander_tui::App;
use ratatui::{backend::TestBackend, Terminal};

fn main() {
    let mut app = App::new(gander_config::Config::default());
    let rows: Vec<Row> = (1..=10_000)
        .map(|pid| {
            let mut row = Row::default_for_test(pid);
            row.ppid = if pid == 1 { 0 } else { pid / 2 };
            row.comm.try_push_str("synthetic-process").unwrap();
            row.percent_cpu = (pid % 100) as f32;
            row
        })
        .collect();
    app.apply_sample(SystemSnapshot::default(), rows);
    app.table.tree_mode = true;
    app.reorder();
    let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    let frames = 100;
    let start = Instant::now();
    for _ in 0..frames {
        terminal.draw(|frame| app.draw(frame)).unwrap();
    }
    println!(
        "tree rows=10000 viewport=120x40 frames={frames} elapsed={:?} per_frame={:?}",
        start.elapsed(),
        start.elapsed() / frames
    );
}
