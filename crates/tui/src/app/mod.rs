//! Application state, key handling, and view rendering.
//!
//! This replaces htop's `ScreenManager` + `Panel` focus stack with a single
//! `App` value and a `match` on `Screen`. See `docs/DESIGN.md` §6.

use gander_config::Config;
use gander_core::action::ProcessTarget;
use gander_core::row::{Field, Row};
use gander_core::system::SystemSnapshot;
use gander_core::table::{self, Dir, Filter, ProcTable};
use gander_core::{format, tree};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Tabs, Widget};
use ratatui::Frame;

use crate::marks::compose_tree;
use crate::meters::{Meter, MeterMode};
use crate::meters_impl;
use crate::theme::Theme;

mod events;
mod navigation;
mod panels;
mod state;

use events::*;
pub use events::{render_field, span_title, Key};
pub use state::{App, Input, InputKind, LayoutKind, Reaction, Screen};

#[cfg(test)]
mod monitoring_tests;
#[cfg(test)]
mod safety_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_columns_normalize_corrected_task_usage_exactly_once() {
        use gander_core::system::CpuTimes;

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 3],
            cpu_delta: vec![CpuTimes {
                user: 100,
                idle: 100,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut users = gander_core::users::Users::new();
        let mut task = Row::default_for_test(1);
        for (ordinary, normalized) in [(100.0, "50.0"), (200.0, "100.0")] {
            task.percent_cpu = ordinary;
            assert_eq!(
                render_field(&task, Field::PercentCpu, &snapshot, &mut users),
                format!("{ordinary:.1}")
            );
            assert_eq!(
                render_field(&task, Field::PercentNormCpu, &snapshot, &mut users),
                normalized
            );
        }
        assert_eq!(
            snapshot.cpu_usage(),
            0.5,
            "host usage stays machine-normalized"
        );
    }

    #[test]
    fn normalized_cpu_column_uses_one_core_when_core_entries_are_missing() {
        use gander_core::system::CpuTimes;

        let mut task = Row::default_for_test(1);
        task.percent_cpu = 100.0;
        let mut users = gander_core::users::Users::new();
        for entries in [0, 1] {
            let snapshot = SystemSnapshot {
                cpu: vec![CpuTimes::default(); entries],
                ..Default::default()
            };
            assert_eq!(
                render_field(&task, Field::PercentNormCpu, &snapshot, &mut users),
                "100.0"
            );
        }
    }

    fn row(pid: u32, cmd: &str) -> Row {
        let mut r = Row::default_for_test(pid);
        r.comm.try_push_str(cmd).unwrap();
        r
    }

    fn app_with(rows: Vec<Row>) -> App {
        let mut app = App::new(Config::default());
        app.apply_sample(SystemSnapshot::default(), rows);
        app
    }

    /// Draw `app` into a `width x height` test terminal and return the cells.
    ///
    /// Assertions about scrolling have to read the buffer: the bug they guard
    /// against was a state change that the renderer discarded, which no assertion
    /// on `App`'s fields can catch.
    fn render_to_string(app: &mut App, width: u16, height: u16) -> String {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        term.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    /// One process whose command line is far wider than a test terminal.
    ///
    /// Forced into the `htop` layout: the `panels` inspector wraps the command
    /// line into its own panel, so the tail would be on screen for reasons that
    /// have nothing to do with horizontal scrolling.
    fn app_with_long_commands() -> App {
        let mut r = Row::default_for_test(4242);
        r.comm.try_push_str("GoogleUpdater").unwrap();
        r.cmdline = Some(
            "/Applications/GoogleUpdater.app/Contents/MacOS/GoogleUpdater --crash-handler \
             --pid=1 --service=update END-OF-COMMAND"
                .into(),
        );
        let config = Config {
            layout: "htop".into(),
            ..Default::default()
        };
        let mut app = App::new(config);
        app.apply_sample(SystemSnapshot::default(), vec![r]);
        app
    }

    #[test]
    fn sort_cycle_advances_through_columns() {
        let mut app = app_with(vec![row(1, "a"), row(2, "b")]);
        let first = app.table.sort.field;
        app.cycle_sort(false);
        assert_ne!(app.table.sort.field, first);
        // cycling through every column returns to the start
        for _ in 0..app.columns().len() - 1 {
            app.cycle_sort(false);
        }
        assert_eq!(app.table.sort.field, first);
    }

    #[test]
    fn selection_is_clamped_to_visible_rows() {
        let mut app = app_with(vec![row(1, "a"), row(2, "b")]);
        app.handle_key(Key::Down);
        app.handle_key(Key::Down);
        app.handle_key(Key::Down);
        assert_eq!(app.selected, 1);
    }

    #[test]
    fn tagging_toggles() {
        let mut app = app_with(vec![row(7, "a")]);
        app.handle_key(Key::Char(' '));
        assert!(app.tags.contains(&ProcessTarget {
            pid: 7,
            starttime: 0
        }));
        app.handle_key(Key::Char(' '));
        assert!(!app.tags.contains(&ProcessTarget {
            pid: 7,
            starttime: 0
        }));
    }

    #[test]
    fn filter_is_applied_while_typing() {
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]);
        app.handle_key(Key::Char('\\'));
        assert!(app.input.active);
        app.handle_key(Key::Char('b'));
        assert_eq!(app.table.visible(), 1);
    }

    #[test]
    fn quit_sets_flag() {
        let mut app = app_with(vec![]);
        assert_eq!(app.handle_key(Key::Char('q')), Reaction::Quit);
        assert!(app.quit);
    }

    #[test]
    fn esc_leaves_help() {
        let mut app = app_with(vec![]);
        app.handle_key(Key::F(1));
        assert_eq!(app.screen, Screen::Help);
        app.handle_key(Key::Esc);
        assert_eq!(app.screen, Screen::ProcessList);
    }

    #[test]
    fn speed_keys_respect_bounds() {
        let mut app = app_with(vec![]);
        app.config.delay_ms = 100;
        app.handle_key(Key::Char('+'));
        assert_eq!(app.config.delay_ms, 100);
        app.config.delay_ms = 10_000;
        app.handle_key(Key::Char('-'));
        assert_eq!(app.config.delay_ms, 10_000);
    }

    #[test]
    fn every_core_appears_exactly_once() {
        // Regression guard: the header was a fixed four rows, so an 8-core
        // machine only ever showed the aggregate and the rest were clipped.
        //
        // The count is now cores *per line* as well as rows: on a wide terminal
        // htop's ladder puts 2, 4 or 8 cores on a line, so the CPU block costs
        // `ceil(cores / 2 / per_line) + 1` rows per column instead of one row per
        // core. Every core still has to be drawn exactly once.
        use gander_core::system::{CpuTimes, SystemSnapshot};

        // 200 cells: each half is 100 wide, which is 10 per-core cells at the
        // widest, so the configured 8-column layout is not width-clamped.
        let width = 200u16;
        for cores in [2usize, 4, 8, 16, 32, 64, 128] {
            let snapshot = SystemSnapshot {
                cpu: vec![CpuTimes::default(); cores + 1],
                cpu_delta: vec![CpuTimes::default(); cores + 1],
                ..Default::default()
            };

            let mut app = App::new(Config::default());
            app.apply_sample(snapshot, Vec::new());

            let (split, per_line) = crate::meters_impl::cpu_layout(cores);
            let cpu_rows: u16 = app
                .meters
                .iter()
                .filter(|m| m.name().starts_with("CPU"))
                .map(|m| m.rows(width / 2))
                .sum();

            let expected = if split {
                let half = cores / 2;
                let left = half.div_ceil(per_line as usize) + 1;
                let right = (cores - half).div_ceil(per_line as usize) + 1;
                left + right
            } else {
                1
            };
            assert_eq!(
                cpu_rows as usize, expected,
                "cores={cores} should render {expected} CPU rows"
            );
        }
    }

    /// The whole point of the change: a 128-core machine must not spend a
    /// screenful on the header.
    #[test]
    fn a_128_core_header_is_a_header_not_a_screenful() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 129],
            cpu_delta: vec![CpuTimes::default(); 129],
            ..Default::default()
        };
        let config = Config {
            layout: "htop".into(),
            ..Default::default()
        };
        let mut app = App::new(config);
        app.apply_sample(snapshot, Vec::new());

        // htop's ladder: 33-128 cores -> eight per line, split in half.
        assert_eq!(crate::meters_impl::cpu_layout(128), (true, 8));
        let h = app.header_height_debug(200);
        // Eight lines of cores plus the average row, then the tab strip: 13
        // rows, where one row per core would have wanted 66.
        assert!(h <= 14, "128 cores took {h} header rows");
    }

    #[test]
    fn header_splits_into_two_columns_above_four_cores() {
        use crate::meters::HeaderColumn;
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 9],
            cpu_delta: vec![CpuTimes::default(); 9],
            ..Default::default()
        };

        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, Vec::new());

        let left = app
            .meters
            .iter()
            .filter(|m| m.column() == HeaderColumn::Left)
            .count();
        let right = app
            .meters
            .iter()
            .filter(|m| m.column() == HeaderColumn::Right)
            .count();
        assert!(left > 0 && right > 0, "expected two non-empty columns");
    }

    #[test]
    fn small_machines_use_a_single_cpu_meter() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            // 4 cores plus the aggregate entry.
            cpu: vec![CpuTimes::default(); 5],
            cpu_delta: vec![CpuTimes::default(); 5],
            ..Default::default()
        };

        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, Vec::new());

        let cpu_meters: Vec<_> = app
            .meters
            .iter()
            .filter(|m| m.name().starts_with("CPU"))
            .collect();
        assert_eq!(cpu_meters.len(), 1);
        assert_eq!(cpu_meters[0].rows(80), 1, "4 cores or fewer show one row");
    }

    #[test]
    fn header_height_grows_with_cores() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let height_for = |cores: usize| {
            let snapshot = SystemSnapshot {
                cpu: vec![CpuTimes::default(); cores + 1],
                cpu_delta: vec![CpuTimes::default(); cores + 1],
                ..Default::default()
            };
            let mut app = App::new(Config::default());
            app.apply_sample(snapshot, Vec::new());
            app.header_height(200)
        };

        // Four or fewer cores: one CPU row on the left, three text meters on the
        // right, plus the tab row => 4.
        assert_eq!(height_for(2), 4);
        assert_eq!(height_for(4), 4);
        // 8 cores: `LeftCPUs`/`RightCPUs` one per line, five CPU rows per
        // column, plus the tab row.
        assert_eq!(height_for(8), 9);
        assert!(height_for(8) > height_for(4), "8 cores must not be clipped");
        // Past eight cores the ladder puts more cores on a line, so the header
        // grows in steps of one row per doubling rather than one row per core.
        // 16 and 64 cores both need five CPU rows per column; 128 needs nine.
        assert_eq!(height_for(16), 9, "16 cores: two per line, five CPU rows");
        assert_eq!(height_for(64), 9, "64 cores: eight per line, five CPU rows");
        assert_eq!(height_for(128), 13, "128 cores: eight per line, nine rows");
        assert!(
            height_for(128) < 20,
            "a 128-core header must leave the process list room"
        );
    }

    /// Render `app` into a `w`x`h` buffer and return the text, row by row.
    fn render_rows(app: &mut App, w: u16, h: u16) -> Vec<String> {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn the_htop_header_is_not_blank_on_a_many_core_machine() {
        // Regression guard: a 128-core machine wants 65 CPU rows per column. The
        // header is clamped to the terminal's height, and the old
        // `if y + h > area.bottom() { break; }` dropped the whole meter instead
        // of clipping it - so on a 50-row terminal the entire header rendered
        // blank and only the table was left.
        use gander_core::system::{CpuTimes, SystemSnapshot};

        for (cores, h) in [(128usize, 50u16), (128, 24), (64, 30), (16, 24)] {
            let snapshot = SystemSnapshot {
                cpu: vec![CpuTimes::default(); cores + 1],
                cpu_delta: vec![CpuTimes::default(); cores + 1],
                ..Default::default()
            };
            let config = Config {
                layout: "htop".into(),
                ..Default::default()
            };
            let mut app = App::new(config);
            app.apply_sample(snapshot, Vec::new());

            let rows = render_rows(&mut app, 100, h);
            assert!(
                rows[0].contains("CPU") || rows[0].contains("Avg"),
                "cores={cores} h={h}: the header's first row must be a CPU meter, got {:?}",
                rows[0]
            );
        }
    }

    #[test]
    fn a_clipped_cpu_meter_still_names_itself_cpu() {
        // A one-row slice of a split CPU meter used to keep the `Avg` label,
        // which reads as "the average of what?" once the core rows are gone.
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 129],
            cpu_delta: vec![CpuTimes::default(); 129],
            ..Default::default()
        };
        let config = Config {
            layout: "htop".into(),
            ..Default::default()
        };
        let mut app = App::new(config);
        app.apply_sample(snapshot, Vec::new());

        let rows = render_rows(&mut app, 100, 6);
        assert!(
            rows[0].contains("CPU"),
            "a squeezed CPU meter must still label itself CPU, got {:?}",
            rows[0]
        );
    }

    fn app_with_n_rows(n: u32) -> App {
        let rows: Vec<Row> = (1..=n)
            .map(|pid| {
                let mut r = Row::default_for_test(pid);
                r.comm.try_push_str(&format!("proc{pid}")).unwrap();
                r.percent_cpu = pid as f32;
                r
            })
            .collect();
        let mut app = App::new(Config::default());
        app.apply_sample(SystemSnapshot::default(), rows);
        app
    }

    #[test]
    fn selection_scrolls_into_view() {
        let mut app = app_with_n_rows(200);
        app.viewport = 10;

        // Walk down past the first screen; `offset` used to stay 0 forever.
        for _ in 0..25 {
            app.handle_key(Key::Down);
        }
        assert_eq!(app.selected, 25);
        assert!(
            app.selected < app.offset + app.viewport,
            "selected {} must be inside offset {} + viewport {}",
            app.selected,
            app.offset,
            app.viewport
        );

        // And back up again.
        for _ in 0..30 {
            app.handle_key(Key::Up);
        }
        assert_eq!(app.selected, 0);
        assert_eq!(app.offset, 0);
    }

    #[test]
    fn paging_moves_by_one_screen() {
        let mut app = app_with_n_rows(200);
        app.viewport = 20;

        app.handle_key(Key::PgDn);
        assert_eq!(app.selected, 20);
        app.handle_key(Key::PgDn);
        assert_eq!(app.selected, 40);
        app.handle_key(Key::PgUp);
        assert_eq!(app.selected, 20);
    }

    #[test]
    fn end_keeps_the_bottom_of_the_list_filled() {
        let mut app = app_with_n_rows(200);
        app.viewport = 10;
        app.handle_key(Key::End);
        assert_eq!(app.selected, 199);
        // offset + viewport must land on the last row, not past it.
        assert_eq!(app.offset + app.viewport, 200);
    }

    #[test]
    fn horizontal_scroll_is_applied() {
        // This test used to assert only that `h_offset` changed, which was true
        // while the renderer clamped it straight back to 0: the field moved and
        // the screen did not. It now draws and compares the actual cells, so it
        // fails if the offset is computed and then ignored again.
        let mut app = app_with_long_commands();
        let width = 100;
        let before = render_to_string(&mut app, width, 12);
        assert_eq!(app.h_offset, 0);

        app.handle_key(Key::Right);
        let after = render_to_string(&mut app, width, 12);
        assert!(app.h_offset > 0, "the offset must survive the clamp");
        assert_ne!(before, after, "the table must actually move");

        // Back to the left edge, and never past it.
        for _ in 0..40 {
            app.handle_key(Key::Left);
        }
        assert_eq!(app.h_offset, 0);
        assert_eq!(
            render_to_string(&mut app, width, 12),
            before,
            "scrolling back must restore the original frame"
        );
    }

    /// The tail of a long command line must be reachable, which was the point.
    #[test]
    fn scrolling_right_reveals_the_end_of_the_command() {
        let mut app = app_with_long_commands();
        let width = 100;
        // The tail starts past the right edge of a 100-cell terminal.
        let before = render_to_string(&mut app, width, 12);
        assert!(!before.contains("END-OF-COMMAND"), "{before}");

        for _ in 0..40 {
            app.handle_key(Key::Right);
        }
        let after = render_to_string(&mut app, width, 12);
        assert!(
            after.contains("END-OF-COMMAND"),
            "scrolling to the end must show the end of the command:\n{after}"
        );
        // And it must stop there rather than scrolling into blank space.
        app.handle_key(Key::Right);
        assert_eq!(render_to_string(&mut app, width, 12), after);
    }

    /// A short command must not make the table scrollable.
    #[test]
    fn a_command_that_fits_is_not_scrollable() {
        let mut app = app_with(vec![row(1, "sshd")]);
        let width = 120;
        let _ = render_to_string(&mut app, width, 8);
        app.handle_key(Key::Right);
        assert_eq!(app.h_offset, 0);
    }

    /// The issue that started this: a command wider than the terminal was cut at
    /// the edge with nothing to indicate more text existed.
    #[test]
    fn a_long_command_makes_the_table_wider_than_the_screen() {
        let mut app = app_with_long_commands();
        let _ = render_to_string(&mut app, 100, 12);
        assert!(
            app.last_total_width > app.last_area_width,
            "table {} must exceed the screen {}",
            app.last_total_width,
            app.last_area_width
        );
    }

    /// Tree mode indents the command, so the measured width must include the
    /// prefix. Otherwise the deepest row's last few cells stay unreachable.
    #[test]
    fn the_tree_prefix_is_counted_in_the_command_width() {
        let mut mit = Row::default_for_test(1000);
        mit.comm.try_push_str("mit").unwrap();
        let mut child = Row::default_for_test(1001);
        child.ppid = 1000;
        child.comm.try_push_str("child").unwrap();
        // Long enough that the fixed columns plus this text overflow 90 cells
        // once the two-cell tree prefix is added, and short enough that they do
        // not overflow without it.
        child.cmdline = Some("/usr/bin/child --argument-one --argument-two".into());

        let config = Config {
            layout: "htop".into(),
            ..Default::default()
        };
        let mut app = App::new(config);
        app.apply_sample(SystemSnapshot::default(), vec![mit, child]);

        let width = 56;
        let fixed = 7 + 10 + 4 + 4 + 6 + 6 + 9; // PID USER PRI NI CPU% MEM% TIME+
        let text = "/usr/bin/child --argument-one --argument-two"
            .chars()
            .count() as u16;
        assert!(
            fixed + text > width,
            "the command must overflow on its own for this to test the prefix"
        );
        // Without the prefix the column would be this wide.
        assert_eq!(fixed + text, 90);

        let _ = render_to_string(&mut app, width, 12);
        let flat_width = app.last_total_width;

        app.handle_key(Key::Char('t'));
        assert!(app.table.tree_mode, "tree view must be on");
        let _ = render_to_string(&mut app, width, 12);
        assert!(
            app.last_total_width > flat_width,
            "the tree prefix must widen the command column: {} vs {}",
            app.last_total_width,
            flat_width
        );

        // Scroll to the end and the tail must still be readable, prefix and all.
        for _ in 0..40 {
            app.handle_key(Key::Right);
        }
        let drawn = render_to_string(&mut app, width, 12);
        assert!(
            drawn.contains("two"),
            "the indented tail must be reachable:\n{drawn}"
        );
    }

    #[test]
    fn signal_picker_sends_the_selected_signal() {
        // Use a disposable child so nothing real is harmed.
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();

        let mut app = App::new(Config::default());
        let mut row = Row::default_for_test(pid);
        row.comm.try_push_str("sleep").unwrap();
        app.apply_sample(SystemSnapshot::default(), vec![row]);
        app.viewport = 5;

        // Open the picker and confirm SIGTERM (the default selection).
        app.table.rows[0].starttime = ProcessTarget::capture(pid).unwrap().starttime;
        app.handle_key(Key::F(9));
        assert!(matches!(app.screen, Screen::SignalPicker { .. }));
        app.handle_key(Key::Enter);

        // The child must actually die.
        let status = child.wait().expect("wait");
        assert!(!status.success(), "sleep should have been terminated");
    }

    #[test]
    fn signal_picker_cancel_does_nothing() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();

        let mut app = App::new(Config::default());
        let mut row = Row::default_for_test(pid);
        row.comm.try_push_str("sleep").unwrap();
        app.apply_sample(SystemSnapshot::default(), vec![row]);
        app.viewport = 5;

        app.handle_key(Key::F(9));
        app.handle_key(Key::Esc);
        assert_eq!(app.screen, Screen::ProcessList);

        // Still alive: kill it ourselves so the test does not leak a process.
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn signal_picker_cursor_moves() {
        let mut app = app_with_n_rows(3);
        app.viewport = 5;

        app.handle_key(Key::F(9));
        let Screen::SignalPicker { cursor } = app.screen else {
            panic!("picker should be open");
        };
        // htop defaults to SIGTERM.
        assert_eq!(gander_core::action::SIGNALS[cursor].0, 15);

        app.handle_key(Key::Down);
        let Screen::SignalPicker { cursor } = app.screen else {
            panic!("picker should still be open")
        };
        assert!(cursor > 0);

        app.handle_key(Key::Home);
        let Screen::SignalPicker { cursor } = app.screen else {
            panic!()
        };
        assert_eq!(cursor, 0);
    }

    #[test]
    fn each_tab_keeps_its_own_sort() {
        let mut config = Config::default();
        // Two tabs with different sorts, as a user would set up.
        config.tabs = vec![
            config.tabs[0].clone(),
            gander_config::TabConfig {
                name: "Memory".into(),
                columns: vec!["PID".into(), "PERCENT_MEM".into(), "COMM".into()],
                sort: gander_config::SortConfig {
                    field: "PERCENT_MEM".into(),
                    desc: true,
                },
            },
        ];
        config.active_tab = 0;
        // This test is about the tab mechanism, not the layout: the panels
        // layout substitutes its own leaner column set while the user has not
        // customized anything, which would make the count assertion meaningless.
        config.layout = "htop".into();

        let mut app = App::new(config);
        app.viewport = 5;
        app.apply_sample(SystemSnapshot::default(), Vec::new());

        // Assert against the config rather than a hardcoded field: this test is
        // about tabs keeping their own sort, so it must not break every time the
        // shipped default changes.
        let tab0_sort = app.config.tabs[0].sort();
        assert_eq!(app.table.sort.field, tab0_sort.field, "tab 0 starts here");
        assert_eq!(app.table.sort.dir, tab0_sort.dir);
        assert_eq!(
            app.columns().len(),
            app.config.tabs[0].fields().len(),
            "tab 0 keeps its own columns"
        );

        app.handle_key(Key::Tab);
        assert_eq!(app.config.active_tab, 1);
        assert_eq!(
            app.table.sort.field,
            Field::PercentMem,
            "switching tabs must load that tab's sort"
        );
        assert_eq!(app.columns().len(), 3, "and its columns");

        // Changing the sort here must not leak into the other tab.
        app.cycle_sort(false);
        let tab1_sort = app.table.sort.field;
        app.handle_key(Key::BackTab);
        assert_eq!(app.config.active_tab, 0);
        assert_eq!(
            app.table.sort.field, tab0_sort.field,
            "tab 0's sort survived the round trip"
        );

        app.handle_key(Key::Tab);
        assert_eq!(app.table.sort.field, tab1_sort, "tab 1 kept its own change");
    }

    #[test]
    fn cycling_tabs_with_only_one_configured_explains_itself() {
        let mut app = app_with_n_rows(3);
        app.config.tabs.truncate(1);
        app.handle_key(Key::Tab);
        assert_eq!(app.config.active_tab, 0);
        assert!(
            app.status
                .as_deref()
                .unwrap_or("")
                .contains("one screen tab"),
            "should say why nothing happened, got {:?}",
            app.status
        );
    }

    #[test]
    fn tab_switch_preserves_the_selected_identity() {
        let mut config = Config::default();
        config.tabs.push(config.tabs[0].clone());
        let mut app = App::new(config);
        app.viewport = 5;
        app.apply_sample(
            SystemSnapshot::default(),
            (1..=50).map(Row::default_for_test).collect::<Vec<_>>(),
        );

        for _ in 0..10 {
            app.handle_key(Key::Down);
        }
        assert_eq!(app.selected, 10);

        app.handle_key(Key::Tab);
        assert_eq!(
            app.selected_row().unwrap().pid,
            11,
            "a different tab retains the live process"
        );
        assert!(app.offset <= app.selected);
    }

    #[test]
    fn render_field_formats_without_panicking() {
        let snap = SystemSnapshot::default();
        let r = row(1, "x");
        let mut users = gander_core::users::Users::new();
        for f in [
            Field::Pid,
            Field::Comm,
            Field::PercentCpu,
            Field::PercentMem,
            Field::Time,
            Field::Elapsed,
            Field::VirtMem,
            Field::ResMem,
            Field::User,
            Field::State,
        ] {
            let _ = render_field(&r, f, &snap, &mut users);
        }
    }

    #[test]
    fn draw_does_not_panic_on_empty_state() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = app_with(Vec::new());
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn draw_with_a_live_sample() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        use gander_core::PlatformSampler as _;
        let mut sampler = gander_core::Sampler::default();
        let (snapshot, rows) = sampler.sample();
        assert!(!rows.is_empty(), "a live sample must contain processes");

        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, rows);

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();

        let buffer = terminal.backend().buffer();
        let rendered: String = buffer
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect::<Vec<_>>()
            .join("");
        assert!(rendered.contains("PID"), "header must be drawn");
        assert!(rendered.contains("F10"), "function bar must be drawn");
    }

    #[test]
    fn a_opens_the_affinity_panel_for_the_selected_process() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 9],
            cpu_delta: vec![CpuTimes::default(); 9],
            ..Default::default()
        };
        let mut app = App::new(Config::default());
        let mut rows: Vec<Row> = (1..=5).map(Row::default_for_test).collect();
        rows[0].comm.try_push_str("first").unwrap();
        app.apply_sample(snapshot, rows);
        app.selected = 0;
        let pid = app.selected_row().expect("a selected row").pid;

        app.handle_key(Key::Char('a'));
        match &app.screen {
            Screen::Affinity(panel) => {
                assert_eq!(panel.pid, pid, "the selected row's pid");
                assert_eq!(panel.cores, 8, "one entry per core");
            }
            other => panic!("expected the affinity panel, got {other:?}"),
        }

        // The panel closes on Esc and leaves the list untouched.
        app.handle_key(Key::Esc);
        assert_eq!(app.screen, Screen::ProcessList);
    }

    #[test]
    fn a_on_an_empty_table_explains_itself() {
        let mut app = app_with_n_rows(0);
        app.handle_key(Key::Char('a'));
        assert_eq!(app.screen, Screen::ProcessList);
        assert!(app.status.as_deref().unwrap_or("").contains("no process"));
    }

    #[test]
    fn i_opens_the_io_priority_panel() {
        let mut app = app_with_n_rows(3);
        app.selected = 1;
        let pid = app.selected_row().unwrap().pid;

        app.handle_key(Key::Char('i'));
        match &app.screen {
            Screen::IoPriority(panel) => assert_eq!(panel.pid, pid),
            other => panic!("expected the I/O priority panel, got {other:?}"),
        }

        // Space is safe on every platform: it cycles where supported and is a
        // no-op where not, but must never panic or close the panel.
        app.handle_key(Key::Char(' '));
        assert!(matches!(app.screen, Screen::IoPriority(_)));

        app.handle_key(Key::Esc);
        assert_eq!(app.screen, Screen::ProcessList);
    }

    #[test]
    fn both_panels_draw() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        for key in [Key::Char('a'), Key::Char('i')] {
            let mut app = app_with_n_rows(3);
            app.selected = 0;
            app.handle_key(key);
            let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
            term.draw(|f| app.draw(f)).unwrap();
        }
    }

    #[test]
    fn each_meter_keeps_its_own_mode() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 5],
            cpu_delta: vec![CpuTimes::default(); 5],
            ..Default::default()
        };
        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, Vec::new());
        assert!(app.meters.len() > 2);

        // Everything starts as configured (bar / text).
        let before: Vec<MeterMode> = (0..app.meters.len())
            .map(|i| app.meter_mode_at(i))
            .collect();

        app.cycle_meter_mode(1);
        assert_ne!(app.meter_mode_at(1), before[1], "meter 1 changed");
        for i in [0usize, 2] {
            assert_eq!(
                app.meter_mode_at(i),
                before[i],
                "meter {i} must not change with meter 1"
            );
        }

        // And the choice is written back to the *right* config entry, so it
        // survives a save. The flat index is not the config index: a collapsed
        // CPU pair shifts everything after it.
        let source = app.meter_sources[1];
        let persisted = match source.column {
            crate::meters::HeaderColumn::Left => &app.config.meters_left[source.index],
            crate::meters::HeaderColumn::Right => &app.config.meters_right[source.index],
        };
        assert_eq!(persisted.name, app.meters[1].name());
        assert_eq!(
            persisted.mode,
            meters_impl::mode_name(app.meter_modes[1]),
            "meter 1's mode must be persisted on its own entry"
        );
    }

    fn thread_row(pid: u32, tgid: u32) -> Row {
        let mut r = Row::default_for_test(pid);
        r.tgid = tgid;
        r.ppid = tgid;
        r.is_thread = true;
        r.flags = r.flags.insert(gander_core::row::RowFlags::USERLAND_THREAD);
        r
    }

    #[test]
    fn the_default_layout_is_panels_and_l_switches_it() {
        let app = App::new(Config::default());
        assert_eq!(app.layout, LayoutKind::Panels, "panels is the default");

        let mut app = app_with_n_rows(5);
        app.handle_key(Key::Char('L'));
        assert_eq!(app.layout, LayoutKind::Htop);
        assert_eq!(app.config.layout, "htop", "the switch persists");
        app.handle_key(Key::Char('L'));
        assert_eq!(app.layout, LayoutKind::Panels);
        assert_eq!(app.config.layout, "panels");
    }

    #[test]
    fn the_layout_is_read_from_the_config() {
        let config = Config {
            layout: "htop".into(),
            ..Config::default()
        };
        assert_eq!(App::new(config).layout, LayoutKind::Htop);

        // Anything unrecognised falls back to the new layout rather than an
        // empty screen.
        let config = Config {
            layout: "nonsense".into(),
            ..Config::default()
        };
        assert_eq!(App::new(config).layout, LayoutKind::Panels);
        assert_eq!(LayoutKind::from_config("CLASSIC"), LayoutKind::Htop);
    }

    /// The panels layout must render the system column and the inspector.
    #[test]
    fn the_panels_layout_draws_three_bands() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = app_with_n_rows(30);
        app.selected = 0;
        let mut term = Terminal::new(TestBackend::new(140, 30)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();

        // System column: a bar label plus a fact with no other home in this layout.
        assert!(text.contains("CPU"), "system column");
        assert!(text.contains("LOAD"), "load belongs in the system column");
        assert!(text.contains("MEM"), "memory bar");
        // Inspector: the state spelled out, which no column shows.
        assert!(
            text.contains("sleeping") || text.contains("running") || text.contains("unknown"),
            "the inspector should describe the state in words"
        );
        // Dividers.
        assert!(text.contains('│'), "panels are separated");
        // And the table itself.
        assert!(text.contains("PID"), "the table is still there");
    }

    #[test]
    fn a_narrow_terminal_falls_back_to_the_compact_layout() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = app_with_n_rows(10);
        // 40 columns cannot hold two side panels plus a table, so the panels
        // layout must degrade instead of drawing slivers.
        let mut term = Terminal::new(TestBackend::new(40, 12)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("PID"), "the table survives at 40 columns");
    }

    #[test]
    fn switching_the_selection_updates_the_inspector() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = app_with_n_rows(5);
        let render = |app: &mut App| -> String {
            let mut term = Terminal::new(TestBackend::new(130, 24)).unwrap();
            term.draw(|f| app.draw(f)).unwrap();
            term.backend()
                .buffer()
                .content()
                .iter()
                .map(|c| c.symbol())
                .collect()
        };

        app.selected = 0;
        let first = render(&mut app);
        app.selected = 3;
        let second = render(&mut app);

        // The inspector shows the selected pid in the top-left of its panel, so
        // the two renders must differ.
        assert_ne!(
            first, second,
            "moving the selection must redraw the details"
        );
    }

    /// The in-table value bars are drawn as a background style, so a text-only
    /// assertion cannot see them; this checks the cell styles directly.
    #[test]
    fn the_panels_layout_paints_value_bars_behind_cpu_and_memory() {
        use ratatui::backend::TestBackend;
        use ratatui::style::Color;
        use ratatui::Terminal;

        let mut app = app_with_n_rows(20);
        // Give the rows a spread of CPU% so the bars have different lengths.
        for (i, row) in app.table.rows.iter_mut().enumerate() {
            row.percent_cpu = (20 - i) as f32;
            row.percent_mem = 1.0;
        }
        app.reorder();
        app.selected = 0;

        let mut term = Terminal::new(TestBackend::new(140, 25)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let buf = term.backend().buffer();

        // Count cells carrying the value-bar background, and the longest run on
        // any single line: the top row must have a bar longer than the last one.
        let is_bar = |bg: Color| bg == app.theme.row_value_bar.bg.unwrap_or(Color::Reset);
        let runs: Vec<usize> = (0..25)
            .map(|y| {
                let mut best = 0usize;
                let mut cur = 0usize;
                for x in 0..140 {
                    if is_bar(buf[(x, y)].style().bg.unwrap_or(Color::Reset)) {
                        cur += 1;
                        best = best.max(cur);
                    } else {
                        cur = 0;
                    }
                }
                best
            })
            .collect();

        assert!(
            runs.iter().any(|&r| r > 0),
            "no value bars were painted at all"
        );

        // The first data rows have the largest values, so at least one early line
        // must show a longer bar than the shortest non-zero bar painted.
        let non_zero: Vec<usize> = runs.iter().copied().filter(|&r| r > 0).collect();
        assert!(
            non_zero.iter().max() > non_zero.iter().min(),
            "bars should vary with the value, got {non_zero:?}"
        );
    }

    #[test]
    fn value_bars_are_absent_from_the_htop_layout() {
        use ratatui::backend::TestBackend;
        use ratatui::style::Color;
        use ratatui::Terminal;

        // This test asserts the *htop layout* never paints the table's in-cell
        // value bars. It reads the bar background off the *theme*, so it must pin
        // the classic htop theme rather than whatever the config default is now
        // (the default is the in-house `gander` theme, which shares colors with
        // other elements and would make the assertion fire on those instead).
        let config = Config {
            layout: "htop".into(),
            color_scheme: "default".into(),
            ..Config::default()
        };
        let mut app = App::new(config);
        let rows: Vec<Row> = (1..=10)
            .map(|pid| {
                let mut r = Row::default_for_test(pid);
                r.percent_cpu = 5.0;
                r
            })
            .collect();
        app.apply_sample(SystemSnapshot::default(), rows);

        let mut term = Terminal::new(TestBackend::new(120, 20)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let buf = term.backend().buffer();
        let bar_bg = app.theme.row_value_bar.bg.unwrap_or(Color::Reset);
        let found = (0..20)
            .any(|y| (0..120).any(|x| buf[(x, y)].style().bg.unwrap_or(Color::Reset) == bar_bg));
        assert!(!found, "the htop layout must not paint table value bars");
    }

    #[test]
    fn h_toggles_thread_rows_and_the_default_hides_them() {
        let mut app = app_with_n_rows(2);
        // Add a thread under pid 1.
        app.table.rows.push(thread_row(9001, 1));
        app.table.show_userland_threads = false;
        app.reorder();
        let without = app.table.visible();
        assert!(
            !app.table
                .view
                .order
                .iter()
                .any(|&i| app.table.rows[i].is_thread),
            "threads are hidden by default"
        );

        app.handle_key(Key::Char('H'));
        assert!(app.table.show_userland_threads);
        assert_eq!(
            app.table.visible(),
            without + 1,
            "enabling H must reveal exactly the thread row"
        );
        assert!(app.status.as_deref().unwrap_or("").contains("threads"));

        app.handle_key(Key::Char('H'));
        assert!(!app.table.show_userland_threads);
        assert_eq!(app.table.visible(), without);
    }

    #[test]
    fn threads_appear_nested_under_their_process_in_tree_view() {
        let mut app = app_with_n_rows(1); // pid 1
        app.table.rows.push(thread_row(9001, 1));
        app.table.rows.push(thread_row(9002, 1));
        app.table.show_userland_threads = true;
        app.table.tree_mode = true;
        app.reorder();

        // The leader is first, then its threads indented beneath it.
        let order = app.table.view.order.clone();
        let leader_pos = order
            .iter()
            .position(|&i| app.table.rows[i].pid == 1)
            .expect("leader");
        let thread_positions: Vec<usize> = order
            .iter()
            .enumerate()
            .filter(|(_, &i)| app.table.rows[i].is_thread)
            .map(|(pos, _)| pos)
            .collect();
        assert_eq!(thread_positions.len(), 2);
        for pos in thread_positions {
            assert!(pos > leader_pos, "threads must follow their leader");
            assert_eq!(app.table.rows[order[pos]].depth, 1, "one level in");
        }
    }

    #[test]
    fn the_thread_setting_round_trips_through_the_config() {
        let mut app = app_with_n_rows(1);
        app.handle_key(Key::Char('H'));
        assert!(app.config.show_userland_threads);
        app.handle_key(Key::Char('H'));
        assert!(!app.config.show_userland_threads);

        // And it is honoured when a config arrives.
        let config = Config {
            show_userland_threads: true,
            ..Config::default()
        };
        let app = App::new(config);
        assert!(app.table.show_userland_threads);
    }

    #[test]
    fn the_header_cursor_wraps_and_m_acts_only_on_it() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 9],
            cpu_delta: vec![CpuTimes::default(); 9],
            ..Default::default()
        };
        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, Vec::new());
        let n = app.meters.len();
        assert!(n > 2);

        // Starts at the first meter and wraps in both directions.
        assert_eq!(app.meter_cursor, 0);
        app.handle_key(Key::HeaderPrev);
        assert_eq!(app.meter_cursor, n - 1, "wraps backwards");
        app.handle_key(Key::HeaderNext);
        assert_eq!(app.meter_cursor, 0, "wraps forwards");

        // Move to a middle meter and flip only that one.
        app.handle_key(Key::HeaderNext);
        app.handle_key(Key::HeaderNext);
        let target = app.meter_cursor;
        let before: Vec<MeterMode> = (0..n).map(|i| app.meter_mode_at(i)).collect();

        app.handle_key(Key::Char('m'));
        assert_ne!(app.meter_mode_at(target), before[target], "meter {target}");
        for (i, was) in before.iter().enumerate() {
            if i != target {
                assert_eq!(app.meter_mode_at(i), *was, "meter {i} must not change");
            }
        }

        // The status line names the meter and its new mode.
        let status = app.status.clone().unwrap_or_default();
        assert!(status.contains(app.meters[target].name()), "got {status:?}");
    }

    #[test]
    fn the_header_cursor_survives_a_shrinking_header() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 9],
            cpu_delta: vec![CpuTimes::default(); 9],
            ..Default::default()
        };
        let mut app = App::new(Config::default());
        app.apply_sample(snapshot, Vec::new());
        for _ in 0..10 {
            app.handle_key(Key::HeaderNext);
        }
        assert!(app.meter_cursor < app.meters.len());

        // Rebuilding with fewer meters must not leave the cursor out of range.
        app.config.meters_left = vec![gander_config::MeterConfig::new("Memory", "bar")];
        app.config.meters_right = vec![gander_config::MeterConfig::new("Tasks", "text")];
        app.rebuild_header(8);
        // `m` must not panic even if the cursor is stale.
        app.handle_key(Key::Char('m'));
        assert!(app.meter_cursor < app.meters.len() || app.meters.is_empty());
    }

    #[test]
    fn the_selected_meter_is_visibly_marked() {
        use gander_core::system::{CpuTimes, SystemSnapshot};
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 9],
            cpu_delta: vec![CpuTimes::default(); 9],
            ..Default::default()
        };
        // The header meter cursor only exists in the htop layout; the panels
        // layout has no header.
        let config = Config {
            layout: "htop".into(),
            ..Config::default()
        };
        let mut app = App::new(config);
        app.apply_sample(snapshot, Vec::new());

        // The cursor is a background style on the meter's own label, so inspect
        // cell styles rather than text: it must mark the first meter and nothing
        // else, and it must sit on the *selected* meter's row.
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let buf = term.backend().buffer();

        // Compare the *whole* style, not just the background: the meters paint
        // their own tracks with the same background colour, so a bg-only check
        // cannot tell the cursor from a bar. The distinguishing feature is the
        // foreground colour, and that is what a user sees too.
        let cursor = app.theme.meter_cursor;
        let is_cursor = |s: ratatui::style::Style| {
            s.fg == cursor.fg && s.bg == cursor.bg && s.add_modifier == cursor.add_modifier
        };
        let marked_rows = |buf: &ratatui::buffer::Buffer| -> Vec<u16> {
            (0..30)
                .filter(|&y| (0..100).any(|x| is_cursor(buf[(x, y)].style())))
                .collect()
        };
        assert_eq!(
            marked_rows(buf),
            vec![0],
            "only the first meter's own row may be marked"
        );

        // Moving the cursor moves the mark, and still marks exactly one row.
        app.handle_key(Key::HeaderNext);
        let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();
        term.draw(|f| app.draw(f)).unwrap();
        let marked = marked_rows(term.backend().buffer());
        assert_eq!(
            marked.len(),
            1,
            "still exactly one marked row, got {marked:?}"
        );
    }

    #[test]
    fn rebuilding_the_header_keeps_the_modes_of_surviving_meters() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 5],
            cpu_delta: vec![CpuTimes::default(); 5],
            ..Default::default()
        };
        let mut app = App::new(Config::default());
        app.apply_sample(snapshot.clone(), Vec::new());

        // Put a meter in graph mode, then rebuild (as the setup screen does).
        let idx = app
            .meters
            .iter()
            .position(|m| m.name() == "Memory")
            .expect("Memory meter");
        while app.meter_mode_at(idx) != MeterMode::Graph {
            app.cycle_meter_mode(idx);
        }

        app.rebuild_header(snapshot.cpu_count());
        let idx = app
            .meters
            .iter()
            .position(|m| m.name() == "Memory")
            .expect("Memory meter after rebuild");
        assert_eq!(
            app.meter_mode_at(idx),
            MeterMode::Graph,
            "the user's mode must survive a header rebuild"
        );
    }

    #[test]
    fn a_configured_header_is_honoured() {
        use gander_core::system::{CpuTimes, SystemSnapshot};

        let config = Config {
            meters_left: vec![gander_config::MeterConfig::new("Memory", "text")],
            meters_right: vec![gander_config::MeterConfig::new("Clock", "graph")],
            ..Config::default()
        };

        let snapshot = SystemSnapshot {
            cpu: vec![CpuTimes::default(); 5],
            cpu_delta: vec![CpuTimes::default(); 5],
            ..Default::default()
        };
        let mut app = App::new(config);
        app.apply_sample(snapshot, Vec::new());

        let names: Vec<&str> = app.meters.iter().map(|m| m.name()).collect();
        // A CPU meter is forced in when the config omits one, so the machine's
        // load is never invisible.
        assert!(names.contains(&"CPU"), "got {names:?}");
        assert!(names.contains(&"Memory"), "got {names:?}");
        assert!(names.contains(&"Clock"), "got {names:?}");
        assert!(!names.contains(&"Swap"), "unlisted meters must not appear");

        let clock = app.meters.iter().position(|m| m.name() == "Clock").unwrap();
        assert_eq!(app.meter_mode_at(clock), MeterMode::Graph);
    }

    #[test]
    fn draw_does_not_panic_with_rows() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut app = app_with(vec![row(1, "init"), row(2, "bash")]);
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
    }
}

#[cfg(test)]
mod m1_tests {
    //! Tests for the M1 additions: network/disk meters in the header, the
    //! search/filter prompt actually being drawn, and persisted history.

    use super::*;
    use gander_config::Config;
    use gander_core::row::Row;

    fn app_with(rows: Vec<Row>) -> App {
        let mut app = App::new(Config::default());
        app.apply_sample(SystemSnapshot::default(), rows);
        app
    }

    fn row(pid: u32, comm: &str) -> Row {
        let mut r = Row::default_for_test(pid);
        r.comm.try_push_str(comm).unwrap();
        r
    }

    fn render_to_string(app: &mut App, width: u16, height: u16) -> String {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..height {
            for x in 0..width {
                out.push_str(buffer[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn temp_history_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gander-app-history-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// `Esc` must clear the filter.
    ///
    /// It could not: the handler reset `self.input` and then asked
    /// `self.input.kind`, which was already `None`. The only way out of a filter
    /// was to erase it one character at a time.
    #[test]
    fn esc_clears_an_active_filter() {
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]);
        app.handle_key(Key::Char('\\'));
        app.handle_key(Key::Char('b'));
        assert_eq!(app.table.visible(), 1, "the filter is live while typing");

        app.handle_key(Key::Esc);
        assert!(!app.input.active, "the prompt closes");
        assert!(app.filter.is_none(), "the filter is gone");
        assert_eq!(app.table.visible(), 2, "every row is visible again");
    }

    /// A submitted search is remembered; a cancelled one is not.
    #[test]
    fn only_submitted_prompts_are_remembered() {
        let dir = temp_history_dir("submit");
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]).with_history(dir.clone());

        // Cancelled: never reaches the history.
        app.handle_key(Key::Char('/'));
        app.handle_key(Key::Char('c'));
        app.handle_key(Key::Char('x'));
        app.handle_key(Key::Esc);

        // Submitted.
        app.handle_key(Key::Char('/'));
        app.handle_key(Key::Char('b'));
        app.handle_key(Key::Enter);

        assert_eq!(app.search_history.len(), 1);
        assert_eq!(app.search_history.recent(0), Some("b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_and_filter_history_are_separate() {
        let dir = temp_history_dir("separate");
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]).with_history(dir.clone());

        app.handle_key(Key::Char('/'));
        app.handle_key(Key::Char('a'));
        app.handle_key(Key::Enter);

        app.handle_key(Key::Char('\\'));
        app.handle_key(Key::Char('b'));
        app.handle_key(Key::Enter);

        assert_eq!(app.search_history.recent(0), Some("a"));
        assert_eq!(app.filter_history.recent(0), Some("b"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Up recalls the newest entry; Down walks back out to an empty buffer.
    #[test]
    fn up_and_down_walk_the_history() {
        let dir = temp_history_dir("walk");
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta"), row(3, "gamma")])
            .with_history(dir.clone());

        for term in ["alpha", "beta"] {
            app.handle_key(Key::Char('/'));
            for ch in term.chars() {
                app.handle_key(Key::Char(ch));
            }
            app.handle_key(Key::Enter);
        }

        app.handle_key(Key::Char('/'));
        assert!(app.input.buffer.is_empty());

        app.handle_key(Key::Up);
        assert_eq!(app.input.buffer, "beta", "Up starts at the newest entry");
        app.handle_key(Key::Up);
        assert_eq!(app.input.buffer, "alpha");
        // Already at the oldest: it stays rather than wrapping.
        app.handle_key(Key::Up);
        assert_eq!(app.input.buffer, "alpha");

        app.handle_key(Key::Down);
        assert_eq!(app.input.buffer, "beta");
        app.handle_key(Key::Down);
        assert_eq!(app.input.buffer, "", "back to a blank prompt");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Typing after a recall abandons the history position.
    #[test]
    fn editing_a_recalled_entry_resets_the_cursor() {
        let dir = temp_history_dir("reset");
        let mut app = app_with(vec![row(1, "alpha")]).with_history(dir.clone());

        app.handle_key(Key::Char('/'));
        for ch in "alpha".chars() {
            app.handle_key(Key::Char(ch));
        }
        app.handle_key(Key::Enter);

        app.handle_key(Key::Char('/'));
        app.handle_key(Key::Up);
        assert_eq!(app.input.buffer, "alpha");
        assert_eq!(app.input.history_cursor, 1);

        app.handle_key(Key::Char('x'));
        assert_eq!(app.input.history_cursor, 0, "typing leaves history mode");

        // The next Up starts from the newest entry again.
        app.handle_key(Key::Up);
        assert_eq!(app.input.buffer, "alpha");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_recalled_filter_takes_effect_immediately() {
        let dir = temp_history_dir("recall-filter");
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]).with_history(dir.clone());

        app.handle_key(Key::Char('\\'));
        app.handle_key(Key::Char('b'));
        app.handle_key(Key::Enter);
        assert_eq!(app.table.visible(), 1);

        // Clear, then recall.
        app.handle_key(Key::Esc);
        assert_eq!(app.table.visible(), 2);

        app.handle_key(Key::Char('\\'));
        app.handle_key(Key::Up);
        assert_eq!(
            app.table.visible(),
            1,
            "the recalled filter applies at once"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// History survives a restart: the whole point of persisting it.
    #[test]
    fn history_is_reloaded_on_the_next_run() {
        let dir = temp_history_dir("reload");
        {
            let mut app = app_with(vec![row(1, "alpha")]).with_history(dir.clone());
            app.handle_key(Key::Char('\\'));
            for ch in "nginx|node".chars() {
                app.handle_key(Key::Char(ch));
            }
            app.handle_key(Key::Enter);
            app.save_history();
        }

        let app = app_with(vec![row(1, "alpha")]).with_history(dir.clone());
        assert_eq!(app.filter_history.recent(0), Some("nginx|node"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An `App` built without `with_history` must not touch the real state dir.
    #[test]
    fn a_fresh_app_has_empty_history() {
        let app = app_with(vec![]);
        assert!(app.search_history.is_empty());
        assert!(app.filter_history.is_empty());
    }

    /// The prompt has to be visible. It was not drawn at all, so a filter that
    /// hid every row looked like a broken sampler.
    #[test]
    fn the_filter_prompt_is_drawn_on_the_table_header() {
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]);
        app.viewport = 10;
        app.handle_key(Key::Char('\\'));
        app.handle_key(Key::Char('b'));
        app.handle_key(Key::Char('e'));

        let screen = render_to_string(&mut app, 100, 20);
        assert!(
            screen.contains("Filter: be"),
            "the prompt and its text must be on screen:\n{screen}"
        );
    }

    #[test]
    fn the_search_prompt_is_drawn() {
        let mut app = app_with(vec![row(1, "alpha")]);
        app.viewport = 10;
        app.handle_key(Key::Char('/'));
        app.handle_key(Key::Char('a'));
        app.handle_key(Key::Char('l'));

        let screen = render_to_string(&mut app, 100, 20);
        assert!(screen.contains("Search: al"), "got:\n{screen}");
    }

    #[test]
    fn no_prompt_is_drawn_when_the_prompt_is_closed() {
        let mut app = app_with(vec![row(1, "alpha")]);
        app.viewport = 10;
        let screen = render_to_string(&mut app, 100, 20);
        assert!(!screen.contains("Search:"), "got:\n{screen}");
        assert!(!screen.contains("Filter:"), "got:\n{screen}");
    }

    /// The prompt must not leak into the `htop` layout either.
    #[test]
    fn the_prompt_is_drawn_in_both_layouts() {
        for layout in [LayoutKind::Panels, LayoutKind::Htop] {
            let mut app = app_with(vec![row(1, "alpha")]);
            app.layout = layout;
            app.viewport = 10;
            app.handle_key(Key::Char('\\'));
            app.handle_key(Key::Char('x'));
            let screen = render_to_string(&mut app, 120, 24);
            assert!(
                screen.contains("Filter: x"),
                "prompt missing in {layout:?}:\n{screen}"
            );
        }
    }

    /// The new meters must be offerable and must render in a real header.
    #[test]
    fn network_and_disk_meters_can_be_added_to_the_header() {
        let mut config = Config::default();
        config
            .meters_right
            .push(gander_config::MeterConfig::new("NetworkIO", "text"));
        config
            .meters_right
            .push(gander_config::MeterConfig::new("DiskIO", "text"));

        let mut app = App::new(config);
        let snapshot = SystemSnapshot {
            cpu: vec![gander_core::system::CpuTimes::default(); 5],
            cpu_delta: vec![gander_core::system::CpuTimes::default(); 5],
            net_rate: gander_core::system::Rate {
                inbound: 1024.0 * 1024.0,
                outbound: 2048.0,
            },
            ..Default::default()
        };
        app.apply_sample(snapshot, vec![row(1, "alpha")]);

        let names: Vec<&str> = app.meters.iter().map(|m| m.name()).collect();
        assert!(names.contains(&"NetworkIO"), "got {names:?}");
        assert!(names.contains(&"DiskIO"), "got {names:?}");

        // And the whole frame renders without panicking.
        app.layout = LayoutKind::Htop;
        let screen = render_to_string(&mut app, 120, 24);
        assert!(screen.contains("Net"), "got:\n{screen}");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod container_column_tests {
    //! The `CGROUP` and `CONTAINER` columns, which M2 added.

    use super::*;
    use gander_config::Config;
    use gander_core::row::Row;
    use gander_core::table::Sort;

    fn row_with_container(pid: u32, runtime: &str, id: &str, cgroup: &str) -> Row {
        let mut r = Row::default_for_test(pid);
        r.comm.try_push_str("proc").unwrap();
        r.cgroup = Some(cgroup.into());
        r.container = Some(id.into());
        r.container_runtime = Some(runtime.into());
        r
    }

    fn render(r: &Row, field: Field) -> String {
        render_with(r, field, &SystemSnapshot::default())
    }

    fn render_with(r: &Row, field: Field, snap: &SystemSnapshot) -> String {
        let mut users = gander_core::users::Users::new();
        render_field(r, field, snap, &mut users)
    }

    #[test]
    fn cgroup_renders_the_path() {
        let r = row_with_container(1, "docker", "abc123", "/system.slice/docker-abc123.scope");
        assert_eq!(
            render(&r, Field::Cgroup),
            "/system.slice/docker-abc123.scope"
        );
    }

    #[test]
    fn container_renders_runtime_and_a_short_id() {
        let r = row_with_container(
            1,
            "docker",
            "1f2e3d4c5b6a79880a1b2c3d4e5f6071",
            "/system.slice/docker-1f2e.scope",
        );
        assert_eq!(render(&r, Field::Container), "docker:1f2e3d4c5b6a");
    }

    #[test]
    fn a_host_process_renders_a_dash_not_an_empty_cell() {
        let mut r = Row::default_for_test(1);
        r.comm.try_push_str("init").unwrap();
        assert_eq!(render(&r, Field::Cgroup), "-");
        assert_eq!(render(&r, Field::Container), "-");
    }

    /// A container whose cgroup namespace hid the path has no id to show.
    /// Printing an invented one would look like an identifier while telling the
    /// reader nothing.
    #[test]
    fn an_unidentified_container_says_so() {
        let r = row_with_container(1, "container", "?", "/");
        assert_eq!(render(&r, Field::Container), "container:?");
    }

    /// Sorting by a text column must sort by that text, not fall through to pid.
    ///
    /// The `_` arm of `sort_order` is the pid comparator, so a new field with no
    /// arm silently sorts by pid — which looks like a sort that does nothing on an
    /// already pid-sorted list.
    #[test]
    fn sorting_by_container_groups_by_runtime_then_id() {
        let rows = vec![
            row_with_container(3, "kubepods", "pod-b", "/kubepods/x"),
            row_with_container(1, "docker", "bbb", "/docker/bbb"),
            row_with_container(2, "docker", "aaa", "/docker/aaa"),
        ];
        let mut order: Vec<usize> = (0..rows.len()).collect();
        table::sort_order(
            &rows,
            &mut order,
            Sort {
                field: Field::Container,
                dir: Dir::Asc,
            },
        );
        let pids: Vec<u32> = order.iter().map(|&i| rows[i].pid).collect();
        assert_eq!(pids, vec![2, 1, 3], "docker aaa, docker bbb, then kubepods");
    }

    #[test]
    fn sorting_by_cgroup_sorts_the_paths() {
        let rows = vec![
            row_with_container(1, "docker", "x", "/user.slice/z.scope"),
            row_with_container(2, "docker", "y", "/system.slice/a.scope"),
        ];
        let mut order: Vec<usize> = (0..rows.len()).collect();
        table::sort_order(
            &rows,
            &mut order,
            Sort {
                field: Field::Cgroup,
                dir: Dir::Asc,
            },
        );
        let pids: Vec<u32> = order.iter().map(|&i| rows[i].pid).collect();
        assert_eq!(pids, vec![2, 1], "/system.slice sorts before /user.slice");
    }

    /// Both columns must be offerable in the setup screen, or they cannot be
    /// selected at all.
    #[test]
    fn both_columns_are_selectable() {
        let names: Vec<&str> = Field::all().map(|f| f.name()).collect();
        assert!(names.contains(&"CGROUP"), "got {names:?}");
        assert!(names.contains(&"CONTAINER"), "got {names:?}");
        assert_eq!(Field::from_name("CGROUP"), Some(Field::Cgroup));
        assert_eq!(Field::from_name("CONTAINER"), Some(Field::Container));
    }

    /// A configured tab using the new columns must survive a round trip through
    /// the config, which resolves names back to `Field`s.
    /// A delay column that was not read renders `-`, never `0.0%`.
    ///
    /// This is the common case in practice: `TASKSTATS` needs `CAP_NET_ADMIN`, so
    /// an ordinary user's `gander` gets `EPERM` and every row is unread. `0.0%`
    /// there would claim the whole table never waits on I/O, which is the exact
    /// condition the column exists to reveal.
    #[cfg(target_os = "linux")]
    #[test]
    fn unread_delay_columns_render_a_dash() {
        let row = Row::default_for_test(1);
        for field in [
            Field::CpuDelayPercent,
            Field::IoDelayPercent,
            Field::SwapDelayPercent,
        ] {
            assert_eq!(render(&row, field), "-", "{field:?}");
        }
    }

    /// A measured zero is a measurement and renders as a number.
    #[cfg(target_os = "linux")]
    #[test]
    fn measured_zero_delay_renders_as_zero() {
        let mut row = Row::default_for_test(1);
        row.cpu_delay_percent = Some(0.0);
        row.io_delay_percent = Some(12.5);
        row.swap_delay_percent = Some(100.0);
        assert_eq!(render(&row, Field::CpuDelayPercent), "0.0");
        assert_eq!(render(&row, Field::IoDelayPercent), "12.5");
        assert_eq!(render(&row, Field::SwapDelayPercent), "100.0");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn unread_delay_ranks_after_measured_zero_in_both_directions() {
        use gander_core::table::{sort_order, Dir, Sort};

        let mut rows = [1, 2, 3].map(Row::default_for_test);
        rows[1].io_delay_percent = Some(0.0);
        rows[2].io_delay_percent = Some(5.0);
        let field = Field::IoDelayPercent;
        for (dir, expected) in [
            (Dir::Asc, ["0.0", "5.0", "-"]),
            (Dir::Desc, ["5.0", "0.0", "-"]),
        ] {
            let mut order = [0, 1, 2];
            sort_order(&rows, &mut order, Sort { field, dir });
            assert_eq!(order.map(|i| render(&rows[i], field)), expected);
        }
    }

    #[test]
    fn the_columns_round_trip_through_the_config() {
        let mut config = Config::default();
        config.tabs[0].columns = vec!["PID".into(), "CONTAINER".into(), "CGROUP".into()];
        let fields = config.tabs[0].fields();
        assert_eq!(fields, vec![Field::Pid, Field::Container, Field::Cgroup]);
    }

    #[test]
    fn the_columns_render_in_a_real_table() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut config = Config::default();
        config.tabs[0].columns = vec!["PID".into(), "CONTAINER".into(), "COMM".into()];
        let mut app = App::new(config);
        app.layout = LayoutKind::Htop;
        app.apply_sample(
            SystemSnapshot::default(),
            vec![row_with_container(
                42,
                "docker",
                "1f2e3d4c5b6a7988",
                "/system.slice/docker-1f2e.scope",
            )],
        );

        let backend = TestBackend::new(100, 20);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let buf = terminal.backend().buffer().clone();
        let mut screen = String::new();
        for y in 0..20 {
            for x in 0..100 {
                screen.push_str(buf[(x, y)].symbol());
            }
            screen.push('\n');
        }
        assert!(screen.contains("CONTAINER"), "header missing:\n{screen}");
        assert!(
            screen.contains("docker:1f2e3d4c5b6a"),
            "value missing:\n{screen}"
        );
    }
}

#[cfg(test)]
mod m2_tests {
    //! Bulk renice, base-name highlighting, and the `O` container toggle.

    use super::*;
    use gander_config::Config;
    use gander_core::row::Row;

    fn app_with(rows: Vec<Row>) -> App {
        let mut app = App::new(Config::default());
        app.apply_sample(SystemSnapshot::default(), rows);
        app
    }

    fn row(pid: u32, comm: &str) -> Row {
        let mut r = Row::default_for_test(pid);
        r.comm.try_push_str(comm).unwrap();
        r
    }

    fn render_to_string(app: &mut App, width: u16, height: u16) -> String {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..height {
            for x in 0..width {
                out.push_str(buffer[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    /// `F7`/`F8` must honour the tagged set, like `F9` already did.
    ///
    /// They used to renice only the row under the cursor, so tagging five
    /// processes and pressing `F8` reniced one of them — silently. That is worse
    /// than not supporting bulk renice at all, because `F9` right next to it does
    /// honour tags.
    #[test]
    fn renice_targets_the_tagged_set() {
        let mut app = app_with(vec![row(1, "a"), row(2, "b"), row(3, "c")]);

        // Tag two rows.
        app.handle_key(Key::Char(' '));
        app.handle_key(Key::Down);
        app.handle_key(Key::Char(' '));
        assert_eq!(app.tags.len(), 2);

        // Building the target list is what the fix changed; the actual syscall is
        // not exercised here (renicing another process's test fixture would be
        // rude and needs privileges).
        let targets = app.process_targets();
        assert_eq!(
            targets.iter().map(|t| t.pid).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    /// With nothing tagged, the action still applies to the selection.
    #[test]
    fn renice_with_no_tags_targets_the_selection() {
        let mut app = app_with(vec![row(7, "a"), row(8, "b")]);
        app.selected = 1;
        assert!(app.tags.is_empty());
        assert_eq!(app.selected_row().map(|r| r.pid), Some(8));
    }

    /// `highlight_base_name` must actually reach the screen.
    ///
    /// The config option and the setup-screen toggle both existed, but nothing in
    /// the renderer read them: the setting could be flipped and saved and had no
    /// visible effect at all.
    #[test]
    fn base_name_highlight_paints_the_exe_and_nothing_when_off() {
        let mut r = row(1, "nginx");
        r.cmdline = Some("/usr/bin/nginx -g daemon".into());
        r.exe = Some("/usr/bin/nginx".into());

        let mut config = Config {
            layout: "htop".into(),
            ..Config::default()
        };
        config.tabs[0].columns = vec!["PID".into(), "COMM".into()];

        // Capture the styles of the rendered command cells, not just the text:
        // the whole point is that the *styling* changes.
        let capture = |highlight: bool| -> (String, Vec<(String, ratatui::style::Style)>) {
            let mut config = config.clone();
            config.highlight_base_name = highlight;
            let mut app = App::new(config);
            app.apply_sample(SystemSnapshot::default(), vec![r.clone()]);
            use ratatui::backend::TestBackend;
            use ratatui::Terminal;
            let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
            terminal.draw(|f| app.draw(f)).unwrap();
            let buf = terminal.backend().buffer().clone();
            let mut text = String::new();
            let mut cells = Vec::new();
            for y in 0..12 {
                for x in 0..80 {
                    let cell = &buf[(x, y)];
                    text.push_str(cell.symbol());
                    cells.push((cell.symbol().to_string(), cell.style()));
                }
                text.push('\n');
            }
            (text, cells)
        };

        let (off_text, off_cells) = capture(false);
        let (on_text, on_cells) = capture(true);

        assert!(
            on_text.contains("nginx"),
            "the command still renders:\n{on_text}"
        );
        assert_eq!(off_text, on_text, "highlighting must not change the text");

        // The base name occupies 5 cells; with highlighting on, those cells must
        // differ in style from the same cells with it off.
        let changed = off_cells
            .iter()
            .zip(&on_cells)
            .filter(|((a_ch, a_st), (b_ch, b_st))| a_ch == b_ch && a_st != b_st)
            .count();
        assert!(
            changed >= 5,
            "expected the 5 base-name cells to be restyled, got {changed}"
        );
    }

    /// `O` toggles container visibility, and reports why on a platform without
    /// container detection instead of silently doing nothing.
    #[test]
    fn the_o_key_toggles_container_visibility() {
        let mut app = app_with(vec![row(1, "a")]);
        let before = app.table.show_containerised;

        app.handle_key(Key::Char('O'));

        if gander_core::capability::CGROUP {
            assert_ne!(app.table.show_containerised, before, "the toggle flipped");
            assert_eq!(
                app.config.show_containerised, app.table.show_containerised,
                "and the config follows, so it is saved on exit"
            );
            let status = app.status.clone().unwrap_or_default();
            assert!(status.contains("containerised"), "got {status:?}");
        } else {
            // macOS: no container detection, so the key must explain itself.
            assert_eq!(app.table.show_containerised, before, "nothing changed");
            let status = app.status.clone().unwrap_or_default();
            assert!(status.contains("Linux-only"), "got {status:?}");
        }
    }

    /// The status line must actually reach the screen.
    ///
    /// `App::status` was written by a dozen actions and drawn by none of them, so
    /// every message — renice results, kill failures, the reason `O` does nothing
    /// on macOS — was invisible. The existing tests passed because they read the
    /// field rather than the screen, which is exactly the gap this closes.
    #[test]
    fn the_status_line_is_drawn_on_the_function_bar() {
        let mut app = app_with(vec![row(1, "alpha")]);
        app.viewport = 10;
        app.status = Some("killed 42".to_string());

        let screen = render_to_string(&mut app, 120, 20);
        assert!(screen.contains("killed 42"), "status not drawn:\n{screen}");
    }

    /// A message describes the last action, so the next action that has nothing
    /// to say must not leave the old one on screen.
    #[test]
    fn a_stale_status_is_cleared_by_the_next_key() {
        let mut app = app_with(vec![row(1, "alpha"), row(2, "beta")]);
        app.viewport = 10;
        app.status = Some("something happened".into());

        app.handle_key(Key::Down);
        assert_eq!(app.status, None, "moving the selection clears the message");

        let screen = render_to_string(&mut app, 120, 20);
        assert!(
            !screen.contains("something happened"),
            "the old message is still on screen:\n{screen}"
        );
    }

    #[test]
    fn the_container_toggle_is_persisted_through_the_config() {
        let config = Config {
            show_containerised: false,
            ..Config::default()
        };
        let app = App::new(config);
        assert!(
            !app.table.show_containerised,
            "a config that hides containers must be honoured at startup"
        );
    }
}

#[cfg(all(test, target_os = "linux"))]
mod m3_column_tests {
    //! The M3 columns: the PSS family and the GPU pair.
    //!
    //! What is being pinned here is not the formatting but the *gating*: the two
    //! expensive reads (`smaps_rollup`, `fdinfo`) are only paid for when a column
    //! that needs them is on screen, and a column that was never read renders a
    //! dash rather than a zero.

    use super::*;
    use gander_config::Config;
    use gander_core::row::Row;
    use gander_core::system::SystemSnapshot;

    fn render(r: &Row, field: Field) -> String {
        render_with(r, field, &SystemSnapshot::default())
    }

    fn render_with(r: &Row, field: Field, snap: &SystemSnapshot) -> String {
        let mut users = gander_core::users::Users::new();
        render_field(r, field, snap, &mut users)
    }

    fn row_with_memory(pss: u64, epss: u64, private: u64, swap: u64) -> Row {
        let mut r = Row::default_for_test(1);
        r.comm.try_push_str("proc").unwrap();
        r.pss = Some(pss);
        r.epss = Some(epss);
        r.private = Some(private);
        r.swap_bytes = Some(swap);
        r
    }

    #[test]
    fn the_pss_family_renders_human_bytes() {
        let r = row_with_memory(1536 * 1024, 2048 * 1024, 1024 * 1024, 512 * 1024);
        assert_eq!(render(&r, Field::Pss), "1.5M");
        assert_eq!(render(&r, Field::Epss), "2.0M");
        assert_eq!(render(&r, Field::Private), "1.0M");
        assert_eq!(render(&r, Field::Swap), "512K");
    }

    /// An unread column is a dash, never `0B`: "we did not look" and "this
    /// process uses no memory" are different statements and only one is true.
    #[test]
    fn unread_memory_figures_render_a_dash() {
        let mut r = Row::default_for_test(1);
        r.comm.try_push_str("proc").unwrap();
        for field in [Field::Pss, Field::Epss, Field::Private, Field::Swap] {
            assert_eq!(render(&r, field), "-", "{}", field.name());
        }
    }

    /// A real zero is a measurement and must not be confused with an absent one.
    #[test]
    fn a_measured_zero_is_not_a_dash() {
        let r = row_with_memory(0, 0, 0, 0);
        assert_eq!(render(&r, Field::Pss), "0B");
        assert_eq!(render(&r, Field::Swap), "0B");
    }

    #[test]
    fn gpu_renders_a_percentage_and_a_duration() {
        let mut r = Row::default_for_test(1);
        r.comm.try_push_str("game").unwrap();
        r.gpu_percent = Some(42.5);
        r.gpu_ns = Some(3_600 * 1_000_000_000);
        assert_eq!(render(&r, Field::GpuPercent), "42.5");
        assert_eq!(render(&r, Field::GpuTime), "1:00:00");
    }

    #[test]
    fn a_process_with_no_drm_descriptor_renders_a_dash() {
        let mut r = Row::default_for_test(1);
        r.comm.try_push_str("ls").unwrap();
        assert_eq!(render(&r, Field::GpuPercent), "-");
        assert_eq!(render(&r, Field::GpuTime), "-");
    }

    /// The gate itself: a default column set must not ask for either expensive
    /// read, and selecting one column must switch on exactly its own read.
    #[test]
    fn expensive_reads_are_only_requested_when_a_column_needs_them() {
        let mut app = App::new(Config::default());
        let opts = app.scan_options();
        assert!(!opts.smaps, "the default columns need no smaps_rollup");
        assert!(!opts.gpu, "the default columns need no fdinfo");

        app.config.tabs[0].columns = vec!["PID".into(), "M_PSS".into(), "COMM".into()];
        let opts = app.scan_options();
        assert!(opts.smaps, "M_PSS needs smaps_rollup");
        assert!(!opts.gpu, "and nothing else");

        app.config.tabs[0].columns = vec!["PID".into(), "GPU%".into(), "COMM".into()];
        let opts = app.scan_options();
        assert!(opts.gpu, "GPU% needs fdinfo");
        assert!(!opts.smaps, "and nothing else");

        // Threads are independent of both.
        app.table.show_userland_threads = true;
        let opts = app.scan_options();
        assert!(opts.threads);
        assert!(opts.gpu);
        assert!(!opts.smaps);
    }

    /// Delay accounting is the third expensive read, gated the same way.
    #[cfg(target_os = "linux")]
    #[test]
    fn scan_options_gate_delayacct() {
        let mut app = App::new(Config::default());
        assert!(
            !app.scan_options().delayacct,
            "the default columns need no TASKSTATS query"
        );

        for column in ["CPUD%", "IOD%", "SWPD%"] {
            app.config.tabs[0].columns = vec!["PID".into(), column.into(), "COMM".into()];
            let opts = app.scan_options();
            assert!(opts.delayacct, "{column} needs a TASKSTATS query");
            assert!(!opts.smaps, "{column} needs nothing else");
            assert!(!opts.gpu);
        }
    }

    /// A tab that is not active must not pay for its columns.
    #[test]
    fn an_inactive_tabs_expensive_column_costs_nothing() {
        let mut config = Config::default();
        config.tabs[0].columns = vec!["PID".into(), "COMM".into()];
        config.tabs.push(gander_config::TabConfig {
            name: "Mem".into(),
            columns: vec!["PID".into(), "M_EPSS".into(), "COMM".into()],
            ..config.tabs[0].clone()
        });
        config.active_tab = 0;

        let app = App::new(config);
        assert!(
            !app.scan_options().smaps,
            "the PSS column lives on a tab that is not displayed"
        );
    }

    #[test]
    fn the_columns_round_trip_through_the_config() {
        let mut config = Config::default();
        config.tabs[0].columns = vec![
            "PID".into(),
            "M_PSS".into(),
            "M_EPSS".into(),
            "M_PRIVATE".into(),
            "M_SWAP".into(),
            "GPU%".into(),
            "GPU_TIME".into(),
            "COMM".into(),
        ];
        let fields = config.tabs[0].fields();
        assert_eq!(
            fields,
            vec![
                Field::Pid,
                Field::Pss,
                Field::Epss,
                Field::Private,
                Field::Swap,
                Field::GpuPercent,
                Field::GpuTime,
                Field::Comm,
            ]
        );
    }

    #[test]
    fn the_columns_render_in_a_real_table() {
        use ratatui::backend::TestBackend;
        use ratatui::Terminal;

        let mut config = Config::default();
        config.tabs[0].columns = vec!["PID".into(), "M_PSS".into(), "GPU%".into(), "COMM".into()];
        let mut app = App::new(config);
        app.layout = LayoutKind::Htop;

        let mut r = Row::default_for_test(42);
        r.comm.try_push_str("proc").unwrap();
        r.pss = Some(2 * 1024 * 1024);
        r.gpu_percent = Some(12.5);

        app.apply_sample(SystemSnapshot::default(), vec![r]);

        let backend = TestBackend::new(100, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| app.draw(f)).unwrap();

        let buffer = terminal.backend().buffer();
        let text: String = buffer.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("PSS"), "column header missing:\n{text}");
        assert!(text.contains("GPU%"), "column header missing:\n{text}");
        assert!(text.contains("2.0M"), "pss value missing:\n{text}");
        assert!(text.contains("12.5"), "gpu value missing:\n{text}");
    }
}

#[cfg(test)]
mod no_silent_key_tests {
    use super::*;
    use gander_config::Config;
    use gander_core::row::Row;

    /// One app holding `n` rows, sampled once so `selected_row` resolves.
    fn app_with_n_rows(n: u32) -> App {
        let rows: Vec<Row> = (1..=n)
            .map(|pid| {
                let mut r = Row::default_for_test(pid);
                r.comm.try_push_str("proc").unwrap();
                r.cmdline = Some(format!("proc {pid}").into());
                r.exe = Some("/bin/proc".into());
                r
            })
            .collect();
        let mut app = App::new(Config::default());
        app.apply_sample(gander_core::system::SystemSnapshot::default(), rows);
        app
    }

    /// `s` used to have no handler at all.
    ///
    /// Both `docs/KEYS.md` and `docs/DESIGN.md` advertised it, and `handle_list_key`
    /// did not match it, so pressing it did nothing — no screen, no status line, no
    /// error. `Z` and `b` had explanation screens precisely to avoid that, which is
    /// what made the omission easy to miss.
    #[test]
    fn s_opens_an_explanation_instead_of_nothing() {
        let mut app = app_with_n_rows(1);
        app.handle_key(Key::Char('s'));
        match &app.screen {
            Screen::Info { title, lines, .. } => {
                assert!(title.to_lowercase().contains("trace"), "got {title}");
                let text = lines.join("\n");
                assert!(
                    text.contains("strace"),
                    "the screen must name the tool it is about:\n{text}"
                );
                // A bare "not implemented" is the message that teaches nothing;
                // the screen has to say what the work is and what to do instead.
                assert!(
                    text.contains("terminal") && text.contains("-p "),
                    "the screen must explain the obstacle and the workaround:\n{text}"
                );
            }
            other => panic!("expected an info screen, got {other:?}"),
        }
    }

    /// A key with no handler is invisible; this asserts the ones the help screen
    /// advertises actually do something.
    #[test]
    fn every_advertised_info_key_opens_a_screen() {
        for (key, want) in [
            (Key::Char('e'), "environment"),
            (Key::Char('w'), "command"),
            (Key::Char('l'), "file"),
            (Key::Char('x'), "lock"),
            (Key::Char('Z'), "security"),
            (Key::Char('b'), "backtrace"),
            (Key::Char('s'), "trace"),
        ] {
            let mut app = app_with_n_rows(1);
            app.handle_key(key);
            match &app.screen {
                Screen::Info { title, .. } => assert!(
                    title.to_lowercase().contains(want),
                    "{key:?} opened {title:?}, expected something about {want}"
                ),
                other => panic!("{key:?} opened {other:?}, expected an info screen"),
            }
        }
    }

    /// `s` must name the obstacle *and* the fix. "Not implemented yet" alone
    /// teaches a reader nothing, and a generic "ptrace permission may be needed"
    /// is the reason people conclude the tool is broken: on the common
    /// `ptrace_scope=1` the attach fails for every pid on the machine.
    #[test]
    fn the_trace_panel_names_the_obstacle_and_the_command() {
        let mut app = app_with_n_rows(1);
        app.handle_key(Key::Char('s'));
        let Screen::Info { lines, .. } = &app.screen else {
            panic!("s did not open a screen");
        };
        let text = lines.join("\n");

        // The obstacle: why this is not a pane.
        assert!(
            text.contains("terminal handover") && text.contains("alternate screen"),
            "the panel must explain why tracing cannot be a pane: {text}"
        );
        // The workaround, with the selected pid substituted.
        assert!(
            text.contains("strace -p"),
            "the command must be printed: {text}"
        );

        // The permission section must be specific on every platform, not just
        // present: either the actual scope value or the platform's own reason.
        #[cfg(target_os = "linux")]
        assert!(
            text.contains("ptrace_scope"),
            "Linux must report the yama scope, read from the kernel: {text}"
        );
        #[cfg(target_os = "macos")]
        assert!(text.contains("SIP"), "macOS must name SIP: {text}");
        #[cfg(target_os = "freebsd")]
        assert!(text.contains("truss"), "FreeBSD must name truss: {text}");
    }

    /// The note is generated, so it must never come back empty — an empty vector
    /// would leave the panel with no permission section at all.
    #[test]
    fn the_ptrace_note_always_says_something() {
        let note = ptrace_scope_note().join("\n");
        assert!(note.contains("ptrace"), "got: {note}");
        assert!(note.len() > 40, "too short to be useful: {note}");
    }
}

#[cfg(test)]
mod newly_reachable_column_tests {
    use super::*;
    use gander_core::row::Row;
    use gander_core::system::SystemSnapshot;

    fn render(r: &Row, field: Field) -> String {
        render_with(r, field, &SystemSnapshot::default())
    }

    fn render_with(r: &Row, field: Field, snap: &SystemSnapshot) -> String {
        let mut users = gander_core::users::Users::new();
        render_field(r, field, snap, &mut users)
    }

    fn row(pid: u32) -> Row {
        let mut r = Row::default_for_test(pid);
        r.comm.try_push_str("nginx").unwrap();
        r.cmdline = Some("nginx -g daemon off;".into());
        r.exe = Some("/usr/sbin/nginx".into());
        r
    }

    /// Rendering the raw integer would print `34816` for `/dev/pts/0`, which is not
    /// a terminal name anyone recognises. What the integer *means* differs per
    /// platform — Linux encodes a `dev_t`, macOS already has one — so the names
    /// differ too, but no platform may print a bare number for a real terminal.
    #[test]
    fn tty_renders_a_name_not_a_raw_number() {
        // No controlling terminal on either platform: `ps` prints `?`.
        let mut r = row(1);
        r.tty_nr = 0;
        assert_eq!(render(&r, Field::Tty), "?");

        #[cfg(target_os = "linux")]
        {
            // `pts/0` is major 136, minor 0 → (136 << 8) | 0 = 34816.
            r.tty_nr = 136 << 8;
            assert_eq!(render(&r, Field::Tty), "pts/0");

            // `pts/12`: minor 12.
            r.tty_nr = (136 << 8) | 12;
            assert_eq!(render(&r, Field::Tty), "pts/12");

            // `tty1` on the console: major 4, minor 1.
            r.tty_nr = (4 << 8) | 1;
            assert_eq!(render(&r, Field::Tty), "tty1");

            // An unknown major renders `major:minor` rather than a made-up path.
            r.tty_nr = (200 << 8) | 3;
            assert_eq!(render(&r, Field::Tty), "200:3");
        }

        #[cfg(target_os = "macos")]
        {
            // `devname(3)` answers from the live `/dev` table, so a machine with
            // no open ttys — every CI runner — has no name to give and correctly
            // falls back to the raw number. Asserting the literal `ttys000`
            // therefore asserted a property of the *machine*: it passed on a
            // developer's Mac with 22 ttys and failed on GitHub's runners, which
            // is where this test was found to be wrong rather than the code.
            //
            // The contract is narrower and testable anywhere: when the OS knows
            // a name, that is what is shown (never the number); when it does
            // not, the number is shown in hex. Both arms are checked against
            // `devname` itself, so the test agrees with the platform whatever
            // the platform's table contains.
            for dev in [0x1000_0000i64, 0x1000_0002] {
                r.tty_nr = dev;
                let shown = render(&r, Field::Tty);

                // SAFETY: `devname` reads a static table; the result is NULL or
                // a NUL-terminated string owned by libc.
                let ptr = unsafe { libc::devname(dev as libc::dev_t, libc::S_IFCHR) };
                let named = if ptr.is_null() {
                    None
                } else {
                    // SAFETY: non-null means NUL-terminated.
                    let s = unsafe { std::ffi::CStr::from_ptr(ptr) };
                    (!s.to_bytes().is_empty()).then(|| s.to_string_lossy().into_owned())
                };

                match named {
                    Some(name) => assert_eq!(shown, name, "devname knows this device"),
                    None => assert_eq!(
                        shown,
                        format!("{dev:#x}"),
                        "no name from the OS means the raw number, not a guess"
                    ),
                }
            }

            // A device the OS certainly has no name for must not borrow one.
            r.tty_nr = 0x7fff_ff00;
            assert_eq!(render(&r, Field::Tty), "0x7fffff00");
        }
    }

    /// `-1` is the kernel's "no foreground job", not a process group. Printing it
    /// as a number would look like a real group id.
    #[test]
    fn tpgid_renders_a_dash_for_no_foreground_job() {
        let mut r = row(1);
        r.tpgid = -1;
        assert_eq!(render(&r, Field::Tpgid), "-");

        r.tpgid = 4242;
        assert_eq!(render(&r, Field::Tpgid), "4242");
    }

    /// `0` is the "unknown session" sentinel, which `getsid` returns for another
    /// user's process. A session id of zero does not exist.
    #[test]
    fn session_renders_a_dash_when_unknown() {
        let mut r = row(1);
        r.session = 0;
        assert_eq!(render(&r, Field::Session), "-");

        r.session = 1234;
        assert_eq!(render(&r, Field::Session), "1234");
    }

    /// The three path/name columns have to distinguish "path known" from "not
    /// read", the same rule the PSS family follows.
    #[test]
    fn identity_columns_show_a_dash_when_unreadable() {
        let mut r = row(1);
        r.exe = None;
        r.cwd = None;
        assert_eq!(render(&r, Field::ProcExe), "-");
        assert_eq!(render(&r, Field::Cwd), "-");

        r.exe = Some("/usr/sbin/nginx".into());
        r.cwd = Some("/etc/nginx".into());
        assert_eq!(render(&r, Field::ProcExe), "/usr/sbin/nginx");
        assert_eq!(render(&r, Field::Cwd), "/etc/nginx");

        // PROC_COMM is the kernel's short name, which is always present.
        assert_eq!(render(&r, Field::ProcComm), "nginx");
    }

    /// The rendered form is `YYYY-MM-DD HH:MM:SS` in **local** time, so it agrees
    /// with the `Clock` in the header rather than silently being UTC.
    ///
    /// `starttime` means different things per platform, which is why the expected
    /// value is derived per platform rather than shared.
    #[test]
    fn starttime_renders_a_local_timestamp() {
        let mut r = row(1);

        #[cfg(target_os = "linux")]
        {
            // Ticks since boot: 600 s at 100 Hz, on a machine up 3600 s.
            let snap = SystemSnapshot {
                clk_tck: 100,
                uptime: 3600,
                ..Default::default()
            };
            r.starttime = 60_000;
            let text = super::started_at(&r, &snap);
            assert_eq!(text.len(), 19, "YYYY-MM-DD HH:MM:SS, got {text:?}");
            let expected = super::local_datetime(super::now_unix_secs() as i64 - 3000);
            assert_eq!(text, expected);
        }

        #[cfg(any(target_os = "macos", target_os = "freebsd"))]
        {
            // Epoch microseconds — already absolute, no boot-time shift applies.
            let at = 1_700_000_000i64;
            r.starttime = (at as u64) * 1_000_000;
            let text = super::started_at(&r, &SystemSnapshot::default());
            assert_eq!(text, super::local_datetime(at));
            assert_ne!(
                text,
                super::local_datetime(at + 3600),
                "the boot time must not be added a second time"
            );
        }
    }

    /// A start time that cannot be resolved must not print a date before the epoch.
    #[test]
    fn starttime_does_not_invent_a_date() {
        let mut r = row(1);

        #[cfg(target_os = "linux")]
        {
            let snap = SystemSnapshot {
                clk_tck: 0,
                ..Default::default()
            };
            r.starttime = 12_345;
            assert_eq!(render_with(&r, Field::StartTime, &snap), "-");
        }

        #[cfg(any(target_os = "macos", target_os = "freebsd"))]
        {
            // A process row whose `starttime` was never filled in.
            r.starttime = 0;
            assert_eq!(
                render_with(&r, Field::StartTime, &SystemSnapshot::default()),
                "-"
            );
        }
    }

    #[test]
    fn sched_policy_is_named_not_numeric() {
        let mut r = row(1);
        r.sched_policy = 0;
        assert_eq!(render(&r, Field::SchedPolicy), "other");
        r.sched_policy = 1;
        assert_eq!(render(&r, Field::SchedPolicy), "fifo");
        r.sched_policy = 2;
        assert_eq!(render(&r, Field::SchedPolicy), "rr");
        r.sched_policy = 3;
        assert_eq!(render(&r, Field::SchedPolicy), "batch");
        r.sched_policy = 5;
        assert_eq!(render(&r, Field::SchedPolicy), "idle");
        r.sched_policy = 6;
        assert_eq!(render(&r, Field::SchedPolicy), "deadline");
        r.sched_policy = 200;
        assert_eq!(render(&r, Field::SchedPolicy), "?");
    }

    #[test]
    fn missing_scheduling_fields_are_independent_of_observed_zero() {
        use gander_core::metrics::{Availability, Metric};

        let mut r = row(1);
        assert_eq!(render(&r, Field::Processor), "0");
        assert_eq!(render(&r, Field::SchedPolicy), "other");
        r.availability
            .set(Metric::Processor, Availability::ReadError);
        assert_eq!(render(&r, Field::Processor), "-");
        assert_eq!(render(&r, Field::SchedPolicy), "other");
        r.availability
            .set(Metric::SchedPolicy, Availability::ReadError);
        assert_eq!(render(&r, Field::SchedPolicy), "-");
    }
}
