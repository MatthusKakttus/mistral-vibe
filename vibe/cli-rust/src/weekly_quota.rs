//! The DeepRelay plan's weekly input-token quota, read from its billing API.

use serde_json::Value;

use crate::app::App;
use crate::clock;
use crate::ui::footer_gauge::{Currency, Spend, Usage};
use crate::ui_event::UiEvent;

/// The billing endpoint and the env var holding the key that authorizes it.
const URL: &str = "https://api.deeprelay.ai/v1/billing/subscription";
const KEY_ENV: &str = "DEEPRELAY_API_KEY";
/// The provider whose models bill the plan, named `deeprelay/<model>`.
const PROVIDER: &str = "deeprelay/";
/// A dollar is a hundred million of the micro-cents the billing reads count.
const MICRO_CENTS: f64 = 100_000_000.0;

/// One read of the plan's weekly allowance, for the model and turn phase it was read under;
/// `percent` is absent when the read failed, so a broken key is asked once per phase, not
/// every frame.
pub struct Weekly {
    pub model: String,
    pub percent: Option<f64>,
    /// How far the week had run when it was read, to mark the bar's track.
    pub elapsed: Option<f64>,
    /// What the plan cost so far, against the same cost at a full week.
    pub spend: Option<Spend>,
    /// Whether a turn was running when it was read, so a turn's start and end each re-read.
    pub generating: bool,
}

/// The gauge for the plan, while its read describes the active model's provider.
pub fn gauge(app: &App) -> Option<Usage> {
    let weekly = app
        .weekly
        .as_ref()
        .filter(|weekly| weekly.model == model(app))?;
    Some(Usage {
        percent: weekly.percent?,
        payg: false,
        elapsed: weekly.elapsed,
        spend: weekly.spend,
    })
}

/// The active model's configured name, which names its provider; the alias carries neither.
fn model(app: &App) -> &str {
    app.session.active_model_name.as_deref().unwrap_or_default()
}

/// The percentage of the weekly allowance a subscription response reports: the weighted
/// weekly input tokens over a quarter of the monthly input allowance.
pub fn percent(subscription: &Value) -> Option<f64> {
    let weekly = subscription
        .pointer("/usage/weekly_weighted_input_tokens")?
        .as_f64()?;
    let monthly = subscription
        .pointer("/quota/input_tokens_monthly")?
        .as_f64()?;
    let allowance = monthly / 4.0;
    (allowance > 0.0).then(|| weekly * 100.0 / allowance)
}

/// How far the plan's week has run, between `usage.week_start` and `usage.week_resets_at`.
pub fn week_elapsed(subscription: &Value, now: f64) -> Option<f64> {
    let start = subscription.pointer("/usage/week_start")?.as_str()?;
    let end = subscription.pointer("/usage/week_resets_at")?.as_str()?;
    crate::utils::datetime::elapsed_percent(start, end, now)
}

/// What the plan cost so far, and what a full week of its allowance would cost at the same rate.
pub fn spend(subscription: &Value) -> Option<Spend> {
    let micro_cents = subscription.pointer("/usage/cost_micro_cents")?.as_f64()?;
    let weekly = subscription
        .pointer("/usage/weekly_weighted_input_tokens")?
        .as_f64()?;
    let monthly = subscription
        .pointer("/quota/input_tokens_monthly")?
        .as_f64()?;
    let allowance = monthly / 4.0;
    let budget = (weekly > 0.0).then(|| allowance * micro_cents / weekly)?;
    Some(Spend {
        used: micro_cents / MICRO_CENTS,
        budget: budget / MICRO_CENTS,
        currency: Currency::Usd,
    })
}

/// The response's weekly percentage, how far its week has run, and what it cost.
async fn fetch(client: &reqwest::Client, key: &str) -> Option<(f64, Option<f64>, Option<Spend>)> {
    let subscription: Value = client
        .get(URL)
        .bearer_auth(key)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let percent = percent(&subscription)?;
    let elapsed = week_elapsed(&subscription, clock::unix_now_seconds());
    Some((percent, elapsed, spend(&subscription)))
}

/// Whether this frame owes a read: the model bills the plan, and the last read describes
/// another model or the other half of a turn, whose tokens the read is meant to count.
pub fn stale(weekly: Option<&Weekly>, model: &str, generating: bool) -> bool {
    model.starts_with(PROVIDER)
        && weekly.is_none_or(|weekly| weekly.model != model || weekly.generating != generating)
}

/// Read the plan at a turn's start and its end, and whenever the active model changes to one
/// that bills it; offline runs, other providers and key-less setups never ask.
pub fn follow(app: &mut App) {
    let model = model(app);
    let generating = matches!(app.session.status, crate::app::Status::Generating { .. });
    if !stale(app.weekly.as_ref(), model, generating) {
        return;
    }
    let (Ok(key), Some(tx)) = (std::env::var(KEY_ENV), app.events.clone()) else {
        return;
    };
    if crate::utils::is_replaying() {
        return;
    }
    let Ok(client) = crate::update_notifier::gateway::build_http_client() else {
        return;
    };
    let model = model.to_owned();
    crate::work::spawn_daemon(async move {
        let read = fetch(&client, &key).await;
        if read.is_none() {
            tracing::warn!("Weekly quota read failed for {model}");
        }
        let (percent, elapsed, spend) = match read {
            Some((percent, elapsed, spend)) => (Some(percent), elapsed, spend),
            None => (None, None, None),
        };
        let _ = tx
            .send(UiEvent::Weekly(Weekly {
                model,
                percent,
                elapsed,
                spend,
                generating,
            }))
            .await;
    });
}

/// Keep the weekly read the bar gauges.
pub fn apply(app: &mut App, weekly: Weekly) {
    app.weekly = Some(weekly);
}
