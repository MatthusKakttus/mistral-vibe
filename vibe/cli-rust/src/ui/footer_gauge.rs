//! Footer gauges: the context window, the monthly Vibe Code usage and a plan's weekly quota, as bars on a track.

use crate::utils::text::format_compact_count;

use super::footer_fit::{Form, Tone};

/// Cells of a wide gauge; each holds eight steps.
pub const BAR_CELLS: usize = 6;
const EIGHTHS: [&str; 8] = ["▏", "▎", "▍", "▌", "▋", "▊", "▉", "█"];
const LEVELS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// Without pay-as-you-go the usage fill warns, then alarms, as the allowance runs out.
const WARN_AT: f64 = 75.0;
const ALARM_AT: f64 = 90.0;

/// The monthly Vibe Code allowance from `account/read`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub percent: f64,
    /// Usage past 100% is billed instead of paused.
    pub payg: bool,
    /// How much of the billing period before its reset has passed, in percent; `None` without
    /// a period to mark.
    pub elapsed: Option<f64>,
    /// What the plan cost so far, against its budget; `None` when the read carries neither.
    pub spend: Option<Spend>,
}

/// The plan's billing currency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Currency {
    Eur,
    Usd,
}

impl Currency {
    fn symbol(self) -> &'static str {
        match self {
            Currency::Eur => "€",
            Currency::Usd => "$",
        }
    }
}

/// An amount spent against a plan's budget, in the plan's currency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spend {
    pub used: f64,
    pub budget: f64,
    pub currency: Currency,
}

/// A fill on a track `cells` wide, eighth-cell precise; any use lights a step and only 100% fills it.
pub fn bar(percent: f64, cells: usize) -> (String, Tone) {
    (
        fill(percent, cells * 8, |step| bar_cells(step, cells)),
        Tone::Gauge,
    )
}

/// One cell rising from the bottom; empty only at 0%.
pub fn level(percent: f64) -> (String, Tone) {
    let text = fill(percent, 8, |step| match step {
        0 => " ".to_owned(),
        step => LEVELS[step - 1].to_owned(),
    });
    (text, Tone::Gauge)
}

/// `render` the step out of `steps`, rounded but never full before 100% nor empty above 0%.
fn fill(percent: f64, steps: usize, render: impl Fn(usize) -> String) -> String {
    let percent = percent.clamp(0.0, 100.0);
    let step = (percent / 100.0 * steps as f64).round() as usize;
    let step = match percent {
        _ if steps == 0 => 0,
        p if p >= 100.0 => steps,
        p if p > 0.0 => step.clamp(1, steps.saturating_sub(1).max(1)),
        _ => 0,
    };
    render(step)
}

fn bar_cells(steps: usize, cells: usize) -> String {
    let (full, part) = (steps / 8, steps % 8);
    let mut text = EIGHTHS[7].repeat(full);
    if part > 0 {
        text.push_str(EIGHTHS[part - 1]);
    }
    let pad = cells.saturating_sub(text.chars().count());
    text.push_str(&" ".repeat(pad));
    text
}

/// The usage bar with its track darker across the cells of the month already gone.
fn timed_bar(percent: f64, elapsed: f64, tone: Tone) -> Form {
    let (text, _) = bar(percent, BAR_CELLS);
    let lapsed = (elapsed.clamp(0.0, 100.0) / 100.0 * BAR_CELLS as f64).round() as usize;
    text.chars()
        .enumerate()
        .map(|(cell, ch)| {
            let tone = if cell < lapsed { tone.lapsed() } else { tone };
            (ch.to_string(), tone)
        })
        .collect()
}

fn percent_label(percent: f64) -> String {
    format!("{}%", percent.max(0.0).round() as u64)
}

/// Rounded down, so `100%` always means the allowance is spent.
fn spent_label(percent: f64) -> String {
    format!("{}%", percent.max(0.0).floor() as u64)
}

/// `€34.9/€127.5`, `$0.03/$8.58`: the amount used over the plan's budget.
fn spend_label(
    Spend {
        used,
        budget,
        currency,
    }: Spend,
) -> String {
    let symbol = currency.symbol();
    format!("{symbol}{}/{symbol}{}", amount(used), amount(budget))
}

/// Two decimals at most, so whole amounts read whole: `34.9`, `127.5`, `300`.
fn amount(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `ctx ▍      23k/600k`, `ctx ▁ 4%`, then `ctx ▁`; `ctx –/600k` then `ctx –`
/// twice while `unmeasured`, one form per narrowing step; absent while `max == 0`.
pub fn context_forms((current, max): (u64, u64), unmeasured: bool) -> Vec<Form> {
    if max == 0 {
        return vec![];
    }
    if unmeasured {
        let label = || ("ctx ".to_owned(), Tone::Muted);
        let max = format_compact_count(max);
        return vec![
            vec![label(), (format!("–/{max}"), Tone::Muted)],
            vec![label(), ("–".to_owned(), Tone::Muted)],
            vec![label(), ("–".to_owned(), Tone::Muted)],
        ];
    }
    let percent = (current as f64 / max as f64 * 100.0).min(100.0);
    let counts = format!(
        "{}/{}",
        format_compact_count(current),
        format_compact_count(max)
    );
    let label = || ("ctx ".to_owned(), Tone::Muted);
    let tail = |text: String| (format!(" {text}"), Tone::Muted);
    vec![
        vec![label(), bar(percent, BAR_CELLS), tail(counts)],
        vec![label(), level(percent), tail(percent_label(percent))],
        vec![label(), level(percent)],
    ]
}

/// The usage fill's tone: it warns, then alarms, as the allowance runs out without pay-as-you-go.
pub fn usage_tone(Usage { percent, payg, .. }: Usage) -> Tone {
    match percent {
        _ if payg => Tone::Gauge,
        p if p >= ALARM_AT => Tone::GaugeAlarm,
        p if p >= WARN_AT => Tone::GaugeWarn,
        _ => Tone::Gauge,
    }
}

/// `usage ██▍    40%`, `usage ▃ 40%`, then `usage ▃`; `PAYG` follows when usage past 100% is billed.
pub fn usage_forms(usage: Option<Usage>) -> Vec<Form> {
    let Some(usage) = usage else {
        return vec![];
    };
    percent_forms("usage", usage, usage_tone(usage))
}

/// `weekly ██▍    40%`, `weekly ▃ 40%`, then `weekly ▃`, the plan's weekly input-token allowance.
pub fn weekly_forms(usage: Option<Usage>) -> Vec<Form> {
    usage.map_or_else(Vec::new, |usage| {
        percent_forms("weekly", usage, Tone::Gauge)
    })
}

/// A gauge in the usage shape: its `label`, a bar, a level, then a level without its percentage.
fn percent_forms(
    label: &'static str,
    Usage {
        percent,
        payg,
        elapsed,
        spend,
    }: Usage,
    tone: Tone,
) -> Vec<Form> {
    let label = || (format!("{label} "), Tone::Muted);
    let tail = |pct: bool| {
        let parts = [
            pct.then(|| spent_label(percent)),
            payg.then(|| "PAYG".to_owned()),
        ];
        let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        (!text.is_empty()).then(|| (format!(" {text}"), Tone::Muted))
    };
    let wide = match elapsed {
        Some(elapsed) => timed_bar(percent, elapsed, tone),
        None => vec![(bar(percent, BAR_CELLS).0, tone)],
    };
    let mut forms: Vec<Form> = [
        (wide, true),
        (vec![(level(percent).0, tone)], true),
        (vec![(level(percent).0, tone)], false),
    ]
    .into_iter()
    .map(|(gauge, pct)| {
        let mut form = vec![label()];
        form.extend(gauge);
        form.extend(tail(pct));
        form
    })
    .collect();
    // The amounts lead the widest form alone: narrowing drops them before the numbers.
    if let (Some(spend), Some(wide)) = (spend, forms.first_mut()) {
        wide.insert(0, (format!("{} · ", spend_label(spend)), Tone::Muted));
    }
    forms
}
