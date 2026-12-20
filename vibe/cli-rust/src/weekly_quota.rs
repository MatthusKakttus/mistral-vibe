//! The DeepRelay plan's weekly input-token quota, read from its billing API.

use serde_json::Value;

use crate::app::App;
use crate::ui::footer_gauge::Usage;
use crate::ui_event::UiEvent;

/// The billing endpoint and the env var holding the key that authorizes it.
const URL: &str = "https://api.deeprelay.ai/v1/billing/subscription";
const KEY_ENV: &str = "DEEPRELAY_API_KEY";
/// The provider whose models bill the plan, named `deeprelay/<model>`.
const PROVIDER: &str = "deeprelay/";

/// One read of the plan's weekly allowance, for the model and turn phase it was read under;
/// `percent` is absent when the read failed, so a broken key is asked once per phase, not
/// every frame.
pub struct Weekly {
    pub model: String,
    pub percent: Option<f64>,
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
        // A weekly allowance resets every week: no month to mark.
        elapsed: None,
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

/// The response's weekly percentage, read with the key in `KEY_ENV`.
async fn fetch(client: &reqwest::Client, key: &str) -> Option<f64> {
    let response = client.get(URL).bearer_auth(key).send().await.ok()?;
    percent(&response.json().await.ok()?)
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
        let percent = fetch(&client, &key).await;
        if percent.is_none() {
            tracing::warn!("Weekly quota read failed for {model}");
        }
        let _ = tx
            .send(UiEvent::Weekly(Weekly {
                model,
                percent,
                generating,
            }))
            .await;
    });
}

/// Keep the weekly read the bar gauges.
pub fn apply(app: &mut App, weekly: Weekly) {
    app.weekly = Some(weekly);
}
