use super::*;

pub struct LoadMeter {
    load: [f64; 3],
    history: VecDeque<f32>,
    max: f32,
}

impl LoadMeter {
    pub fn new() -> Self {
        Self {
            load: [0.0; 3],
            history: VecDeque::new(),
            max: 1.0,
        }
    }
}

impl Default for LoadMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for LoadMeter {
    fn name(&self) -> &'static str {
        "LoadAverage"
    }

    fn min_width(&self) -> u16 {
        18
    }

    fn column(&self) -> crate::meters::HeaderColumn {
        crate::meters::HeaderColumn::Right
    }

    fn history(&self) -> Option<&VecDeque<f32>> {
        Some(&self.history)
    }

    fn sample(&mut self, snapshot: &SystemSnapshot) {
        self.load = snapshot.load;
        let cores = snapshot.cpu_count().max(1) as f32;
        if self.load[0] as f32 > self.max {
            self.max = self.load[0] as f32;
        }
        if self.history.len() == GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history
            .push_back((self.load[0] as f32 / cores).clamp(0.0, 1.0));
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if mode == MeterMode::Graph {
            let max = self.max.max(1.0);
            draw_graph(buf, area, &self.history, theme, 1.0);
            let _ = max;
            return;
        }
        let text = format!(
            "{:.2} {:.2} {:.2}",
            self.load[0], self.load[1], self.load[2]
        );
        put_str(buf, area.x, area.y, "Load", theme.meter_label, 5);
        put_str(
            buf,
            area.x + 5,
            area.y,
            &text,
            theme.meter_value,
            area.width.saturating_sub(5),
        );
    }
}

// ---------------------------------------------------------------------------
// Network and disk throughput
// ---------------------------------------------------------------------------

/// Which counters a [`ThroughputMeter`] reports.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ThroughputKind {
    Net,
    Disk,
}

/// Two-direction throughput meter, shared by `NetworkIO` and `DiskIO`.
///
/// # Why this is a rate and not a counter
///
/// The kernel exposes cumulative byte counters. A meter showing `1.9 GB` would
/// answer "how much has this machine ever transferred", which nobody asks; the
/// question is "what is it doing now". So the sampler keeps the previous
/// counters and this meter renders the delta over the measured interval.
///
/// The bar is scaled against a *moving* ceiling rather than a fixed one: a 1
/// Gbit link and a 100 Mbit link differ by an order of magnitude, and a bar
/// pinned to 1 Gbit would show an idle-looking sliver on the slower one. The
/// ceiling is the largest combined rate seen so far, so the bar is comparable
/// across ticks and still readable at any link speed.
///
/// Text mode names both directions, because "3.2 M/s" alone does not say whether
/// that is a download or a backup.


/// Process-count summary with several lengths, so a narrow header does not clip
/// a word in half.
pub struct TasksMeter {
    tasks: TaskStats,
    verbose: String,
    medium: String,
    terse: String,
    value: f32,
    history: VecDeque<f32>,
}

impl TasksMeter {
    pub fn new() -> Self {
        Self {
            tasks: TaskStats::default(),
            verbose: String::from("-"),
            medium: String::from("-"),
            terse: String::from("-"),
            value: 0.0,
            history: VecDeque::with_capacity(crate::meters::GRAPH_HISTORY),
        }
    }
}

impl Default for TasksMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for TasksMeter {
    fn name(&self) -> &'static str {
        "Tasks"
    }

    fn min_width(&self) -> u16 {
        16
    }

    fn column(&self) -> crate::meters::HeaderColumn {
        crate::meters::HeaderColumn::Right
    }

    fn history(&self) -> Option<&VecDeque<f32>> {
        Some(&self.history)
    }

    fn sample(&mut self, snapshot: &SystemSnapshot) {
        let tasks = &snapshot.tasks;
        self.tasks = *tasks;
        self.verbose = task_summary(tasks);
        self.medium = task_summary_medium(tasks);
        self.terse = tasks.total.to_string();
        let total_tasks = tasks.total + tasks.threads + tasks.kernel_threads;
        self.value = if total_tasks > 0 {
            tasks.running as f32 / total_tasks as f32
        } else {
            0.0
        };
        if self.history.len() == crate::meters::GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(self.value);
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, _mode: MeterMode) {
        put_str(
            buf,
            area.x,
            area.y,
            "Tasks: ",
            theme.meter_label,
            area.width.min(7),
        );
        // Only the rendered width is known here, so pick the longest variant that
        // fits instead of letting `put_str` cut a word in half.
        let room = area.width.saturating_sub(7) as usize;
        if self.verbose.len() <= room {
            let tasks = self.tasks;
            let line = Line::from(vec![
                Span::styled(tasks.total.to_string(), theme.meter_label),
                Span::styled(", ", theme.meter_label),
                Span::styled(
                    format!("{} thr", tasks.threads),
                    theme.meter_value.fg(theme.cpu_normal),
                ),
                Span::styled(", ", theme.meter_label),
                Span::styled(
                    format!("{} kthr", tasks.kernel_threads),
                    theme.row_kernel_thread,
                ),
                Span::styled("; ", theme.meter_label),
                Span::styled(
                    tasks.running.to_string(),
                    theme.meter_value.fg(theme.cpu_normal),
                ),
                Span::styled(" running", theme.meter_label),
            ]);
            buf.set_line(area.x + 7, area.y, &line, room as u16);
            return;
        }
        let text = self.text_for_width(room);
        put_str(
            buf,
            area.x + 7,
            area.y,
            &text,
            theme.meter_value,
            room as u16,
        );
    }
}

impl TasksMeter {
    /// Shorten the summary to fit `width` columns.
    pub(super) fn text_for_width(&self, width: usize) -> String {
        if self.verbose.len() <= width {
            return self.verbose.clone();
        }
        if self.medium.len() <= width {
            return self.medium.clone();
        }
        if self.terse.len() <= width {
            return self.terse.clone();
        }
        // Last resort: just the number.
        self.terse
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_string()
    }
}

/// htop's text layout, without the `Tasks: ` caption.
pub fn task_summary(tasks: &gander_core::system::TaskStats) -> String {
    format!(
        "{}, {} thr, {} kthr; {} running",
        tasks.total, tasks.threads, tasks.kernel_threads, tasks.running
    )
}

/// Preserve the running count when the full htop summary cannot fit.
pub fn task_summary_medium(tasks: &gander_core::system::TaskStats) -> String {
    format!("{}; {} running", tasks.total, tasks.running)
}

// ---------------------------------------------------------------------------
// Clock / date
// ---------------------------------------------------------------------------

simple_meter!(
    /// Wall-clock time.
    ClockMeter,
    "Clock",
    8,
    |this: &mut Self, _snap: &SystemSnapshot| {
        this.text = local_clock();
    },
    |this: &Self, area: Rect, buf: &mut Buffer, theme: &Theme, _mode: MeterMode| {
        put_str(buf, area.x, area.y, &this.text, theme.meter_value, area.width);
    }
);

simple_meter!(
    /// Date.
    DateMeter,
    "Date",
    10,
    |this: &mut Self, _snap: &SystemSnapshot| {
        this.text = local_date();
    },
    |this: &Self, area: Rect, buf: &mut Buffer, theme: &Theme, _mode: MeterMode| {
        put_str(buf, area.x, area.y, &this.text, theme.meter_value, area.width);
    }
);

simple_meter!(
    /// Hostname.
    HostnameMeter,
    "Hostname",
    10,
    |this: &mut Self, _snap: &SystemSnapshot| {
        if this.text.is_empty() {
            this.text = hostname();
        }
    },
    |this: &Self, area: Rect, buf: &mut Buffer, theme: &Theme, _mode: MeterMode| {
        put_str(buf, area.x, area.y, "Host", theme.meter_label, 5);
        put_str(buf, area.x + 5, area.y, &this.text, theme.meter_value, area.width.saturating_sub(5));
    }
);

// ---------------------------------------------------------------------------
// PSI pressure
// ---------------------------------------------------------------------------

/// Pressure stall information (`PSI`).
///
/// # Why this is not just another CPU bar
///
/// CPU% and load average say how *busy* the machine is, not whether it is
/// struggling. A box pinned at 90 % CPU with nothing queued is working well; a box
/// at 30 % CPU whose `io full` average is 40 % is making every process wait on the
/// disk, and neither CPU% nor load average shows it. PSI is the kernel's own
/// account of lost time, and it is the only figure that separates the two.
///
/// The meter draws `some` and, where the file provides it, `full`, because they
/// answer different questions: `some` is "at least one task was waiting", `full`
/// is "nothing could run at all". Both lines exist for every resource on current
/// kernels; `has_full` comes from the file rather than from a table of assumptions
/// about which resources have one.
///
/// Unavailable everywhere except Linux 4.20+ with `CONFIG_PSI=y`, and it says so
/// rather than drawing four empty bars that look like an idle machine.
pub struct PsiMeter {
    rows: [PsiRow; 4],
    /// Whether the snapshot last seen carried PSI at all.
    available: bool,
}

/// One drawn row of the PSI meter.
struct PsiRow {
    label: &'static str,
    some: f32,
    full: f32,
    has_full: bool,
    present: bool,
}

impl PsiRow {
    const fn empty(label: &'static str) -> Self {
        Self {
            label,
            some: 0.0,
            full: 0.0,
            has_full: false,
            present: false,
        }
    }
}

impl PsiMeter {
    pub fn new() -> Self {
        Self {
            rows: [
                PsiRow::empty("CPU"),
                PsiRow::empty("MEM"),
                PsiRow::empty("IO"),
                PsiRow::empty("IRQ"),
            ],
            available: false,
        }
    }

    /// Colour band for a pressure percentage.
    ///
    /// Deliberately not linear across the whole range: PSI values are small in
    /// normal operation (a healthy desktop sits below 1 %), so the interesting
    /// information is concentrated in the low end. 10 % and 40 % are the two
    /// thresholds worth a colour change.
    fn band(theme: &Theme, percent: f32) -> ratatui::style::Color {
        if percent >= 40.0 {
            theme.psi_high
        } else if percent >= 10.0 {
            theme.psi_mid
        } else {
            theme.psi_low
        }
    }
}

impl Default for PsiMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for PsiMeter {
    fn name(&self) -> &'static str {
        "PSI"
    }

    fn min_width(&self) -> u16 {
        10
    }

    /// Four rows: one per resource.
    ///
    /// Stacked rather than side by side because the four resources are read as a
    /// group — "which one is stalling this machine" is the question, and a
    /// single-row layout would have to abbreviate them into unreadable columns.
    fn rows(&self, _width: u16) -> u16 {
        4
    }

    fn sample(&mut self, snapshot: &SystemSnapshot) {
        let Some(psi) = snapshot.psi else {
            self.available = false;
            for row in &mut self.rows {
                *row = PsiRow::empty(row.label);
            }
            return;
        };
        self.available = psi.any_present();
        for (row, (label, resource)) in self.rows.iter_mut().zip(psi.rows()) {
            row.label = label;
            row.present = resource.present;
            // The 10-second average, not the instantaneous figure: these are
            // already smoothed by the kernel, and the 10 s window is the one that
            // describes "what the machine is doing" rather than "what it did this
            // instant". The 60 s and 300 s averages are for spotting a trend, which
            // a header meter is the wrong shape for.
            row.some = resource.some.avg10;
            row.full = resource.full.avg10;
            row.has_full = resource.has_full;
        }
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if !self.available {
            put_str(
                buf,
                area.x,
                area.y,
                "PSI n/a here",
                theme.meter_label,
                area.width,
            );
            return;
        }

        let width = area.width as usize;
        for (i, row) in self.rows.iter().enumerate() {
            let y = area.y + i as u16;
            if y >= area.bottom() {
                break;
            }
            if !row.present {
                put_str(buf, area.x, y, row.label, theme.meter_label, 4);
                put_str(
                    buf,
                    area.x + 4,
                    y,
                    "-",
                    theme.meter_value,
                    area.width.saturating_sub(4),
                );
                continue;
            }

            // Text mode has to fit twice the numbers in the same four rows, so it
            // shows `some` only; `full` is the second number in bar mode, where
            // the bar itself carries the magnitude.
            let text = if mode == MeterMode::Text || !row.has_full {
                format!("{:>5.1}%", row.some)
            } else {
                format!("{:>5.1}%", row.full)
            };
            put_str(buf, area.x, y, row.label, theme.meter_label, 4);

            let tail = text.len() as u16;
            let bar_x = area.x + 4;
            let bar_w = area.width.saturating_sub(4).saturating_sub(tail + 1);

            if mode == MeterMode::Bar && bar_w > 0 {
                // `some` fills the bar; `full` is drawn on top of it in a brighter
                // band. A single segment would have to pick one of the two
                // questions to answer, and the pair is what makes the reading
                // meaningful: high `some` with low `full` is contention, high
                // `full` is a stall.
                let some = (row.some / 100.0).clamp(0.0, 1.0);
                let full = (row.full / 100.0).clamp(0.0, 1.0);
                let segments = [
                    Segment {
                        value: some,
                        color: Self::band(theme, row.some),
                    },
                    Segment {
                        value: full,
                        color: theme.psi_high,
                    },
                ];
                draw_segments(buf, bar_x, y, bar_w, &segments, theme.bar_background, '|');
            }

            let x = area.right().saturating_sub(tail);
            put_str(buf, x, y, &text, theme.meter_value, tail);
            let _ = width;
        }
    }
}

// ---------------------------------------------------------------------------
