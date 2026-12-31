use super::*;

fn row(pid: u32, starttime: u64, cpu: f32) -> Row {
    let mut row = Row::default_for_test(pid);
    row.starttime = starttime;
    row.percent_cpu = cpu;
    row
}

fn app(rows: Vec<Row>) -> App {
    let mut app = App::new(Config::default());
    app.apply_sample(SystemSnapshot::default(), rows);
    app
}

#[test]
fn selection_follows_identity_when_cpu_order_changes() {
    let mut app = app(vec![row(7, 10, 90.0), row(8, 20, 10.0)]);
    app.table.sort = table::Sort {
        field: Field::PercentCpu,
        dir: Dir::Desc,
    };
    app.reorder();
    app.selected = 1;
    app.apply_sample(
        SystemSnapshot::default(),
        vec![row(7, 10, 5.0), row(8, 20, 95.0)],
    );
    assert_eq!(app.selected_row().unwrap().pid, 8);
    assert_eq!(app.selected, 0);
}

#[test]
fn selection_distinguishes_threads_sharing_a_pid() {
    let mut first = row(7, 10, 90.0);
    first.is_thread = true;
    first.thread_id = Some(100);
    let mut second = first.clone();
    second.thread_id = Some(200);
    let mut app = App::new(Config {
        show_userland_threads: true,
        ..Default::default()
    });
    app.apply_sample(
        SystemSnapshot::default(),
        vec![first.clone(), second.clone()],
    );
    app.selected = 1;
    app.apply_sample(SystemSnapshot::default(), vec![second, first]);
    assert_eq!(app.selected_row().unwrap().thread_id, Some(200));
}

#[test]
fn shared_pid_thread_selection_survives_reordering_until_its_owner_folds() {
    let parent = row(9, 90, 0.0);
    let mut owner = row(10, 100, 0.0);
    owner.ppid = parent.pid;
    let target = ProcessTarget::from(&owner);
    let mut first = row(10, 100, 90.0);
    first.is_thread = true;
    first.thread_id = Some(101);
    first.ppid = 10;
    first.comm.try_push_str("worker-a").unwrap();
    let mut second = row(10, 100, 10.0);
    second.is_thread = true;
    second.thread_id = Some(102);
    second.ppid = 10;
    second.comm.try_push_str("worker-b").unwrap();
    let other = row(20, 200, 0.0);
    let mut app = App::new(Config {
        show_userland_threads: true,
        ..Default::default()
    });
    app.apply_sample(
        SystemSnapshot::default(),
        vec![
            parent.clone(),
            owner.clone(),
            first.clone(),
            second.clone(),
            other.clone(),
        ],
    );
    app.handle_key(Key::Down);
    assert_eq!(app.selected_row().unwrap().thread_id, Some(102));

    first.percent_cpu = 10.0;
    second.percent_cpu = 90.0;
    app.apply_sample(
        SystemSnapshot::default(),
        vec![parent, owner, second, first, other],
    );
    assert_eq!(app.selected, 0);
    assert_eq!(app.selected_row().unwrap().thread_id, Some(102));
    for key in [
        Key::Char('c'),
        Key::Char('I'),
        Key::Tab,
        Key::F(4),
        Key::Char('b'),
    ] {
        app.handle_key(key);
        assert_eq!(app.selected_row().unwrap().thread_id, Some(102), "{key:?}");
    }
    assert_eq!(app.table.visible(), 1);
    assert_eq!(app.tags, [target].into_iter().collect());
    app.handle_key(Key::Esc);
    app.handle_key(Key::Char('t'));
    assert_eq!(app.selected_row().unwrap().thread_id, Some(102));

    app.collapsed.insert((10, 100));
    app.reorder();
    assert_eq!(app.selected_row().unwrap().identity(), 10);
    assert!(!app.selected_row().unwrap().is_thread);
    app.handle_key(Key::Char('+'));
    app.jump_to_match("worker-b");
    assert_eq!(app.selected_row().unwrap().thread_id, Some(102));
    app.handle_key(Key::Char('*'));
    assert_eq!(app.selected_row().unwrap().identity(), 9);
}

#[test]
fn subtree_tags_expire_on_pid_reuse_without_retargeting_the_signal_picker() {
    let parent = row(10, 100, 90.0);
    let mut child = row(11, 110, 10.0);
    child.ppid = 10;
    let original = [ProcessTarget::from(&parent), ProcessTarget::from(&child)];
    let mut app = app(vec![parent.clone(), child.clone()]);
    app.handle_key(Key::Char('c'));
    app.handle_key(Key::F(9));
    assert_eq!(app.action_targets, original);

    child.starttime += 1;
    child.percent_cpu = 95.0;
    app.apply_sample(SystemSnapshot::default(), vec![child, parent]);
    assert_eq!(app.tags, [original[0]].into_iter().collect());
    assert!(matches!(app.screen, Screen::SignalPicker { .. }));
    assert_eq!(app.action_targets, original);
}

#[test]
fn tags_expire_when_process_exits_or_pid_is_reused() {
    let mut app = app(vec![row(7, 10, 0.0), row(8, 20, 0.0)]);
    app.toggle_tag();
    app.selected = 1;
    app.toggle_tag();
    app.apply_sample(
        SystemSnapshot::default(),
        vec![row(7, 11, 0.0), row(8, 20, 0.0)],
    );
    assert_eq!(
        app.process_targets(),
        vec![ProcessTarget {
            pid: 8,
            starttime: 20
        }]
    );
    app.apply_sample(SystemSnapshot::default(), vec![row(7, 11, 0.0)]);
    assert!(app.tags.is_empty());
}

#[test]
fn signal_picker_keeps_its_original_targets_after_selection_disappears() {
    let mut app = app(vec![row(7, 10, 0.0), row(8, 20, 0.0)]);
    app.handle_key(Key::F(9));
    app.apply_sample(SystemSnapshot::default(), vec![row(8, 20, 0.0)]);
    assert_eq!(app.selected_row().unwrap().pid, 8);
    assert_eq!(
        app.action_targets,
        vec![ProcessTarget {
            pid: 7,
            starttime: 10
        }]
    );
}

#[test]
fn bulk_signal_picker_keeps_tags_even_when_new_samples_prune_them() {
    let mut app = app(vec![row(7, 10, 0.0), row(8, 20, 0.0)]);
    app.toggle_tag();
    app.selected = 1;
    app.toggle_tag();
    app.handle_key(Key::F(9));
    app.apply_sample(SystemSnapshot::default(), vec![row(7, 11, 0.0)]);
    assert!(app.tags.is_empty());
    assert_eq!(
        app.action_targets,
        vec![
            ProcessTarget {
                pid: 7,
                starttime: 10
            },
            ProcessTarget {
                pid: 8,
                starttime: 20
            },
        ]
    );
}

#[test]
fn empty_programmatic_config_is_repaired_before_use() {
    let app = App::new(Config {
        tabs: vec![],
        active_tab: 99,
        ..Default::default()
    });
    app.config.validate().unwrap();
    assert_eq!(app.config.active_tab, 0);
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
#[test]
fn stale_target_cannot_be_signalled_reniced_or_applied_from_a_panel() {
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = Child(
        std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap(),
    );
    let target = ProcessTarget::capture(child.0.id()).unwrap();
    let mut app = app(vec![row(target.pid, target.starttime.wrapping_add(1), 0.0)]);
    app.handle_key(Key::F(9));
    app.handle_key(Key::Enter);
    assert!(app.status.as_deref().unwrap().contains("identity changed"));
    assert!(child.0.try_wait().unwrap().is_none());
    app.handle_key(Key::F(8));
    assert!(app.status.as_deref().unwrap().contains("identity changed"));
    app.handle_key(Key::Char('a'));
    assert!(app.verify_dialog_target(target.pid).is_err());
    app.handle_key(Key::Char('S'));
    assert!(app.status.as_deref().unwrap().contains("identity changed"));
    app.handle_key(Key::Esc);
    app.handle_key(Key::Char('i'));
    app.handle_key(Key::Char('S'));
    assert!(app.status.as_deref().unwrap().contains("identity changed"));
}
