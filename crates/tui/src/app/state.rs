use super::*;

/// Which screen has focus. htop's `Panel` stack becomes this enum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    ProcessList,
    Help,
    Info {
        title: String,
        lines: Vec<String>,
        scroll: usize,
    },
    SignalPicker {
        cursor: usize,
    },
    Setup,
    SortPicker {
        cursor: usize,
    },
    UserPicker {
        cursor: usize,
        query: String,
        owners: Vec<(Option<u32>, String)>,
    },
    /// `a`: the CPU affinity mask of one process.
    Affinity(crate::panels::AffinityPanel),
    /// `i`: the I/O priority of one process.
    IoPriority(crate::panels::IoPriorityPanel),
}

/// Which screen arrangement is in use.
///
/// `Panels` is the default and the reason this fork exists: a vertical system
/// column and a persistent inspector, so the process table is not the only thing
/// on screen that has to share vertical space with the meters.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LayoutKind {
    Panels,
    Htop,
}

impl LayoutKind {
    pub fn from_config(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "htop" | "classic" => LayoutKind::Htop,
            _ => LayoutKind::Panels,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LayoutKind::Panels => "panels",
            LayoutKind::Htop => "htop",
        }
    }

    pub(super) fn next(self) -> Self {
        match self {
            LayoutKind::Panels => LayoutKind::Htop,
            LayoutKind::Htop => LayoutKind::Panels,
        }
    }
}

/// What the runtime should do after an update.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Reaction {
    Continue,
    /// Recompute sort/filter/tree.
    Reorder,
    /// Take a new sample immediately.
    Recalc,
    Quit,
}

/// Where the cursor sits during text input.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub active: bool,
    pub buffer: String,
    pub kind: InputKind,
    /// How far back into the history the buffer currently is.
    ///
    /// `0` means "the live buffer, not a recalled entry". Up/Down walk it, and
    /// any character typed resets it to 0 — otherwise editing a recalled entry
    /// and then pressing Up again would jump from a stale position.
    pub history_cursor: usize,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum InputKind {
    #[default]
    None,
    Search,
    Filter,
}

pub struct App {
    pub screen: Screen,
    pub table: ProcTable,
    pub snapshot: SystemSnapshot,
    pub theme: Theme,
    pub config: Config,
    pub meters: Vec<Box<dyn Meter>>,
    pub selected: usize,
    /// First visible row (index into `table.view.order`).
    pub offset: usize,
    /// How far the table is scrolled left, in cells.
    ///
    /// Only meaningful while the table is wider than the screen, which happens
    /// when a command line does not fit: `column_widths` widens the last column
    /// to the longest value on screen. Clamped into range by `draw_table` and
    /// `scroll_columns`.
    pub h_offset: u16,
    /// Total table width and visible width from the last drawn frame.
    ///
    /// Kept so `scroll_columns` can say whether there is anything further right
    /// before it starts reporting a scroll, and so `Left` can restore the
    /// columns the user scrolled past.
    pub(super) last_total_width: u16,
    pub(super) last_area_width: u16,
    /// Body height of the last rendered frame, so paging and scroll-following
    /// know how much room they have. Zero until the first draw.
    pub viewport: usize,
    /// uid -> name cache, so the USER column does not print numbers.
    pub users: gander_core::users::Users,
    /// When set, only this uid's processes are listed.
    pub user_filter: Option<u32>,
    /// Set while the `F2` screen is open.
    pub setup: Option<crate::setup::Setup>,
    /// The combined visibility predicate (text filter, user, kernel threads).
    /// Kept in sync by `refresh_visibility`.
    pub(super) visibility: gander_core::table::Visibility,
    pub tags: std::collections::HashSet<ProcessTarget>,
    /// Frozen when a process-action dialog opens; samples must not retarget it.
    pub(super) action_targets: Vec<ProcessTarget>,
    pub filter: Option<Filter>,
    pub input: Input,
    pub command_column_interactive: bool,
    pub quit: bool,
    pub status: Option<String>,
    /// Display mode per meter, parallel to `meters`.
    ///
    /// htop's setup screen changes only the meter under the cursor, so the mode
    /// cannot be a single app-wide value.
    pub meter_modes: Vec<MeterMode>,
    /// Aggregate CPU history for the panels layout's sparkline.
    ///
    /// The meters keep their own history for graph mode, but the panels layout
    /// does not use a `CpuMeter` at all, so it needs its own series.
    pub cpu_history: std::collections::VecDeque<f32>,
    /// Index of the header meter that `I` and the arrow keys act on.
    ///
    /// htop changes the mode of the meter *under the cursor*; a global mode made
    /// `I` flip the whole header at once, which is not the same feature.
    pub meter_cursor: usize,
    /// Which screen arrangement is active.
    pub layout: LayoutKind,
    /// Which config entry each meter was built from, parallel to `meters`.
    pub meter_sources: Vec<meters_impl::MeterSource>,
    /// The mode applied to meters added later, and the fallback for `I` when no
    /// meter is selected.
    pub meter_mode: MeterMode,
    pub pending_g: bool,
    /// Recalled search terms (`F3` / `/`), newest last.
    pub search_history: gander_config::history::History,
    /// Recalled filter terms (`F4` / `\`), newest last.
    pub filter_history: gander_config::history::History,
    /// Where history is read from and written to.
    pub history_dir: std::path::PathBuf,
    pub(super) collapsed: std::collections::HashSet<(u64, u64)>,
    pub(super) header_regions: Vec<(Rect, Field)>,
    pub(super) command_source: Option<String>,
    pub(super) command_width: u16,
    pub(super) info_viewport: usize,
}
