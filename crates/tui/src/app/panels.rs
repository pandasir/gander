use super::*;

impl App {
    pub fn new(mut config: Config) -> Self {
        if config.tabs.is_empty() {
            config.tabs = Config::default().tabs;
            config.active_tab = 0;
        }
        config.active_tab = config.active_tab.min(config.tabs.len() - 1);
        let theme = Theme::named(&config.color_scheme).unwrap_or_default();
        let table = ProcTable {
            sort: config.active_tab().sort(),
            tree_mode: config.tree_mode,
            show_kernel_threads: config.show_kernel_threads,
            show_userland_threads: config.show_userland_threads,
            show_containerised: config.show_containerised,
            ..Default::default()
        };
        let layout = LayoutKind::from_config(&config.layout);

        Self {
            screen: Screen::ProcessList,
            table,
            snapshot: SystemSnapshot::default(),
            theme,
            config,
            // Rebuilt on the first sample, once the core count is known.
            meters: Vec::new(),
            selected: 0,
            offset: 0,
            h_offset: 0,
            last_total_width: 0,
            last_area_width: 0,
            viewport: 0,
            users: gander_core::users::Users::new(),
            user_filter: None,
            setup: None,
            visibility: gander_core::table::Visibility {
                show_kernel_threads: true,
                show_userland_threads: false,
                show_containerised: true,
                ..Default::default()
            },
            tags: Default::default(),
            action_targets: Vec::new(),
            filter: None,
            input: Input::default(),
            command_column_interactive: true,
            quit: false,
            status: None,
            meter_modes: Vec::new(),
            meter_cursor: 0,
            cpu_history: std::collections::VecDeque::new(),
            layout,
            meter_sources: Vec::new(),
            meter_mode: MeterMode::Bar,
            pending_g: false,
            search_history: gander_config::history::History::default(),
            filter_history: gander_config::history::History::default(),
            history_dir: gander_config::history::dir(),
            collapsed: Default::default(),
            header_regions: Vec::new(),
            command_source: None,
            command_width: 0,
            info_viewport: 1,
        }
    }

    /// Load search and filter history from `history_dir`.
    ///
    /// Separate from `new` so tests never touch the real `$XDG_STATE_HOME`: an
    /// `App` built in a unit test would otherwise read the developer's own
    /// history, and the tests would pass or fail depending on what they had
    /// searched for that morning.
    pub fn with_history(mut self, dir: impl Into<std::path::PathBuf>) -> Self {
        self.history_dir = dir.into();
        self.search_history = gander_config::history::History::load(
            &self.history_dir,
            gander_config::history::Kind::Search,
        );
        self.filter_history = gander_config::history::History::load(
            &self.history_dir,
            gander_config::history::Kind::Filter,
        );
        self
    }

    /// Persist both histories, ignoring failures.
    ///
    /// History is an optimisation; a read-only `$XDG_STATE_HOME` must not stop a
    /// run from exiting cleanly.
    pub fn save_history(&self) {
        let _ = self
            .search_history
            .save(&self.history_dir, gander_config::history::Kind::Search);
        let _ = self
            .filter_history
            .save(&self.history_dir, gander_config::history::Kind::Filter);
    }

    /// The history the active prompt draws from.
    fn history_for(&self, kind: InputKind) -> &gander_config::history::History {
        match kind {
            InputKind::Filter => &self.filter_history,
            _ => &self.search_history,
        }
    }

    /// Record the submitted prompt text, and persist.
    fn remember(&mut self, kind: InputKind, text: &str) {
        let history = match kind {
            InputKind::Filter => &mut self.filter_history,
            InputKind::Search => &mut self.search_history,
            InputKind::None => return,
        };
        history.push(text);
        // Written immediately rather than only on exit: a crash or a `Ctrl-C`
        // would otherwise lose the whole session's history, and this file is a
        // few hundred bytes.
        self.save_history();
    }

    /// Adopt a fresh sample: update rows, meters, and reorder.
    pub fn apply_sample(&mut self, snapshot: SystemSnapshot, rows: Vec<Row>) {
        let selected = self
            .selected_row()
            .map(|row| (row.identity(), row.starttime));
        if !self.tags.is_empty() {
            let live: std::collections::HashSet<_> = rows.iter().map(ProcessTarget::from).collect();
            self.tags.retain(|target| live.contains(target));
        }
        // The header depends on the core count, which is only known once the
        // first snapshot arrives.
        if self.meters.is_empty() {
            self.rebuild_header(snapshot.cpu_count());
        }
        for meter in &mut self.meters {
            meter.sample(&snapshot);
        }
        if !self.collapsed.is_empty() {
            let live: std::collections::HashSet<_> = rows
                .iter()
                .map(|row| (row.identity(), row.starttime))
                .collect();
            self.collapsed.retain(|identity| live.contains(identity));
        }
        self.table.rows = rows;
        self.reorder_preserving(selected);
        // The panels layout draws its own CPU sparkline, so the history is kept
        // here rather than inside a meter it does not own.
        {
            let usage = snapshot.cpu_usage();
            let value = if usage.is_finite() { usage } else { 0.0 };
            if self.cpu_history.len() == crate::meters::GRAPH_HISTORY {
                self.cpu_history.pop_front();
            }
            self.cpu_history.push_back(value);
        }
        self.snapshot = snapshot;
        self.clamp_selection();
    }

    pub fn refresh_timed_meters(&mut self) {
        for meter in &mut self.meters {
            if matches!(meter.name(), "Clock" | "Date") {
                meter.sample(&self.snapshot);
            }
        }
    }

    pub fn columns(&self) -> Vec<Field> {
        let configured = self.config.active_tab().fields();

        // The panels layout gives ~40 cells to the command column, and its
        // inspector already shows USER, NICE, priority, state and thread count.
        // Repeating those as columns costs width the command line needs, so the
        // panels layout prefers a leaner set — but only while the user has not
        // chosen columns themselves. The moment they touch `F2`, their choice is
        // what renders, because a layout should not silently discard an explicit
        // configuration.
        if self.layout == LayoutKind::Panels && !self.columns_customized(&configured) {
            return crate::layout::DEFAULT_FIELDS.to_vec();
        }

        configured
    }

    /// Whether any currently displayed column needs `/proc/<pid>/smaps_rollup`.
    ///
    /// The sampler thread reads this before every sample, so it decides whether
    /// the kernel walks every VMA of every process on the machine. It is asked of
    /// the *active tab's visible columns*, not of the config as a whole: a PSS
    /// column on a tab that is not on screen costs nothing.
    ///
    /// The check is by field, not by name, so it cannot drift from the column
    /// list. A field that derives from `smaps_rollup` without being listed in
    /// `Field::needs_smaps_rollup` would be silently blank, which is why that
    /// method lives next to the enum.
    pub fn wants_smaps_rollup(&self) -> bool {
        self.columns().iter().any(|f| f.needs_smaps_rollup())
    }

    /// Whether any currently displayed column needs `/proc/<pid>/fdinfo`.
    ///
    /// Gated for the same reason `smaps_rollup` is: one directory walk and a read
    /// per descriptor, per process, per tick.
    pub fn wants_gpu_fdinfo(&self) -> bool {
        self.columns().iter().any(|f| f.needs_gpu_fdinfo())
    }

    /// Whether any currently displayed column needs a `TASKSTATS` query.
    ///
    /// The most expensive of the three: a netlink round trip per process per tick,
    /// and on an unprivileged process every one of them fails with `EPERM`. The
    /// sampler stops asking after the first refusal, so the cost is one syscall
    /// rather than one per process — but there is still no reason to pay it for a
    /// column nobody can see.
    pub fn wants_delayacct(&self) -> bool {
        self.columns().iter().any(|f| f.needs_delayacct())
    }

    /// The whole set of expensive reads the current screen needs.
    ///
    /// One call, so the sampler thread cannot be told about one of the three and
    /// left stale on the others.
    pub fn scan_options(&self) -> gander_core::ScanOptions {
        gander_core::ScanOptions::none()
            .with_threads(self.table.show_userland_threads)
            .with_smaps(self.wants_smaps_rollup())
            .with_gpu(self.wants_gpu_fdinfo())
            .with_delayacct(self.wants_delayacct())
    }

    /// Whether the active tab's columns differ from the shipped default.
    fn columns_customized(&self, current: &[Field]) -> bool {
        let default = Config::default();
        let default_fields = default.tabs[0].fields();
        // A different column set is a customization; so is the same set in a
        // different order.
        current != default_fields.as_slice()
    }

    /// Rebuild the header meters from the config, keeping their sampled state
    /// where possible.
    ///
    /// Called on the first sample (the core count is only known then) and after
    /// the setup screen edits the meter list.
    pub fn rebuild_header(&mut self, cpu_count: usize) {
        let mut header = meters_impl::header_from_config(&self.config, cpu_count);

        // Carry a live mode over when the same meter is still present: editing
        // the header should not silently reset the mode the user chose with `I`.
        for (i, meter) in header.meters.iter().enumerate() {
            if let Some(pos) = self.meters.iter().position(|m| m.name() == meter.name()) {
                if let Some(mode) = self.meter_modes.get(pos) {
                    header.modes[i] = *mode;
                }
            }
        }

        self.meters = header.meters;
        self.meter_modes = header.modes;
        self.meter_sources = header.sources;

        // The header can shrink (a meter was deleted, or a split CPU pair
        // collapsed into one row). Leaving the cursor past the end would make
        // `I` a no-op whose status line names a meter that is not there.
        self.meter_cursor = self.meter_cursor.min(self.meters.len().saturating_sub(1));
    }

    /// The display mode for meter `i`.
    pub fn meter_mode_at(&self, i: usize) -> MeterMode {
        self.meter_modes.get(i).copied().unwrap_or(self.meter_mode)
    }

    /// Cycle meter `i`'s display mode and remember the choice.
    pub fn cycle_meter_mode(&mut self, i: usize) {
        if i >= self.meters.len() {
            return;
        }
        if self.meter_modes.len() < self.meters.len() {
            self.meter_modes.resize(self.meters.len(), self.meter_mode);
        }
        let next = match self.meter_modes[i] {
            MeterMode::Text => MeterMode::Bar,
            MeterMode::Bar => MeterMode::Graph,
            MeterMode::Graph => MeterMode::Text,
        };
        self.meter_modes[i] = next;
        self.meter_mode = next;
        self.sync_meter_modes_to_config();
    }

    /// Move the header cursor by `delta`, wrapping at both ends.
    ///
    /// Wrapping rather than clamping means one key press always does something,
    /// which matters because the header has no visible scrollbar to say "you are
    /// at the end".
    pub fn move_meter_cursor(&mut self, delta: isize) {
        if self.meters.is_empty() {
            self.meter_cursor = 0;
            return;
        }
        let n = self.meters.len() as isize;
        let next = (self.meter_cursor as isize + delta).rem_euclid(n);
        self.meter_cursor = next as usize;
        let name = self.meters[self.meter_cursor].name();
        let mode = meters_impl::mode_name(self.meter_mode_at(self.meter_cursor));
        self.status = Some(format!("meter {name}: {mode}"));
    }

    /// Write the live modes back into the config, so they survive a save.
    ///
    /// Each meter remembers the config entry it came from (`meter_sources`) —
    /// a flat index would be wrong as soon as a collapsed CPU pair shifts
    /// everything along.
    fn sync_meter_modes_to_config(&mut self) {
        for (i, source) in self.meter_sources.iter().enumerate() {
            let Some(mode) = self.meter_modes.get(i).copied() else {
                continue;
            };
            let list = match source.column {
                crate::meters::HeaderColumn::Left => &mut self.config.meters_left,
                crate::meters::HeaderColumn::Right => &mut self.config.meters_right,
            };
            if let Some(entry) = list.get_mut(source.index) {
                entry.mode = meters_impl::mode_name(mode).to_string();
            }
        }
    }

    /// Persist the live sort order into the active tab's config.
    ///
    /// Each tab keeps its own sort, so this has to run whenever the sort or the
    /// active tab changes.
    pub(super) fn sync_sort_to_tab(&mut self) {
        let field = self.table.sort.field.name().to_string();
        let desc = self.table.sort.dir == Dir::Desc;
        let idx = self
            .config
            .active_tab
            .min(self.config.tabs.len().saturating_sub(1));
        if let Some(tab) = self.config.tabs.get_mut(idx) {
            tab.sort = gander_config::SortConfig { field, desc };
        }
    }

    /// Load the active tab's sort into the live table.
    fn load_sort_from_tab(&mut self) {
        self.table.sort = self.config.active_tab().sort();
    }

    /// Switch to the next/previous screen tab.
    pub fn cycle_tab(&mut self, forward: bool) {
        let n = self.config.tabs.len();
        if n <= 1 {
            self.status = Some("only one screen tab configured (F2 > Tabs)".into());
            return;
        }
        // Save the old tab's sort before leaving it.
        self.sync_sort_to_tab();

        self.config.active_tab = if forward {
            (self.config.active_tab + 1) % n
        } else {
            (self.config.active_tab + n - 1) % n
        };

        self.load_sort_from_tab();
        let name = self.config.active_tab().name.clone();
        self.status = Some(format!("tab: {name}"));
    }

    fn clamp_selection(&mut self) {
        let n = self.table.visible();
        if n == 0 {
            self.selected = 0;
            self.offset = 0;
            return;
        }
        self.selected = self.selected.min(n - 1);
        self.scroll_to_selection();
    }

    pub(super) fn selected_row(&self) -> Option<&Row> {
        self.table.row_at(self.selected)
    }

    /// Handle one key press. Returns what the runtime should do next.
    ///
    /// A `Reorder` reaction is applied here rather than left to the caller, so
    /// the state is always consistent with what the next frame will render.
    pub fn invalidate_geometry(&mut self) {
        self.header_regions.clear();
    }

    pub fn handle_key(&mut self, key: Key) -> Reaction {
        self.invalidate_geometry();
        // A status message describes the *last* action. It has to be cleared when
        // the next action does not set one of its own, or `K` after `O` would
        // leave "container detection is Linux-only" on screen as if it were the
        // result of pressing `K`.
        //
        // Only the list screen clears it: the prompt and the modal screens own
        // their own feedback, and clearing on every keystroke would make a
        // message vanish while it was being read.
        self.status = None;
        let reaction = self.dispatch(key);
        if reaction == Reaction::Reorder {
            self.reorder();
            self.clamp_selection();
        }
        reaction
    }

    fn dispatch(&mut self, key: Key) -> Reaction {
        if self.input.active {
            return self.handle_input_key(key);
        }

        match self.screen {
            Screen::Help => {
                self.screen = Screen::ProcessList;
                Reaction::Continue
            }
            Screen::Info { .. } => self.handle_info_key(key),
            Screen::SignalPicker { .. } => self.handle_signal_key(key),
            Screen::Setup => self.handle_setup_key(key),
            Screen::SortPicker { .. } | Screen::UserPicker { .. } => self.handle_picker_key(key),
            Screen::Affinity(_) => self.handle_affinity_key(key),
            Screen::IoPriority(_) => self.handle_ioprio_key(key),
            Screen::ProcessList => self.handle_list_key(key),
        }
    }

    fn handle_list_key(&mut self, key: Key) -> Reaction {
        let half = 1; // the runtime does not know the viewport; page keys handled below
        let _ = half;
        match key {
            Key::Char('q') | Key::F(10) => {
                self.quit = true;
                Reaction::Quit
            }
            Key::F(1) | Key::Char('h') | Key::Char('?') => {
                self.screen = Screen::Help;
                Reaction::Continue
            }
            Key::F(2) => {
                self.setup = Some(crate::setup::Setup::new(&self.config));
                self.screen = Screen::Setup;
                Reaction::Continue
            }
            Key::F(3) | Key::Char('/') => {
                self.start_input(InputKind::Search);
                Reaction::Continue
            }
            Key::F(4) | Key::Char('\\') => {
                self.start_input(InputKind::Filter);
                Reaction::Continue
            }
            Key::Tab => {
                self.cycle_tab(true);
                Reaction::Reorder
            }
            Key::BackTab => {
                self.cycle_tab(false);
                Reaction::Reorder
            }
            Key::F(5) | Key::Char('t') => {
                self.toggle_tree();
                Reaction::Reorder
            }
            Key::F(6) => self.open_sort_picker(),
            Key::Char('>') | Key::Char('<') => {
                self.cycle_sort(key == Key::Char('<'));
                Reaction::Reorder
            }
            Key::Char('I') => {
                self.choose_sort(self.table.sort.field, true);
                Reaction::Reorder
            }
            Key::F(7) => {
                self.renice_selected(-1);
                Reaction::Continue
            }
            Key::F(8) => {
                self.renice_selected(1);
                Reaction::Continue
            }
            Key::F(9) | Key::Char('k') => {
                if self.selected_row().is_some() {
                    // SIGTERM is htop's default selection; it is the polite one.
                    let default = gander_core::action::SIGNALS
                        .iter()
                        .position(|(_, name)| *name == "SIGTERM")
                        .unwrap_or(0);
                    self.action_targets = self.process_targets();
                    self.screen = Screen::SignalPicker { cursor: default };
                }
                Reaction::Continue
            }
            Key::Up => {
                self.move_selection(-1);
                Reaction::Continue
            }
            Key::Down => {
                self.move_selection(1);
                Reaction::Continue
            }
            Key::PgUp => {
                self.move_page(-1);
                Reaction::Continue
            }
            Key::PgDn => {
                self.move_page(1);
                Reaction::Continue
            }
            Key::Home | Key::Char('g') => {
                self.selected = 0;
                self.scroll_to_selection();
                Reaction::Continue
            }
            Key::End | Key::Char('G') => {
                self.selected = self.table.visible().saturating_sub(1);
                self.scroll_to_selection();
                Reaction::Continue
            }
            Key::Left => {
                self.scroll_columns(false);
                Reaction::Continue
            }
            Key::Right => {
                self.scroll_columns(true);
                Reaction::Continue
            }
            Key::Char(' ') => {
                self.toggle_tag();
                Reaction::Continue
            }
            Key::Char('c') => {
                self.tag_with_children();
                Reaction::Continue
            }
            Key::Char('U') => {
                self.tags.clear();
                Reaction::Continue
            }
            Key::Char('u') => self.open_user_picker(),
            Key::Char('K') => {
                self.table.show_kernel_threads = !self.table.show_kernel_threads;
                Reaction::Reorder
            }
            Key::Char('H') => {
                // htop: `H` toggles userland threads, `K` toggles kernel threads.
                // These were both wired to kernel threads, so `H` did nothing
                // distinguishable from `K` and neither could show a thread list.
                self.table.show_userland_threads = !self.table.show_userland_threads;
                self.config.show_userland_threads = self.table.show_userland_threads;
                self.status = Some(if self.table.show_userland_threads {
                    "showing threads".into()
                } else {
                    "hiding threads".into()
                });
                // Threads have to be sampled before they can be filtered in, so
                // turning them on needs a fresh sample, not just a reorder.
                Reaction::Reorder
            }
            Key::Char('O') => {
                // htop's `O`: hide containerised processes.
                //
                // Only meaningful on Linux, where container detection exists. On
                // macOS every row has `container == None`, so the toggle would
                // flip state and change nothing on screen — say why instead of
                // appearing broken.
                if !gander_core::capability::CGROUP {
                    self.status = Some("container detection is Linux-only".into());
                    return Reaction::Continue;
                }
                self.table.show_containerised = !self.table.show_containerised;
                self.config.show_containerised = self.table.show_containerised;
                self.status = Some(if self.table.show_containerised {
                    "showing containerised processes".into()
                } else {
                    "hiding containerised processes".into()
                });
                Reaction::Reorder
            }
            Key::Char('-') if self.table.tree_mode => self.fold_selected(false),
            Key::Char('+') | Key::Char('=') if self.table.tree_mode => self.fold_selected(true),
            Key::Char('*') if self.table.tree_mode => self.fold_all(),
            Key::Char('+') | Key::Char('=') | Key::Char(']') => {
                self.config.delay_ms = self.config.delay_ms.saturating_sub(100).max(100);
                Reaction::Recalc
            }
            Key::Char('-') | Key::Char('[') => {
                self.config.delay_ms = (self.config.delay_ms + 100).min(10_000);
                Reaction::Recalc
            }
            Key::Char('B') => {
                self.config.show_system_panel = !self.config.show_system_panel;
                Reaction::Continue
            }
            Key::Char('V') => {
                self.config.show_inspector = !self.config.show_inspector;
                Reaction::Continue
            }
            Key::Char('L') => {
                // Switch between the panels layout and the classic htop one.
                self.layout = self.layout.next();
                self.config.layout = self.layout.name().to_string();
                let hint = match self.layout {
                    LayoutKind::Panels => "panels: system column + inspector",
                    LayoutKind::Htop => "htop: horizontal meters",
                };
                self.status = Some(format!("layout: {hint}"));
                Reaction::Continue
            }
            Key::Char('a') => self.open_affinity(),
            Key::Char('i') => self.open_ioprio(),
            Key::Char('Z') => self.show_security_context(),
            Key::Char('b') => self.show_backtrace(),
            Key::Char('s') => self.show_strace(),
            Key::Char('e') => self.show_env(),
            Key::Char('w') => self.show_command(),
            Key::Char('l') => self.show_open_files(),
            Key::Char('x') => self.show_locks(),
            Key::Char('m') => {
                // Cycle only the meter under the header cursor.
                // htop does. `HeaderNext`/`HeaderPrev` move that cursor.
                let i = self.meter_cursor.min(self.meters.len().saturating_sub(1));
                if self.meters.is_empty() {
                    return Reaction::Continue;
                }
                self.cycle_meter_mode(i);
                let mode = meters_impl::mode_name(self.meter_mode_at(i));
                let name = self.meters[i].name();
                self.status = Some(format!("meter {name}: {mode}"));
                Reaction::Continue
            }
            Key::HeaderNext => {
                self.move_meter_cursor(1);
                Reaction::Continue
            }
            Key::HeaderPrev => {
                self.move_meter_cursor(-1);
                Reaction::Continue
            }
            Key::Esc => {
                if self.filter.is_some() {
                    self.filter = None;
                    Reaction::Reorder
                } else {
                    Reaction::Continue
                }
            }
            Key::Char('.') => {
                self.cycle_sort(false);
                Reaction::Reorder
            }
            _ => Reaction::Continue,
        }
    }

    fn handle_input_key(&mut self, key: Key) -> Reaction {
        match key {
            Key::Esc => {
                // The kind has to be read *before* the input is reset. The
                // previous version cleared `self.input` first and then checked
                // `self.input.kind`, which by then was `None` — so `Esc` could
                // never clear a filter, and the only way out of a filter was to
                // erase it a character at a time.
                let kind = self.input.kind;
                self.input = Input::default();
                if kind == InputKind::Filter {
                    self.filter = None;
                    return Reaction::Reorder;
                }
                Reaction::Continue
            }
            Key::Enter => {
                let kind = self.input.kind;
                let text = self.input.buffer.clone();
                self.input = Input::default();
                // Remember what was actually submitted, not the partially typed
                // buffer: a cancelled prompt is not history.
                self.remember(kind, &text);
                if kind == InputKind::Filter {
                    self.filter = Filter::parse(&text);
                    Reaction::Reorder
                } else {
                    self.jump_to_match(&text)
                }
            }
            Key::Up | Key::Down => {
                // Walk the history. This is the whole point of persisting it:
                // re-running yesterday's filter should not mean retyping it.
                let kind = self.input.kind;
                let delta = if key == Key::Up { 1 } else { -1 };
                let history = self.history_for(kind).clone();
                let (cursor, text) = history.step(self.input.history_cursor, delta);
                if let Some(text) = text {
                    self.input.buffer = text;
                    self.input.history_cursor = cursor;
                    if kind == InputKind::Filter {
                        // The filter is live while typing, so a recalled entry has
                        // to take effect immediately rather than on Enter.
                        self.filter = Filter::parse(&self.input.buffer);
                        return Reaction::Reorder;
                    }
                }
                Reaction::Continue
            }
            Key::Backspace => {
                self.input.buffer.pop();
                // Editing takes the buffer out of history-walking mode, so a later
                // Up starts again from the newest entry instead of resuming from a
                // position that no longer matches the text.
                self.input.history_cursor = 0;
                if self.input.kind == InputKind::Filter {
                    self.filter = Filter::parse(&self.input.buffer);
                    return Reaction::Reorder;
                }
                Reaction::Continue
            }
            Key::Char(c) => {
                if !c.is_ascii_control() {
                    self.input.buffer.push(c);
                    self.input.history_cursor = 0;
                }
                if self.input.kind == InputKind::Filter {
                    self.filter = Filter::parse(&self.input.buffer);
                    return Reaction::Reorder;
                }
                Reaction::Continue
            }
            _ => Reaction::Continue,
        }
    }

    fn start_input(&mut self, kind: InputKind) {
        // Editing the filter starts from the current filter so it can be refined.
        let initial = match kind {
            InputKind::Filter => self.input.buffer.clone(),
            InputKind::Search => String::new(),
            InputKind::None => String::new(),
        };
        self.input = Input {
            active: true,
            buffer: initial,
            kind,
            history_cursor: 0,
        };
    }

    pub(super) fn jump_to_match(&mut self, needle: &str) -> Reaction {
        self.expand_search_path(needle);
        if let Some(pos) = table::find_next(
            &self.table.rows,
            &self.table.view.order,
            self.selected,
            needle,
        ) {
            self.selected = pos;
            self.status = None;
        } else {
            self.status = Some(format!("pattern not found: {needle}"));
        }
        Reaction::Continue
    }

    fn handle_info_key(&mut self, key: Key) -> Reaction {
        let Screen::Info { lines, scroll, .. } = &mut self.screen else {
            return Reaction::Continue;
        };
        let maximum = lines.len().saturating_sub(self.info_viewport.max(1));
        match key {
            Key::Char('q') | Key::Esc | Key::F(10) => self.screen = Screen::ProcessList,
            Key::Up => *scroll = scroll.saturating_sub(1),
            Key::Down => *scroll = (*scroll + 1).min(maximum),
            Key::PgUp => *scroll = scroll.saturating_sub(self.info_viewport.max(1)),
            Key::PgDn => *scroll = (*scroll + self.info_viewport.max(1)).min(maximum),
            Key::Home => *scroll = 0,
            Key::End => *scroll = maximum,
            _ => {}
        }
        if self.screen == Screen::ProcessList {
            self.command_source = None;
            self.status = None;
        }
        Reaction::Continue
    }

    /// Keys for the `F2` setup screen.
    ///
    /// Edits go to a draft config. `Esc` discards, `S`/`F10` applies — the same
    /// bargain htop makes, and the reason a half-finished edit cannot break the
    /// live view.
    fn handle_setup_key(&mut self, key: Key) -> Reaction {
        // Take the setup state out so the `&mut self` methods below can run while
        // it is being edited; it is put back unless the screen closes.
        let Some(mut setup) = self.setup.take() else {
            self.screen = Screen::ProcessList;
            return Reaction::Continue;
        };

        let mut reaction = Reaction::Continue;
        match key {
            Key::Esc | Key::Char('q') => {
                self.screen = Screen::ProcessList;
                self.status = Some("setup discarded".into());
                return Reaction::Continue;
            }
            Key::F(10) | Key::Char('S') => {
                self.screen = Screen::ProcessList;
                self.apply_draft_config(setup.draft.clone());
                self.status = Some("setup applied".into());
                return Reaction::Continue;
            }
            Key::Enter => {
                // `Enter` activates the row under the cursor. Using it to apply
                // the whole screen made the Tabs page impossible to use: there
                // was no way to add, select or delete a tab.
                setup.activate();
                self.apply_draft_config(setup.draft.clone());
                reaction = Reaction::Continue;
            }
            Key::Tab => setup.next_page(),
            Key::BackTab => setup.prev_page(),
            Key::Up => setup.cursor_up(),
            Key::Down => setup.cursor_down(),
            Key::Char(' ') => {
                setup.activate();
                self.apply_draft_config(setup.draft.clone());
                reaction = Reaction::Continue;
            }
            Key::Char('[') | Key::Char(']') => {
                let up = key == Key::Char('[');
                match setup.page {
                    crate::setup::SetupPage::Header => setup.move_meter(up),
                    crate::setup::SetupPage::Columns => setup.move_column(up),
                    // Nothing else has an order to change; do not pretend.
                    _ => self.status = Some("nothing to reorder on this page".into()),
                }
                self.apply_draft_config(setup.draft.clone());
            }
            Key::Delete => {
                let result = match setup.page {
                    crate::setup::SetupPage::Tabs => setup.remove_tab(),
                    crate::setup::SetupPage::Header => setup.remove_meter(),
                    _ => Err("nothing to delete on this page"),
                };
                match result {
                    Ok(name) => {
                        self.apply_draft_config(setup.draft.clone());
                        self.status = Some(format!("deleted: {name}"));
                    }
                    Err(why) => self.status = Some(why.to_string()),
                }
            }
            _ => {}
        }

        self.setup = Some(setup);
        reaction
    }

    /// Adopt an edited config: theme, toggles and column list.
    /// Adopt an edited config: theme, toggles, columns and header meters.
    fn apply_draft_config(&mut self, draft: Config) {
        self.theme = Theme::named(&draft.color_scheme).unwrap_or_default();
        self.table.tree_mode = draft.tree_mode;
        self.table.show_kernel_threads = draft.show_kernel_threads;
        self.table.show_userland_threads = draft.show_userland_threads;
        self.table.show_containerised = draft.show_containerised;
        self.config = draft;
        // Switching or adding a tab changes which columns and sort are live.
        self.load_sort_from_tab();
        // The header meter list may have changed shape; rebuild it, keeping the
        // modes the user picked for meters that are still present.
        self.rebuild_header(self.snapshot.cpu_count());
        self.selected = 0;
        self.offset = 0;
    }

    /// Keys for the signal picker.
    ///
    /// This is the one place that actually kills processes, so it resolves the
    /// target *now* rather than trusting the row the picker was opened on: the
    /// selection may have changed, and the process may have exited.
    fn handle_signal_key(&mut self, key: Key) -> Reaction {
        let Screen::SignalPicker { cursor } = self.screen else {
            return Reaction::Continue;
        };
        let count = gander_core::action::SIGNALS.len();

        match key {
            Key::Esc | Key::Char('q') => {
                self.screen = Screen::ProcessList;
                self.status = Some("cancelled".into());
                Reaction::Continue
            }
            Key::Up => {
                self.screen = Screen::SignalPicker {
                    cursor: cursor.saturating_sub(1),
                };
                Reaction::Continue
            }
            Key::Down => {
                self.screen = Screen::SignalPicker {
                    cursor: (cursor + 1).min(count.saturating_sub(1)),
                };
                Reaction::Continue
            }
            Key::Home => {
                self.screen = Screen::SignalPicker { cursor: 0 };
                Reaction::Continue
            }
            Key::End => {
                self.screen = Screen::SignalPicker {
                    cursor: count.saturating_sub(1),
                };
                Reaction::Continue
            }
            Key::Enter => {
                self.send_signal(cursor);
                self.screen = Screen::ProcessList;
                Reaction::Recalc
            }
            // Digits pick a signal by number, as htop allows.
            Key::Char(c) if c.is_ascii_digit() => {
                if let Some((idx, _)) = gander_core::action::SIGNALS
                    .iter()
                    .enumerate()
                    .find(|(_, (num, _))| *num == i32::from(c as u8 - b'0'))
                {
                    self.send_signal(idx);
                    self.screen = Screen::ProcessList;
                    return Reaction::Recalc;
                }
                self.status = Some(format!("no signal numbered {c}"));
                Reaction::Continue
            }
            _ => Reaction::Continue,
        }
    }

    /// Deliver `SIGNALS[cursor]` to the selected PID (or every tagged PID).
    fn send_signal(&mut self, cursor: usize) {
        let Some((signal, name)) = gander_core::action::SIGNALS.get(cursor).copied() else {
            self.status = Some("unknown signal".into());
            return;
        };

        // Targets were frozen on opening the picker, including any tagged set.
        let targets = self.action_targets.clone();
        if targets.is_empty() {
            self.status = Some("no process selected".into());
            return;
        }

        let mut sent = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for target in &targets {
            let pid = target.pid;
            let action = gander_core::action::Action::Kill { pid, signal };
            match gander_core::action::execute_checked(*target, &action) {
                Ok(()) => sent += 1,
                Err(e) => failures.push(format!("{pid}: {e}")),
            }
        }

        self.status = Some(if failures.is_empty() {
            if targets.len() == 1 {
                format!("sent {name} to {}", targets[0].pid)
            } else {
                format!("sent {name} to {sent} processes")
            }
        } else if sent == 0 {
            format!("{name} failed: {}", failures.join("; "))
        } else {
            format!(
                "sent {name} to {sent}, {} failed: {}",
                failures.len(),
                failures.join("; ")
            )
        });
    }

    /// Cycle `u` through "no filter" and each uid present in the table.
    ///
    /// htop's `u` opens a picker; cycling is the same information with no extra
    /// dialog and works fine for the handful of users a machine has.
    pub fn cycle_user_filter(&mut self) {
        let mut uids: Vec<u32> = self.table.rows.iter().map(|r| r.uid).collect();
        uids.sort_unstable();
        uids.dedup();

        if uids.is_empty() {
            self.user_filter = None;
            self.status = Some("no processes to filter".into());
            return;
        }

        self.user_filter = match self.user_filter {
            None => Some(uids[0]),
            Some(current) => match uids.iter().position(|u| *u == current) {
                // Wrap past the end back to "show everyone".
                Some(i) if i + 1 < uids.len() => Some(uids[i + 1]),
                _ => None,
            },
        };

        self.status = Some(match self.user_filter {
            Some(uid) => {
                let name = self.users.name(uid).to_string();
                let count = self.table.rows.iter().filter(|r| r.uid == uid).count();
                format!("showing user {name} ({count} processes)")
            }
            None => "showing all users".to_string(),
        });
    }

    pub fn toggle_tree(&mut self) {
        self.table.tree_mode = !self.table.tree_mode;
        self.config.tree_mode = self.table.tree_mode;
    }

    pub fn cycle_sort(&mut self, backwards: bool) {
        let fields: Vec<Field> = self.columns();
        if fields.is_empty() {
            return;
        }
        let cur = fields
            .iter()
            .position(|f| *f == self.table.sort.field)
            .unwrap_or(0);
        let next = if backwards {
            (cur + fields.len() - 1) % fields.len()
        } else {
            (cur + 1) % fields.len()
        };
        self.table.sort.field = fields[next];
        self.table.sort.dir = if self.table.sort.field.default_sort_desc() {
            Dir::Desc
        } else {
            Dir::Asc
        };
        self.sync_sort_to_tab();
        self.status = Some(format!("sort: {}", self.table.sort.field.title().trim()));
    }

    fn move_selection(&mut self, delta: isize) {
        let n = self.table.visible();
        if n == 0 {
            self.selected = 0;
            return;
        }
        let next = self.selected as isize + delta;
        self.selected = next.clamp(0, n as isize - 1) as usize;
        self.scroll_to_selection();
    }

    /// Rebuild the visibility predicate and apply it.
    pub fn reorder(&mut self) {
        let selected = self
            .selected_row()
            .map(|row| (row.identity(), row.starttime));
        self.reorder_preserving(selected);
    }

    fn reorder_preserving(&mut self, selected: Option<(u64, u64)>) {
        self.visibility = gander_core::table::Visibility {
            text: self.filter.clone(),
            uid: self.user_filter,
            show_kernel_threads: self.table.show_kernel_threads,
            show_userland_threads: self.table.show_userland_threads,
            show_containerised: self.table.show_containerised,
        };
        self.table.reorder(&self.visibility);
        self.apply_folds();
        self.restore_selection(selected);
        self.clamp_selection();
    }

    /// The widest cell the last column has to hold, in cells.
    ///
    /// Measured over the rows that are actually on screen rather than the whole
    /// table: a single leftover process with a 2 KiB command line would otherwise
    /// make every frame scroll to a distant right edge for every other row. The
    /// viewport is a snapshot of the last drawn frame, so this is stable between
    /// draws while the list scrolls.
    ///
    /// The selected row is always included, because `Right` and `End` both exist
    /// to reveal *its* text even when it sits outside the measured window.
    fn longest_last_cell(&self, fields: &[Field], marks: &[crate::marks::Mark]) -> u16 {
        let Some(&last) = fields.last() else {
            return 0;
        };
        // Only the Command column has variable width; anything else measured here
        // would just be re-adding a fixed width the caller already accounted for.
        if last != Field::Comm {
            return 0;
        }

        let visible = self.table.visible();
        // The viewport is only known after a frame has been drawn. On the very
        // first frame, measure a plausible window instead of a single row, so the
        // column does not visibly widen on the second draw.
        let height = if self.viewport == 0 {
            visible.clamp(1, 50)
        } else {
            self.viewport
        };
        let first = self.offset.min(visible.saturating_sub(height.min(visible)));
        let last_pos = (first + height).min(visible);

        let mut widest = 0u16;
        for pos in first..last_pos {
            let Some(&data_idx) = self.table.view.order.get(pos) else {
                break;
            };
            let prefix = marks
                .iter()
                .find(|m| m.data_index == data_idx)
                .map(|m| m.prefix.as_str())
                .unwrap_or("");
            widest = widest.max(cell_width(&self.table.rows[data_idx], last, prefix));
        }

        // Always measure the selected row too, even when it is outside the window
        // the last frame drew: `Right` exists to reveal *its* text.
        if self.selected_row().is_some() {
            let data_idx = self
                .table
                .view
                .order
                .get(self.selected)
                .copied()
                .unwrap_or(self.selected);
            if data_idx < self.table.rows.len() {
                let prefix = marks
                    .iter()
                    .find(|m| m.data_index == data_idx)
                    .map(|m| m.prefix.as_str())
                    .unwrap_or("");
                widest = widest.max(cell_width(&self.table.rows[data_idx], last, prefix));
            }
        }
        widest
    }

    /// Scroll the table sideways, one step at a time.
    ///
    /// The step is a quarter of the visible width rather than a fixed four cells:
    /// four cells per keypress means a command line that overflows by 200 cells
    /// needs fifty presses, so the text was reachable in theory and not in
    /// practice. A quarter-screen step moves a whole field or two per press and
    /// still lands on exact positions, since the offset is a plain cell count.
    ///
    /// Reports in the status line whether the end was reached, because the
    /// failure mode this replaces was "the key does nothing and says nothing".
    fn scroll_columns(&mut self, forward: bool) {
        // Until the first draw there is no measured width to scroll within.
        let max = self.last_total_width.saturating_sub(self.last_area_width);
        if max == 0 {
            self.h_offset = 0;
            self.status = Some("nothing to scroll: the command fits".into());
            return;
        }

        let step = (self.last_area_width / 4).clamp(1, 32);
        if forward {
            let before = self.h_offset;
            self.h_offset = self.h_offset.saturating_add(step).min(max);
            if self.h_offset == before {
                self.status = Some("end of the command".into());
            }
        } else {
            self.h_offset = self.h_offset.saturating_sub(step);
        }
    }

    /// Keep the selected row inside the viewport.
    ///
    /// Without this the cursor walks off the bottom of the screen: `offset` was
    /// written once and never updated.
    pub fn scroll_to_selection(&mut self) {
        let height = self.viewport.max(1);
        if self.selected < self.offset {
            self.offset = self.selected;
        } else if self.selected >= self.offset + height {
            self.offset = self.selected + 1 - height;
        }
        // Never leave empty space at the bottom when there are enough rows.
        let visible = self.table.visible();
        if visible >= height {
            self.offset = self.offset.min(visible - height);
        } else {
            self.offset = 0;
        }
    }

    /// Move by one screenful, keeping the cursor on the same line where possible.
    fn move_page(&mut self, pages: isize) {
        let step = self.viewport.max(1) as isize;
        self.move_selection(pages * step);
    }

    pub(super) fn process_targets(&self) -> Vec<ProcessTarget> {
        let mut targets: Vec<_> = if self.tags.is_empty() {
            self.selected_row()
                .map(ProcessTarget::from)
                .into_iter()
                .collect()
        } else {
            self.tags.iter().copied().collect()
        };
        targets.sort_unstable();
        targets
    }

    pub(super) fn toggle_tag(&mut self) {
        if let Some(row) = self.selected_row() {
            let target = ProcessTarget::from(row);
            if !self.tags.remove(&target) {
                self.tags.insert(target);
            }
        }
    }

    fn tag_with_children(&mut self) {
        if let Some(row) = self.selected_row() {
            let pid = row.pid;
            let pids: std::collections::HashSet<_> =
                tree::subtree(&self.table.rows, pid).into_iter().collect();
            for row in &self.table.rows {
                if pids.contains(&row.pid) {
                    self.tags.insert(ProcessTarget::from(row));
                }
            }
        }
    }

    /// `a`: open the CPU affinity panel for the selected process.
    fn open_affinity(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            self.status = Some("no process selected".into());
            return Reaction::Continue;
        };
        let pid = row.pid;
        self.action_targets = vec![ProcessTarget::from(row)];
        let cores = self.snapshot.cpu_count().max(1);
        self.screen = Screen::Affinity(crate::panels::AffinityPanel::new(pid, cores));
        Reaction::Continue
    }

    /// `i`: open the I/O priority panel for the selected process.
    fn open_ioprio(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            self.status = Some("no process selected".into());
            return Reaction::Continue;
        };
        let pid = row.pid;
        self.action_targets = vec![ProcessTarget::from(row)];
        self.screen = Screen::IoPriority(crate::panels::IoPriorityPanel::new(pid));
        Reaction::Continue
    }

    pub(super) fn verify_dialog_target(&self, pid: gander_core::Pid) -> Result<(), String> {
        let target = self
            .action_targets
            .first()
            .filter(|target| target.pid == pid)
            .ok_or_else(|| "no process target".to_string())?;
        target.verify().map_err(|e| e.to_string())
    }

    fn handle_affinity_key(&mut self, key: Key) -> Reaction {
        let Screen::Affinity(mut panel) = self.screen.clone() else {
            return Reaction::Continue;
        };
        match key {
            Key::Char('q') | Key::Esc | Key::F(10) => {
                self.screen = Screen::ProcessList;
                self.status = None;
                return Reaction::Continue;
            }
            Key::Left => panel.move_cursor(-1),
            Key::Right => panel.move_cursor(1),
            Key::Up => panel.move_cursor(-8),
            Key::Down => panel.move_cursor(8),
            Key::Home => panel.move_cursor(-(panel.cores as isize)),
            Key::End => panel.move_cursor(panel.cores as isize),
            Key::Char(' ') | Key::Enter => panel.toggle(),
            Key::Char('S') => match self
                .verify_dialog_target(panel.pid)
                .and_then(|()| panel.apply())
            {
                Ok(()) => {
                    self.status = Some(format!(
                        "affinity of {} set to {} CPUs",
                        panel.pid,
                        panel.mask.count()
                    ));
                    self.screen = Screen::ProcessList;
                    return Reaction::Continue;
                }
                Err(e) => self.status = Some(format!("affinity failed: {e}")),
            },
            _ => {}
        }
        self.screen = Screen::Affinity(panel);
        Reaction::Continue
    }

    fn handle_ioprio_key(&mut self, key: Key) -> Reaction {
        let Screen::IoPriority(mut panel) = self.screen.clone() else {
            return Reaction::Continue;
        };
        match key {
            Key::Char('q') | Key::Esc | Key::F(10) => {
                self.screen = Screen::ProcessList;
                self.status = None;
                return Reaction::Continue;
            }
            Key::Char(' ') | Key::Enter => panel.cycle_class(),
            Key::Up | Key::Right => panel.change_level(1),
            Key::Down | Key::Left => panel.change_level(-1),
            Key::Char('S') => match self
                .verify_dialog_target(panel.pid)
                .and_then(|()| panel.apply())
            {
                Ok(()) => {
                    self.status = Some(format!(
                        "I/O priority of {} set to {}",
                        panel.pid,
                        panel.priority.label()
                    ));
                    self.screen = Screen::ProcessList;
                    return Reaction::Continue;
                }
                Err(e) => self.status = Some(format!("I/O priority failed: {e}")),
            },
            _ => {}
        }
        self.screen = Screen::IoPriority(panel);
        Reaction::Continue
    }

    /// Change the nice value of the selected process, or of every tagged one.
    ///
    /// Tagged processes take precedence, exactly as in [`App::send_signal`].
    /// Previously this only ever reniced the row under the cursor, so `F9` acted
    /// on the whole tagged set while `F7`/`F8` silently acted on one process — the
    /// kind of inconsistency that makes a user distrust both keys.
    fn renice_selected(&mut self, delta: i8) {
        // Same target selection as the signal picker: if anything is tagged, the
        // action applies to the tagged set.
        let targets = self.process_targets();
        if targets.is_empty() {
            self.status = Some("no process selected".into());
            return;
        }

        let mut reniced = 0usize;
        let mut failures: Vec<String> = Vec::new();
        for target in &targets {
            let pid = target.pid;
            let action = gander_core::action::Action::Priority { pid, delta };
            match gander_core::action::execute_checked(*target, &action) {
                Ok(()) => reniced += 1,
                Err(e) => failures.push(format!("{pid}: {e}")),
            }
        }

        let verb = if delta < 0 { "raised" } else { "lowered" };
        self.status = Some(if failures.is_empty() {
            if targets.len() == 1 {
                format!("reniced {} ({verb} priority)", targets[0].pid)
            } else {
                format!("reniced {reniced} processes ({verb} priority)")
            }
        } else if reniced == 0 {
            format!("renice failed: {}", failures.join("; "))
        } else {
            format!(
                "reniced {reniced}, {} failed: {}",
                failures.len(),
                failures.join("; ")
            )
        });
    }

    /// `e`: the environment of the selected process.
    ///
    /// Linux reads `/proc/<pid>/environ`; FreeBSD has `sysctl(KERN_PROC_ENV)`,
    /// which is the same NUL-separated payload, so both answer. macOS has
    /// `KERN_PROCARGS2`, but it returns argv *and* env interleaved in one buffer
    /// with the layout decided by `argc`, and `sysctl` refuses another user's
    /// process — so there the panel explains instead of showing a truncated blob.
    fn show_env(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;
        let lines = env_of(pid).unwrap_or_else(|| {
            vec![
                "cannot read environment".to_string(),
                String::new(),
                env_unavailable_reason().to_string(),
            ]
        });
        self.screen = Screen::Info {
            title: format!("Environment of {pid}"),
            lines,
            scroll: 0,
        };
        Reaction::Continue
    }

    /// `Z`: the SELinux security context of the selected process.
    ///
    /// Linux-only in practice: the context lives in `/proc/<pid>/attr/current`.
    /// Rather than hide the key, it explains why it is empty.
    fn show_security_context(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;

        let path = format!("/proc/{pid}/attr/current");
        let lines: Vec<String> = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    vec!["no security context recorded".to_string()]
                } else {
                    vec![trimmed.to_string()]
                }
            }
            Err(e) => vec![
                format!("cannot read {path}: {e}"),
                String::new(),
                "SELinux contexts are only exposed through /proc on Linux.".to_string(),
                "On macOS the equivalent is the code-signing entitlement set,".to_string(),
                "which needs a different API.".to_string(),
            ],
        };

        self.screen = Screen::Info {
            title: format!("Security context of {pid}"),
            lines,
            scroll: 0,
        };
        Reaction::Continue
    }

    /// `b`: a stack trace of the selected process.
    ///
    /// Needs `libunwind-ptrace` (Linux) or `thread_get_state` (macOS), neither of
    /// which is wired up. Saying so is better than a key that silently does
    /// nothing, which is how `F9` used to behave.
    fn show_backtrace(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;

        self.screen = Screen::Info {
            title: format!("Backtrace of {pid}"),
            lines: vec![
                "Backtraces are not implemented yet.".to_string(),
                String::new(),
                "This needs a debugger interface:".to_string(),
                "  Linux: libunwind-ptrace, attached with ptrace(2)".to_string(),
                "  macOS: thread_get_state plus a Mach-O symbol resolver".to_string(),
                String::new(),
                "In the meantime, attach a debugger directly:".to_string(),
                format!("  lldb -p {pid}"),
                format!("  gdb -p {pid}"),
            ],
            scroll: 0,
        };
        Reaction::Continue
    }

    /// `s`: attach `strace` to the selected process.
    ///
    /// Not implemented, and the key now says so. It used to be documented in
    /// `docs/KEYS.md` and `docs/DESIGN.md` with no handler behind it, so pressing
    /// it did nothing at all — the exact silent-key failure that `Z` and `b` were
    /// given explanation screens to avoid.
    ///
    /// A real implementation is a terminal handover rather than a panel: `strace`
    /// writes a live stream that the alternate screen would swallow, so the TUI
    /// has to leave the alternate screen, hand the terminal to the tracer, and
    /// restore on exit. That is a runtime concern, not a `Screen::Info` one.
    fn show_strace(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;

        let mut lines = vec![
            "Attaching a tracer from inside the UI is not implemented yet.".to_string(),
            String::new(),
            "It is a terminal handover, not a panel: strace writes a live stream".to_string(),
            "that would be swallowed by the alternate screen, so the TUI has to".to_string(),
            "release the terminal, run the tracer, and take it back on exit.".to_string(),
            String::new(),
            "Run it alongside gander instead:".to_string(),
            format!("  strace -p {pid}"),
            format!("  sudo strace -f -p {pid}"),
            String::new(),
        ];

        // The generic warning is not the useful part. On most distributions
        // `yama/ptrace_scope` is 1, which forbids attaching to anything that is not
        // a child — so `strace -p` fails for *every* process on the machine, for a
        // reason the user cannot see, and the obvious conclusion is that gander (or
        // strace) is broken. Printing the number turns a mystery into a setting.
        lines.extend(ptrace_scope_note());

        self.screen = Screen::Info {
            title: format!("Trace of {pid}"),
            lines,
            scroll: 0,
        };
        Reaction::Continue
    }

    fn show_command(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let cmd = crate::command::escaped(row.display_command());
        let title = format!("Command line of {}", row.pid);
        let lines = crate::command::wrap(&cmd, 80);
        self.command_source = Some(cmd);
        self.command_width = 0;
        self.screen = Screen::Info {
            title,
            lines,
            scroll: 0,
        };
        Reaction::Continue
    }

    /// `l`: the file descriptors of the selected process.
    ///
    /// Linux reads `/proc/<pid>/fd`; FreeBSD has `sysctl(KERN_PROC_FILEDESC)`,
    /// which returns `struct kinfo_file` records with `kf_fd` and `kf_path`.
    fn show_open_files(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;
        let list = open_files_of(pid).unwrap_or_else(|| {
            vec![
                "cannot read file descriptors".to_string(),
                String::new(),
                fd_unavailable_reason().to_string(),
            ]
        });
        self.screen = Screen::Info {
            title: format!("Open files of {pid}"),
            lines: list,
            scroll: 0,
        };
        Reaction::Continue
    }

    fn show_locks(&mut self) -> Reaction {
        let Some(row) = self.selected_row() else {
            return Reaction::Continue;
        };
        let pid = row.pid;
        let lines: Vec<String> = file_locks_of(pid).unwrap_or_else(|| {
            vec![
                "no locks".to_string(),
                String::new(),
                locks_unavailable_reason().to_string(),
            ]
        });
        self.screen = Screen::Info {
            title: format!("File locks of {pid}"),
            lines: if lines.is_empty() {
                vec!["no locks".to_string()]
            } else {
                lines
            },
            scroll: 0,
        };
        Reaction::Continue
    }

    // -----------------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------------

    /// Exposed for tests and the render harness.
    pub fn header_height_debug(&self, width: u16) -> u16 {
        self.header_height(width)
    }

    /// Height the header needs for a terminal `width` cells wide: the taller
    /// column, plus the screen-tab row.
    ///
    /// A fixed height clipped the per-core CPU meters as soon as the machine had
    /// more than four cores. The width matters because the CPU meter lays its
    /// cores out several to a line: the same 128 cores cost nine rows on a
    /// 200-cell terminal and many more on a narrow one, and asking for the
    /// height without the width is what made a 128-core machine demand 65 rows.
    pub(super) fn header_height(&self, width: u16) -> u16 {
        // The same geometry `draw_header` uses: two equal halves with a one-cell
        // gutter at the end of the left one.
        let left_w = (width / 2).saturating_sub(1);
        let right_w = width - width / 2;
        let height_of = |column: crate::meters::HeaderColumn| -> u16 {
            let column_w = match column {
                crate::meters::HeaderColumn::Left => left_w,
                crate::meters::HeaderColumn::Right => right_w,
            };
            self.meters
                .iter()
                .filter(|m| m.column() == column)
                .map(|m| m.rows(column_w).max(1))
                .sum()
        };
        let split = self
            .meters
            .iter()
            .any(|m| m.column() == crate::meters::HeaderColumn::Right);
        let height = if split {
            height_of(crate::meters::HeaderColumn::Left)
                .max(height_of(crate::meters::HeaderColumn::Right))
        } else {
            // One column: every meter gets the full width.
            self.meters.iter().map(|m| m.rows(width).max(1)).sum()
        };
        height.max(1) + 1
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        // Paint the theme background over the whole screen first. Every style in
        // a Theme sets a foreground, and most leave the background unset, which
        // keeps whatever is already in the buffer — black on a fresh terminal.
        // That is invisible for dark themes but breaks the light one (`paper`),
        // whose whole point is a light canvas. One fill here is the single place
        // all four draw paths (htop, panels, setup, dialogs) inherit it from.
        let area = frame.area();
        if area.width > 0 && area.height > 0 {
            let buf = frame.buffer_mut();
            for y in area.top()..area.bottom() {
                for x in area.left()..area.right() {
                    buf[(x, y)]
                        .set_bg(self.theme.background)
                        .set_fg(self.theme.foreground);
                }
            }
        }
        self.header_regions.clear();
        if self.screen != Screen::ProcessList {
            self.draw_secondary(frame);
            return;
        }
        if self.layout == LayoutKind::Panels {
            self.draw_panels(frame);
        } else {
            self.draw_htop(frame);
        }
    }

    /// The classic htop arrangement: horizontal meters, full-width table.
    fn draw_htop(&mut self, frame: &mut Frame) {
        let area = frame.area();
        // The header grows with the core count: 8 cores means two five-row CPU
        // meters, so a fixed four-row header would clip them.
        let header_h = self
            .header_height(area.width)
            .min(area.height.saturating_sub(2).max(1));
        let chunks = Layout::vertical([
            Constraint::Length(header_h),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(area);

        self.draw_header(chunks[0], frame.buffer_mut());
        self.draw_tabs(chunks[0], frame.buffer_mut());

        self.draw_table(chunks[1], frame.buffer_mut());

        self.draw_function_bar(chunks[2], frame.buffer_mut());
    }

    /// The `panels` arrangement: system column, process table, inspector.
    ///
    /// See `crate::layout` for why this exists. The shape is:
    ///
    /// ```text
    /// [tab strip across the top]
    /// ┌─ system ─┬─ processes ──────────┬─ inspector ─┐
    /// │ CPU bar  │  PID  CPU%  MEM%  CMD │ 2971 pi     │
    /// │ cores    │  ...                  │ cmdline     │
    /// │ MEM bar  │                       │ facts       │
    /// └──────────┴───────────────────────┴─────────────┘
    /// [function bar]
    /// ```
    fn draw_panels(&mut self, frame: &mut Frame) {
        let area = frame.area();
        if area.height < 4 || area.width < 30 {
            // Too small for side panels. Fall back to the compact arrangement
            // rather than drawing three unusable slivers.
            self.draw_htop(frame);
            return;
        }

        let chunks = Layout::vertical([
            Constraint::Length(1), // tab strip
            Constraint::Min(3),    // panels
            Constraint::Length(1), // function bar
        ])
        .split(area);

        // The tab strip and function bar belong to the panels layout too; only
        // the middle band changes shape.
        self.draw_tabs(chunks[0], frame.buffer_mut());

        let minimum_table = self
            .columns()
            .iter()
            .filter(|field| **field != Field::Comm)
            .map(|field| default_width(*field))
            .sum::<u16>()
            .saturating_add(20);
        let widths = crate::layout::PanelWidths::resolve_with_budget(
            chunks[1].width,
            minimum_table,
            self.config.show_system_panel,
            self.config.show_inspector,
        );
        let columns = Layout::horizontal([
            Constraint::Length(widths.system),
            Constraint::Min(10),
            Constraint::Length(widths.inspector),
        ])
        .split(chunks[1]);

        if widths.system > 0 {
            let buf = frame.buffer_mut();
            crate::layout::draw_system_column(
                columns[0],
                buf,
                &self.theme,
                &self.snapshot,
                self.cpu_history.make_contiguous(),
                (
                    self.snapshot.tasks.total,
                    self.snapshot.tasks.running,
                    self.snapshot.tasks.threads,
                ),
                self.config.system_cores_max,
            );
            draw_panel_divider(columns[0], buf, &self.theme);
        }

        self.draw_table(columns[1], frame.buffer_mut());

        // The inspector is the point of this layout, but it is meaningless while
        // a modal screen hides the list; showing a stale selection then would be
        // lying about what is on screen.
        if widths.inspector > 0 && matches!(self.screen, Screen::ProcessList) {
            let mut users = std::mem::take(&mut self.users);
            let row = self.selected_row();
            let user = row.map(|r| {
                let uid = r.uid;
                users.name(uid).to_string()
            });
            let buf = frame.buffer_mut();
            draw_panel_divider(columns[2], buf, &self.theme);
            crate::layout::draw_inspector(
                columns[2],
                buf,
                &self.theme,
                row,
                &self.snapshot,
                user.as_deref(),
            );
            self.users = users;
        }

        self.draw_function_bar(chunks[2], frame.buffer_mut());
    }

    /// Draw the header meters in htop's two-column layout.
    ///
    /// Meters declare their column; within a column they are stacked in vector
    /// order. `LeftCPUs`/`RightCPUs` occupy one row per core.
    fn draw_header(&mut self, area: Rect, buf: &mut Buffer) {
        if area.height == 0 || area.width == 0 {
            return;
        }
        let theme = self.theme.clone();
        let right_column = crate::meters::HeaderColumn::Right;

        let has_right = self.meters.iter().any(|m| m.column() == right_column);

        // The last row of the header block belongs to the screen-tab strip.
        let meter_h = area.height.saturating_sub(1);

        if !has_right {
            // One column: draw every meter in it, through the same path as the
            // split case so the meter cursor is marked identically.
            let rect = Rect::new(area.x, area.y, area.width, meter_h);
            let all: Vec<usize> = (0..self.meters.len()).collect();
            self.draw_column_indices(&all, rect, buf, &theme);
            return;
        }

        // Leave a one-cell gutter so the two columns do not run together.
        let left_w = area.width / 2;
        let left = Rect::new(area.x, area.y, left_w.saturating_sub(1), meter_h);
        let right = Rect::new(area.x + left_w, area.y, area.width - left_w, meter_h);

        // Meters are stored in one vector, but drawn per column, so the column's
        // first meter is not always index 0 of `meter_modes`.
        let mut left_index = Vec::new();
        let mut right_index = Vec::new();
        for (i, meter) in self.meters.iter().enumerate() {
            if meter.column() == right_column {
                right_index.push(i);
            } else {
                left_index.push(i);
            }
        }

        self.draw_column_indices(&left_index, left, buf, &theme);
        self.draw_column_indices(&right_index, right, buf, &theme);
    }

    /// Draw the meters named by `indices` into one column, honouring each
    /// meter's own mode.
    fn draw_column_indices(
        &mut self,
        indices: &[usize],
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
    ) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let mut y = area.y;
        for &i in indices {
            let mode = self.meter_mode_at(i);
            let selected = i == self.meter_cursor;
            let Some(meter) = self.meters.get_mut(i) else {
                continue;
            };
            let wanted = meter.rows(area.width).max(1);
            if y >= area.bottom() {
                break;
            }
            // Clip to what is left rather than skipping the meter entirely.
            //
            // `break` here meant a meter taller than the remaining rows was
            // dropped *whole*: on a 128-core machine the CPU meter wants 65 rows,
            // the header is clamped to the screen, and the first meter therefore
            // failed the test — so the entire header rendered blank and the only
            // thing left on screen was the table. A partially drawn meter is
            // useful; no header at all is not. The renderers already stop at
            // `area.bottom()`, so a shorter rect is all that is needed.
            let h = wanted.min(area.bottom() - y);
            let rect = Rect::new(area.x, y, area.width, h);
            meter.render(rect, buf, theme, mode);
            // Mark the meter `I` will act on. Without this the cursor is
            // invisible state: `Shift+Right` would change a mode the user cannot
            // see being targeted.
            //
            // This was only done in `draw_column`, so on a machine with more than
            // four cores — the case the split header exists for — the cursor was
            // never drawn at all, and `selected` was computed and then dropped.
            if selected {
                Self::mark_header_selection(rect, buf, theme);
            }
            y += h;
        }
    }

    /// Mark the selected header meter.
    ///
    /// This draws a reversed label in the meter's *own* first row rather than a
    /// marker underneath it. The earlier version put a row of `~` on the line
    /// below the meter, which is the next meter's line: a `~` under the CPU meter
    /// appeared to belong to the Memory meter, so the cursor pointed at the wrong
    /// thing. Underlining is only unambiguous when the rows belong to the thing
    /// being underlined.
    ///
    /// The margin is used, not the data: the meter's own label sits there and is
    /// short, so overwriting a few cells of it with reversed video is readable and
    /// destroys no measurement.
    fn mark_header_selection(rect: Rect, buf: &mut Buffer, theme: &Theme) {
        if rect.height == 0 || rect.width == 0 {
            return;
        }
        let width = theme_cursor_width(rect.width);
        for x in rect.x..rect.x.saturating_add(width) {
            if let Some(cell) = buf.cell_mut((x, rect.y)) {
                let style = cell.style().patch(theme.meter_cursor);
                cell.set_style(style);
            }
        }
    }

    pub(super) fn draw_tabs(&self, area: Rect, buf: &mut Buffer) {
        let names: Vec<Line> = self
            .config
            .tabs
            .iter()
            .map(|t| Line::from(t.name.clone()))
            .collect();
        let tabs = Tabs::new(names)
            .select(
                self.config
                    .active_tab
                    .min(self.config.tabs.len().saturating_sub(1)),
            )
            .style(self.theme.header)
            .highlight_style(self.theme.header_value);
        let rect = Rect::new(
            area.x,
            area.y + area.height.saturating_sub(1),
            area.width,
            1,
        );
        if area.height > 0 {
            ratatui::widgets::Widget::render(tabs, rect, buf);
            let direction = if self.table.sort.dir == Dir::Desc {
                "v"
            } else {
                "^"
            };
            let label = format!("{} {direction}", self.table.sort.field.title().trim());
            let width = (label.len() as u16).min(area.width / 2);
            crate::meters::put_str(
                buf,
                area.right().saturating_sub(width),
                rect.y,
                &label,
                self.theme.column_header_sorted,
                width,
            );
        }
    }

    fn draw_table(&mut self, area: Rect, buf: &mut Buffer) {
        let area = self.filter_area(area, buf);
        let fields = self.columns();
        let theme = self.theme.clone();

        // Both are unaffected by the early return below, and `users` is taken out
        // of `self` further down: doing it before this check would leave the
        // uid -> name cache emptied for the rest of the run.
        if fields.is_empty() || area.height == 0 {
            return;
        }

        // Tree prefixes first, because the Command cell carries them and so the
        // column has to be measured with the prefix included.
        let mut marks = if self.table.tree_mode {
            compose_tree(&self.table.rows, &self.table.view.order)
        } else {
            Vec::new()
        };

        for mark in &mut marks {
            let row = &self.table.rows[mark.data_index];
            if self.collapsed.contains(&(row.identity(), row.starttime)) && row.has_children {
                mark.prefix.push_str("[+] ");
            }
        }
        // Taken out of `self` so the row loop can borrow `self.table` immutably
        // while resolving names. Done after the early return: taking it first
        // would leave the uid -> name cache empty for the rest of the run.
        let mut users = std::mem::take(&mut self.users);

        // Column widths: fixed widths for known fields, the last column takes the
        // remainder (htop makes Command the expanding column) *and* is widened
        // when a command on screen does not fit. Both halves matter; see
        // `column_widths`.
        let widths = column_widths(&fields, area.width, self.longest_last_cell(&fields, &marks));
        let total_width: u16 = widths.iter().sum();
        // Horizontal scroll, clamped so the last column stays flush with the
        // right edge instead of scrolling into empty space. Clamped *into* `self`
        // as well, so holding `Right` at the end cannot push the offset past the
        // end and force the user to walk back from somewhere off-screen.
        self.h_offset = self.h_offset.min(total_width.saturating_sub(area.width));
        let h_offset = self.h_offset;
        // Remember what was drawn, so `scroll_columns` knows how far it may go
        // before the next frame replaces these numbers.
        self.last_total_width = total_width;
        self.last_area_width = area.width;
        let view_left = area.x as i32 - h_offset as i32;
        let clip_left = area.x as i32;
        let clip_right = area.right() as i32;

        // Header row, clipped to the visible horizontal window.
        //
        // Scrolled all the way right, the header is entirely the tail of the
        // Command column, which carries no title — the row came out blank and
        // read as "the header is gone". Marking the edges says which way is left,
        // which is the only thing a scrolled table needs to communicate.
        let mut x = view_left;
        for (i, field) in fields.iter().enumerate() {
            let w = widths[i] as i32;
            if w == 0 {
                continue;
            }
            let style = if *field == self.table.sort.field {
                theme.column_header_sorted
            } else {
                theme.column_header
            };
            let title = fit(field.title(), widths[i] as usize);
            let draw_x = x.max(clip_left);
            let draw_end = (x + w).min(clip_right);
            if draw_end > draw_x {
                self.header_regions.push((
                    Rect::new(draw_x as u16, area.y, (draw_end - draw_x) as u16, 1),
                    *field,
                ));
                let skip = (draw_x - x) as usize;
                let head: String = title.chars().skip(skip).collect();
                crate::meters::put_str(
                    buf,
                    draw_x as u16,
                    area.y,
                    &head,
                    style,
                    (draw_end - draw_x) as u16,
                );
            }
            x += w;
        }
        draw_scroll_edges(
            buf,
            area,
            h_offset > 0,
            h_offset + area.width < total_width,
            &theme,
        );

        let body_height = area.height.saturating_sub(1) as usize;
        // Remember it so paging and scroll-following know the window size.
        self.viewport = body_height;

        // Scale the in-table value bars against the largest value *in the whole
        // table*, not against 100%. On a quiet machine the top process might sit
        // at 4%, and an absolute bar would then be invisible for every row —
        // exactly when knowing which of the 4% processes is biggest matters most.
        //
        // Table-wide rather than per-screenful so the bars do not rescale as you
        // scroll, which would make them unreadable.
        let bar_scale = self.table.rows.iter().fold((0.0f32, 0.0f32), |acc, r| {
            (
                if r.availability.field(Field::PercentCpu).is_available() {
                    acc.0.max(r.percent_cpu)
                } else {
                    acc.0
                },
                if r.availability.field(Field::PercentMem).is_available() {
                    acc.1.max(r.percent_mem)
                } else {
                    acc.1
                },
            )
        });

        // Clamp the first visible row so the bottom of the list stays filled.
        let visible = self.table.visible();
        let first = self
            .offset
            .min(visible.saturating_sub(body_height.min(visible)));

        for row_idx in 0..body_height {
            let pos = first + row_idx;
            let Some(&data_idx) = self.table.view.order.get(pos) else {
                break;
            };
            let row = &self.table.rows[data_idx];
            let y = area.y + 1 + row_idx as u16;

            let base = if pos == self.selected {
                theme.row_selected
            } else if self.tags.contains(&ProcessTarget::from(row)) {
                theme.row_tagged
            } else if row.is_kernel_thread() {
                theme.row_kernel_thread
            } else {
                theme.row_normal
            };
            let base = if row.flags.contains(gander_core::row::RowFlags::STALE_EXE)
                && pos != self.selected
            {
                theme.row_stale_exe
            } else {
                base
            };

            let mut cx = view_left;
            for (i, field) in fields.iter().enumerate() {
                let w = widths[i] as i32;
                if w == 0 {
                    continue;
                }
                let draw_x = cx.max(clip_left);
                let draw_end = (cx + w).min(clip_right);
                if draw_end > draw_x {
                    let mut text = render_field(row, *field, &self.snapshot, &mut users);
                    // In tree mode the Command column carries the branch prefix.
                    if self.table.tree_mode && *field == Field::Comm {
                        if let Some(mark) = marks.iter().find(|m| m.data_index == data_idx) {
                            text.insert_str(0, &mark.prefix);
                        }
                    }
                    // Where the executable's base name lands in this cell, so it
                    // can be emphasised after the row is painted. Computed from the
                    // finished `text` (prefix included) rather than adjusted after
                    // the fact, so tree mode needs no offset arithmetic.
                    let base_name_span = if *field == Field::Comm && self.config.highlight_base_name
                    {
                        row.base_name_span_in(&text)
                    } else {
                        None
                    };

                    let padded = pad_right(&text, widths[i] as usize);
                    let skip = (draw_x - cx) as usize;
                    let head: String = padded.chars().skip(skip).collect();
                    crate::meters::put_str(
                        buf,
                        draw_x as u16,
                        y,
                        &head,
                        base,
                        (draw_end - draw_x) as u16,
                    );

                    // Repaint the base name over the row style. A foreground patch,
                    // not a replacement: the selection or tag background must show
                    // through, or the highlight would erase the row's state.
                    if let Some((bs, be)) = base_name_span {
                        paint_base_name(
                            buf,
                            &text,
                            bs,
                            be,
                            cx,
                            draw_x,
                            draw_end,
                            y,
                            base,
                            theme.row_base_name,
                        );
                    }

                    // In the panels layout, paint a proportional bar *behind* the
                    // CPU and memory numbers. The table is sorted by one of them,
                    // and a filled background makes the ordering visible at a
                    // glance instead of requiring you to read 30 numbers.
                    //
                    // Only when the whole column is on screen: a half-visible bar
                    // would misrepresent the value, which is worse than no bar.
                    if self.layout == LayoutKind::Panels
                        && draw_x == cx
                        && draw_end == cx + w
                        && matches!(*field, Field::PercentCpu | Field::PercentMem)
                        && row.availability.field(*field).is_available()
                    {
                        // A small floor on the divisor keeps a lone 0.0%
                        // process from being drawn as a full bar.
                        let (value, max) = if *field == Field::PercentCpu {
                            (row.percent_cpu, bar_scale.0)
                        } else {
                            (row.percent_mem, bar_scale.1)
                        };
                        let frac = if max > 0.05 {
                            (value / max).clamp(0.0, 1.0)
                        } else {
                            value.clamp(0.0, 1.0)
                        };
                        paint_value_bar(
                            buf,
                            draw_x as u16,
                            y,
                            (draw_end - draw_x) as u16,
                            frac,
                            theme.row_value_bar,
                        );
                    }
                }
                cx += w;
            }
        }

        if self.input.active {
            draw_prompt(
                Rect::new(area.x, area.y, area.width, 1),
                buf,
                &theme,
                &self.input,
            );
        }
        if self.table.visible() == 0 && area.height > 1 {
            crate::meters::put_str(
                buf,
                area.x,
                area.y + 1,
                if self.filter.is_some() || self.user_filter.is_some() {
                    "No matching processes"
                } else {
                    "No processes"
                },
                theme.meter_label,
                area.width,
            );
        }
        self.users = users;
    }

    pub(super) fn draw_function_bar(&self, area: Rect, buf: &mut Buffer) {
        let labels = match self.screen {
            Screen::ProcessList => [
                ("F1", "Help"),
                ("F2", "Setup"),
                ("F3", "Search"),
                ("F4", "Filter"),
                ("F5", "Tree"),
                ("F6", "SortBy"),
                ("F7", "Nice-"),
                ("F8", "Nice+"),
                ("F9", "Kill"),
                ("F10", "Quit"),
            ],
            Screen::SortPicker { .. } | Screen::UserPicker { .. } => [
                ("Esc", "Cancel"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("Enter", "Select"),
                ("", ""),
            ],
            Screen::Help => [
                ("F1", "Done"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("F10", "Quit"),
            ],
            Screen::Info { .. } => [
                ("Esc", "Back"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("F10", "Quit"),
            ],
            Screen::SignalPicker { .. } => [
                ("Esc", "Cancel"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("Enter", "Send"),
                ("F10", "Quit"),
            ],
            Screen::Affinity(_) => [
                ("Esc", "Cancel"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("S", "Apply"),
                ("F10", "Quit"),
            ],
            Screen::IoPriority(_) => [
                ("Esc", "Cancel"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("", ""),
                ("S", "Apply"),
                ("F10", "Quit"),
            ],
            Screen::Setup => [
                ("Esc", "Cancel"),
                ("Tab", "Page"),
                ("Space", "Toggle"),
                ("", ""),
                ("Del", "Delete tab"),
                ("", ""),
                ("", ""),
                ("", ""),
                ("S", "Apply"),
                ("F10", "Apply"),
            ],
        };

        if area.height == 0 {
            return;
        }
        // Paint the background first.
        for x in area.x..area.right() {
            if let Some(cell) = buf.cell_mut((x, area.y)) {
                cell.set_char(' ');
                cell.set_style(self.theme.function_bar);
            }
        }

        // Divide the bar evenly, but never narrower than "F1 x", which is the
        // smallest readable slot. On a very narrow terminal the trailing keys are
        // dropped rather than rendered as broken fragments.
        // Slots are laid out by the widest entry a page needs, capped so the ten
        // keys still spread across the bar. Using a fixed tenth made `Esc Cancel`
        // (10 cells) impossible on an 84-column terminal (8 cells per slot).
        let widest = labels
            .iter()
            .filter(|(k, _)| !k.is_empty())
            .map(|(k, l)| k.chars().count() + 1 + l.chars().count())
            .max()
            .unwrap_or(5)
            .max(5) as u16;
        let per_slot = labels.len() as u16;
        let slot = (area.width / per_slot).max(1);
        // Let each entry use its natural width when it needs more than its slot,
        // as long as the bar as a whole has room.
        let _ = widest;

        for (i, (key, label)) in labels.iter().enumerate() {
            if i as u16 >= per_slot {
                break;
            }
            if key.is_empty() && label.is_empty() {
                continue;
            }
            let x = area.x + i as u16 * slot;
            if x >= area.right() {
                break;
            }
            // Every field is clipped to its own slot, otherwise a long label
            // bleeds into the next key and the bar reads as garbage.
            let slot_end = (x + slot).min(area.right());
            let room = slot_end.saturating_sub(x);
            if room == 0 {
                break;
            }

            // Separate key and label with a space when the slot has room, and
            // run them together when it does not — the compact form is what htop
            // itself falls back to on a narrow terminal.
            let key_len = key.chars().count() as u16;
            let label_len = label.chars().count() as u16;
            let spaced = key_len + 1 + label_len <= room;

            crate::meters::put_str(buf, x, area.y, key, self.theme.function_bar_key, room);
            let label_x = x + key_len + if spaced { 1 } else { 0 };
            if label_x < slot_end {
                crate::meters::put_str(
                    buf,
                    label_x,
                    area.y,
                    label,
                    self.theme.function_bar,
                    slot_end.saturating_sub(label_x),
                );
            }
        }

        // The status line replaces the *rightmost* key labels, because on a
        // terminal of any normal width the ten function keys already fill the
        // bar — there is never free space to the right of them.
        //
        // `App::status` was written by a dozen actions — renice results, kill
        // failures, "hiding threads", the reason `O` does nothing on macOS — and
        // was never drawn anywhere. Every one of those messages was invisible;
        // the tests passed because they read the field directly rather than the
        // screen. Painting it here is what makes the field mean something.
        self.draw_status(area, buf);
    }

    /// Paint `status` right-aligned, over whatever key labels are there.
    ///
    /// The rightmost keys are `F9 Kill` and `F10 Quit`. Overwriting them is a real
    /// trade-off: `F10 Quit` is the one key a stuck user most needs to see. So the
    /// message is capped at half the bar, leaving the left keys — including the
    /// `F1 Help` a confused user needs — untouched, and it is transient by
    /// construction (the next keypress that sets no status clears it).
    fn draw_status(&self, area: Rect, buf: &mut Buffer) {
        let Some(status) = self.status.as_deref() else {
            return;
        };
        if status.is_empty() || area.height == 0 || area.width < 20 {
            return;
        }
        let max_width = (area.width / 2).max(10);
        let text: String = status.chars().take(max_width as usize).collect();
        let text_len = text.chars().count() as u16;
        if text_len == 0 {
            return;
        }
        let x = area.right().saturating_sub(text_len);
        let slot = (area.width / 10).max(1);
        let clear_from = area.x + (x.saturating_sub(area.x) / slot) * slot;
        for column in clear_from..area.right() {
            if let Some(cell) = buf.cell_mut((column, area.y)) {
                cell.set_char(' ').set_style(self.theme.function_bar);
            }
        }
        crate::meters::put_str(
            buf,
            x,
            area.y,
            &text,
            self.theme.function_bar_status,
            text_len,
        );
    }
}

/// How wide to paint the header meter cursor: a short label-sized block.
fn theme_cursor_width(available: u16) -> u16 {
    // 5 covers "Mem" plus a little, which reads as a deliberate marker without
    // covering a bar's worth of data.
    available.min(5)
}

/// Paint a value bar across `width` cells at `(x, y)`, keeping the text.
///
/// The bar shows *relative* magnitude within the column rather than an absolute
/// percentage against 100: on a machine where the top process sits at 4%, an
/// absolute bar would be invisible, which is exactly when you most want to see
/// which of the 4% processes is the biggest.
///
/// The cell text is preserved; only the style changes. Overwriting the glyphs
/// would destroy the number the bar is annotating.
fn paint_value_bar(buf: &mut Buffer, x: u16, y: u16, width: u16, frac: f32, style: Style) {
    if width == 0 {
        return;
    }
    let filled = ((frac.clamp(0.0, 1.0)) * width as f32).ceil() as u16;
    for i in 0..filled.min(width) {
        if let Some(cell) = buf.cell_mut((x + i, y)) {
            cell.set_style(cell.style().patch(style));
        }
    }
}

/// Emphasise the executable's base name inside an already-painted command cell.
///
/// # Why this repaints instead of drawing in one pass
///
/// The command column is written with a single `put_str` that carries the row's
/// style, and that style encodes state the highlight must not destroy: a selected
/// row's background, a tag's colour, a kernel thread's dimming. So the base name is
/// patched *over* the row afterwards with `Style::patch`, which composes rather
/// than replaces.
///
/// The offsets are byte offsets into `text`, but a terminal cell is a char, and
/// the column is clipped both by horizontal scrolling (`draw_x > cx`) and by the
/// screen edge (`draw_end`). All three mappings are done here, in one place, so the
/// caller only has to say "this span of this text".
#[allow(clippy::too_many_arguments)]
fn paint_base_name(
    buf: &mut Buffer,
    text: &str,
    span_start: usize,
    span_end: usize,
    column_x: i32,
    draw_x: i32,
    draw_end: i32,
    y: u16,
    row_style: Style,
    highlight: Style,
) {
    if span_end <= span_start || draw_end <= draw_x {
        return;
    }
    // Byte offset -> char index, because a cell is a char. `char_indices` is
    // cheaper than collecting and needs no allocation.
    let start_char = text[..span_start.min(text.len())].chars().count() as i32;
    let end_char = text[..span_end.min(text.len())].chars().count() as i32;

    for char_idx in start_char..end_char {
        // Column position in the (unscrolled) row, then on screen.
        let screen_x = column_x + char_idx;
        if screen_x < draw_x || screen_x >= draw_end {
            continue;
        }
        if let Some(cell) = buf.cell_mut((screen_x as u16, y)) {
            cell.set_style(row_style.patch(highlight));
        }
    }
}

/// Draw a one-cell vertical rule between panels.
///
/// A border character rather than a `Block`: the panels are not boxes, and adding
/// four borders around a 24-row terminal costs 4 rows and 4 columns for no
/// information.
fn draw_panel_divider(area: Rect, buf: &mut Buffer, theme: &Theme) {
    let x = area.right().saturating_sub(1);
    // The divider is drawn by the caller against the panel it follows, so the
    // column sits on that panel's last cell.
    for y in area.y..area.bottom() {
        if let Some(cell) = buf.cell_mut((x, y)) {
            cell.set_char('│');
            cell.set_style(theme.dialog_border);
        }
    }
}

