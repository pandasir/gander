use super::*;

/// A memory meter that keeps the whole breakdown, not just used/total.
///
/// The bar is drawn from the platform's memory-class list, so the bar and the
/// `used/total` label cannot disagree — the previous hand-rolled formula did
/// exactly that (`docs/PORTABILITY.md`).
pub struct MemoryMeter {
    pub(super) value: f32,
    text: String,
    segments: Vec<Segment>,
    history: VecDeque<f32>,
}

impl MemoryMeter {
    pub fn new() -> Self {
        Self {
            value: 0.0,
            text: String::new(),
            segments: Vec::with_capacity(6),
            history: VecDeque::with_capacity(crate::meters::GRAPH_HISTORY),
        }
    }
}

impl Default for MemoryMeter {
    fn default() -> Self {
        Self::new()
    }
}

/// Default palette for color slots 0..=5, overridden by the theme at render time.
fn slot_color(slot: u8) -> ratatui::style::Color {
    match slot {
        0 => ratatui::style::Color::Red,
        1 => ratatui::style::Color::Green,
        2 => ratatui::style::Color::Magenta,
        3 => ratatui::style::Color::Blue,
        4 => ratatui::style::Color::Yellow,
        _ => ratatui::style::Color::Black,
    }
}

impl Meter for MemoryMeter {
    fn name(&self) -> &'static str {
        "Memory"
    }

    fn min_width(&self) -> u16 {
        10
    }

    fn history(&self) -> Option<&VecDeque<f32>> {
        Some(&self.history)
    }

    fn sample(&mut self, snapshot: &SystemSnapshot) {
        let mem = &snapshot.mem;
        self.value = snapshot.mem_usage();
        self.text = format!("{}/{}", bytes_human(mem.used), bytes_human(mem.total));

        // Build the bar straight from the platform's class list. Classes flagged
        // `counts_as_cache` are drawn as well (htop shows cached memory by
        // default) but they are not part of `used`.
        let mut segs = Vec::with_capacity(mem.classes.len());
        for class in &mem.classes {
            if class.bytes == 0 || mem.total == 0 {
                continue;
            }
            segs.push(Segment {
                value: class.bytes as f32 / mem.total as f32,
                color: slot_color(class.color_slot),
            });
        }
        self.segments = segs;

        if self.history.len() == crate::meters::GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(self.value);
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if mode == MeterMode::Graph {
            crate::meters::draw_graph(buf, area, &self.history, theme, 1.0);
            return;
        }
        // Recolor on render so a theme change applies without a new sample.
        let mut segs = self.segments.clone();
        for (i, seg) in segs.iter_mut().enumerate() {
            seg.color = theme.memory_slot(i as u8);
        }
        labelled_bar("Mem", self.value, &self.text, &segs, area, buf, theme, mode);
    }
}

// ---------------------------------------------------------------------------
// Swap
// ---------------------------------------------------------------------------

simple_meter!(
    /// Swap usage.
    SwapMeter,
    "Swap",
    10,
    |this: &mut Self, snap: &SystemSnapshot| {
        this.value = snap.swap_usage();
        this.text = format!(
            "{}/{}",
            bytes_human(snap.swap.used),
            bytes_human(snap.swap.total)
        );
    },
    |this: &Self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode| {
        let segs = [
            Segment { value: this.value, color: theme.swap_used },
            Segment { value: 1.0 - this.value, color: theme.swap_free },
        ];
        labelled_bar("Swp", this.value, &this.text, &segs, area, buf, theme, mode);
    }
);

// ---------------------------------------------------------------------------
// zram
// ---------------------------------------------------------------------------

/// Compressed RAM block devices (`zram`).
///
/// zram is a swap device backed by compressed RAM rather than by a disk. The
/// useful facts are how much was pushed into it and how much RAM that cost: a 4:1
/// ratio means 4 GB of swap is occupying 1 GB of memory. Printing only the
/// compressed figure would understate what is stored; printing only the
/// uncompressed one would overstate what it costs.
pub struct ZramMeter {
    text: String,
    pub(super) value: f32,
    /// Compressed bytes divided by physical memory, for the bar.
    ratio_of_ram: f32,
    orig: u64,
    compressed: u64,
    present: bool,
    history: VecDeque<f32>,
}

impl ZramMeter {
    pub fn new() -> Self {
        Self {
            text: String::from("n/a here"),
            value: 0.0,
            ratio_of_ram: 0.0,
            orig: 0,
            compressed: 0,
            present: false,
            history: VecDeque::with_capacity(GRAPH_HISTORY),
        }
    }
}

impl Default for ZramMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for ZramMeter {
    fn name(&self) -> &'static str {
        "Zram"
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
        self.present = snapshot.zram.present();
        if !self.present {
            self.text = String::from("n/a here");
            self.value = 0.0;
            self.ratio_of_ram = 0.0;
            self.orig = 0;
            self.compressed = 0;
        } else {
            let orig = snapshot.zram.orig_total();
            let compr = snapshot.zram.compr_total();
            self.orig = orig;
            self.compressed = compr;
            self.text = format!(
                "{} → {} ({:.1}x)",
                bytes_human(orig),
                bytes_human(compr),
                snapshot.zram.ratio()
            );
            // The bar shows how much physical memory the pool occupies, not the
            // compression ratio: the ratio is in the text, and a bar of "3.2x"
            // has no natural scale.
            self.value = if snapshot.mem.total > 0 {
                (compr as f32 / snapshot.mem.total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            self.ratio_of_ram = self.value;
        }
        if self.history.len() == GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(self.value);
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if mode == MeterMode::Graph {
            draw_graph(buf, area, &self.history, theme, 1.0);
            return;
        }
        let segments = [Segment {
            value: self.value,
            color: theme.zram_orig,
        }];
        labelled_bar(
            "Zram", self.value, &self.text, &segments, area, buf, theme, mode,
        );
    }
}

// ---------------------------------------------------------------------------
// zswap
// ---------------------------------------------------------------------------

/// The zswap pool.
///
/// zswap sits in front of the swap device: pages on their way out are compressed
/// into a RAM pool first, and only spill to disk when the pool is full. The
/// interesting figure is therefore not "how much is in it" (that only grows) but
/// how full the pool is relative to its ceiling, which is what decides whether
/// swapping will hit the disk.
///
/// The ceiling comes from `max_pool_percent` (a percentage of physical memory).
/// When that parameter is unreadable the bar scales against the largest pool size
/// seen, the same way the throughput meters scale, rather than against a fixed
/// guess.
pub struct ZswapMeter {
    text: String,
    pub(super) value: f32,
    used: u64,
    max: u64,
    present: bool,
    history: VecDeque<f32>,
}

impl ZswapMeter {
    pub fn new() -> Self {
        Self {
            text: String::from("n/a here"),
            value: 0.0,
            used: 0,
            max: 0,
            present: false,
            history: VecDeque::with_capacity(GRAPH_HISTORY),
        }
    }
}

impl Default for ZswapMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for ZswapMeter {
    fn name(&self) -> &'static str {
        "Zswap"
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
        let mem = &snapshot.mem;
        // "Present" means the pool is switched on *and* has been used. A kernel
        // with zswap compiled in but disabled reports `Zswap: 0`, and a meter for
        // that is a permanent empty bar — the same reasoning that makes `DiskIO`
        // say `n/a here` on macOS.
        self.present = mem.zswap > 0 || mem.zswap_max > 0;
        if !self.present {
            self.text = String::from("n/a here");
            self.value = 0.0;
            self.used = 0;
            self.max = 0;
        } else {
            self.used = mem.zswap;
            self.max = mem.zswap_max;
            self.text = if self.max > 0 {
                format!("{}/{}", bytes_human(self.used), bytes_human(self.max))
            } else {
                bytes_human(self.used).to_string()
            };
            // Against the pool ceiling when it is known, so the bar answers
            // "will the next page spill to disk?". Without a ceiling, against
            // physical memory, which at least gives the bar a meaning.
            let ceiling = if self.max > 0 { self.max } else { mem.total };
            self.value = if ceiling > 0 {
                (self.used as f32 / ceiling as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        if self.history.len() == GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(self.value);
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if mode == MeterMode::Graph {
            draw_graph(buf, area, &self.history, theme, 1.0);
            return;
        }
        let segments = [
            Segment {
                value: self.value,
                color: theme.zswap_used,
            },
            Segment {
                value: 1.0 - self.value,
                color: theme.zswap_free,
            },
        ];
        labelled_bar(
            "Zswap", self.value, &self.text, &segments, area, buf, theme, mode,
        );
    }
}

// ---------------------------------------------------------------------------
// Huge pages
// ---------------------------------------------------------------------------

/// Huge page allocation.
///
/// Huge pages are pre-reserved at boot (or at runtime through `nr_hugepages`) and
/// cannot be used for anything else, so a machine that reserved 2 GB of them is
/// missing 2 GB whether or not a process is using them. The meter shows
/// `used/total`, which is the figure that answers "is the reservation working".
pub struct HugePagesMeter {
    text: String,
    pub(super) value: f32,
    present: bool,
    history: VecDeque<f32>,
}

impl HugePagesMeter {
    pub fn new() -> Self {
        Self {
            text: String::from("n/a here"),
            value: 0.0,
            present: false,
            history: VecDeque::with_capacity(GRAPH_HISTORY),
        }
    }
}

impl Default for HugePagesMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl Meter for HugePagesMeter {
    fn name(&self) -> &'static str {
        "HugePages"
    }

    fn min_width(&self) -> u16 {
        14
    }

    fn column(&self) -> crate::meters::HeaderColumn {
        crate::meters::HeaderColumn::Right
    }

    fn history(&self) -> Option<&VecDeque<f32>> {
        Some(&self.history)
    }

    fn sample(&mut self, snapshot: &SystemSnapshot) {
        let mem = &snapshot.mem;
        self.present = mem.huge_pages_configured();
        if !self.present {
            // No huge pages reserved: the feature is compiled in but nothing is
            // set aside, and a permanent `0/0` bar would look broken rather than
            // absent.
            self.text = String::from("n/a here");
            self.value = 0.0;
        } else {
            let used = mem.huge_used_bytes();
            let total = mem.huge_total_bytes();
            self.text = format!("{}/{}", bytes_human(used), bytes_human(total));
            self.value = if total > 0 {
                (used as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        if self.history.len() == GRAPH_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(self.value);
    }

    fn render(&mut self, area: Rect, buf: &mut Buffer, theme: &Theme, mode: MeterMode) {
        if mode == MeterMode::Graph {
            draw_graph(buf, area, &self.history, theme, 1.0);
            return;
        }
        let segments = [Segment {
            value: self.value,
            color: theme.huge_used,
        }];
        labelled_bar(
            "HugePages",
            self.value,
            &self.text,
            &segments,
            area,
            buf,
            theme,
            mode,
        );
    }
}
