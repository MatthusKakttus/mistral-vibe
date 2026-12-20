//! Bottom-bar fitting: each segment's forms, widest first, and the order they shrink in.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::footer_gauge::{context_forms, usage_forms, weekly_forms, Usage};

/// Between the gauges.
pub const GAUGE_SEP: &str = " · ";
/// The cwd shrinks to `…/` and its last component, at most this many cells, once the gauges are levels.
const CWD_FLOOR: usize = 16;

/// What a footer part means, mapped to a style by the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Muted,
    /// A gauge's fill on its track, then the same nearing and at the end of the allowance.
    Gauge,
    GaugeWarn,
    GaugeAlarm,
    /// The same fills on the part of the track the month has already used up.
    GaugeLapsed,
    GaugeWarnLapsed,
    GaugeAlarmLapsed,
}

impl Tone {
    /// This gauge tone on the darker, elapsed part of the track.
    pub fn lapsed(self) -> Self {
        match self {
            Tone::Gauge => Tone::GaugeLapsed,
            Tone::GaugeWarn => Tone::GaugeWarnLapsed,
            Tone::GaugeAlarm => Tone::GaugeAlarmLapsed,
            tone => tone,
        }
    }
}

/// One rendering of a segment: styled parts painted side by side.
pub type Form = Vec<(String, Tone)>;

#[derive(Clone, Copy)]
enum Slot {
    Weekly,
    Usage,
    Context,
}

impl Slot {
    /// The segment's position in `fit`'s array.
    fn index(self) -> usize {
        match self {
            Slot::Weekly => 0,
            Slot::Usage => 1,
            Slot::Context => 2,
        }
    }
}

/// Each step moves one segment to its next narrower form; a segment past its last form is hidden.
/// The gauges turn from bars to one-cell levels, then lose their numbers, but never hide.
const LADDER: [Slot; 6] = [
    Slot::Context,
    Slot::Weekly,
    Slot::Usage,
    Slot::Context,
    Slot::Weekly,
    Slot::Usage,
];
/// The steps taken before the cwd shortens: the gauges turn into levels.
const BEFORE_CWD: usize = 3;

pub struct Inputs<'a> {
    pub width: usize,
    pub cwd: &'a str,
    /// Width of a leading hint before the cwd (e.g. `← sessions · `); dropped first when narrow.
    pub lead: usize,
    /// The quit hint's width; it replaces the cwd and never shrinks.
    pub quit: Option<usize>,
    pub tokens: (u64, u64),
    /// No reading since a compaction reset it.
    pub context_unmeasured: bool,
    pub usage: Option<Usage>,
    pub weekly: Option<Usage>,
}

/// The chosen forms; an empty form or string is hidden.
#[derive(Debug, Default)]
pub struct Fitted {
    /// Paint the leading hint before the cwd.
    pub lead: bool,
    pub cwd: String,
    pub context: Form,
    pub usage: Form,
    pub weekly: Form,
}

struct Segment {
    forms: Vec<Form>,
    at: usize,
}

impl Segment {
    fn new(forms: Vec<Form>) -> Self {
        Self { forms, at: 0 }
    }
    fn current(&self) -> Form {
        self.forms.get(self.at).cloned().unwrap_or_default()
    }
    fn width(&self) -> usize {
        self.forms
            .get(self.at)
            .map_or(0, |form| form.iter().map(|(text, _)| text.width()).sum())
    }
}

pub fn fit(inputs: Inputs) -> Fitted {
    let quit = inputs.quit.is_some();
    let mut segments = [
        Segment::new(weekly_forms(inputs.weekly)),
        Segment::new(usage_forms(inputs.usage)),
        Segment::new(context_forms(inputs.tokens, inputs.context_unmeasured)),
    ];
    let cwd_full = inputs.quit.unwrap_or_else(|| inputs.cwd.width());
    let floor = if quit {
        cwd_full
    } else {
        cwd_full.min(cwd_floor(inputs.cwd))
    };
    let mut ladder = LADDER.iter();
    for slot in ladder.by_ref().take(BEFORE_CWD) {
        if total(&segments, cwd_full) <= inputs.width {
            break;
        }
        segments[slot.index()].at += 1;
    }
    while total(&segments, floor) > inputs.width {
        let Some(slot) = ladder.next() else { break };
        segments[slot.index()].at += 1;
    }
    // The leading hint never shrinks a gauge, drops when there is no cwd, and never pushes the cwd past its floor.
    let lead = if !quit
        && cwd_full > 0
        && inputs.lead > 0
        && total(&segments, inputs.lead + floor) <= inputs.width
    {
        inputs.lead
    } else {
        0
    };
    let cwd_width = (1..=cwd_full)
        .rev()
        .find(|&cells| total(&segments, lead + cells) <= inputs.width)
        .unwrap_or(0);
    let [weekly, usage, context] = segments.map(|segment| segment.current());
    Fitted {
        lead: lead > 0,
        cwd: if quit {
            String::new()
        } else {
            elide_path(inputs.cwd, cwd_width)
        },
        context,
        usage,
        weekly,
    }
}

/// The whole row's cells with a `cwd`-cell cwd: left side, one-cell spacer, right side.
fn total(segments: &[Segment; 3], cwd: usize) -> usize {
    let gauges = segments.each_ref().map(Segment::width);
    let shown = gauges.iter().filter(|width| **width > 0).count();
    let right = gauges.iter().sum::<usize>() + GAUGE_SEP.width() * shown.saturating_sub(1);
    cwd + right + usize::from(cwd > 0 && right > 0)
}

/// The cwd's narrowest clean form, `…/` and its last component, in cells.
fn cwd_floor(cwd: &str) -> usize {
    let tail = cwd
        .rfind(['/', '\\'])
        .map_or(cwd.width(), |at| 1 + cwd[at..].width());
    tail.min(CWD_FLOOR)
}

/// Fit `path` in `width` cells keeping its end: `…` and the last whole words or components, else `…` and the tail.
pub fn elide_path(path: &str, width: usize) -> String {
    if path.width() <= width {
        return path.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let cuts = path.char_indices().filter_map(|(at, c)| match c {
        '/' | '\\' => Some(at),
        '-' | '_' | ' ' => Some(at + 1),
        _ => None,
    });
    if let Some(at) = cuts
        .filter(|&at| at < path.len())
        .find(|&at| path[at..].width() < width)
    {
        return format!("…{}", &path[at..]);
    }
    let mut tail = Vec::new();
    let mut used = 1;
    for grapheme in path.graphemes(true).rev() {
        used += grapheme.width();
        if used > width {
            break;
        }
        tail.push(grapheme);
    }
    tail.reverse();
    format!("…{}", tail.concat())
}
