//! The footer's weekly DeepRelay gauge: the percentage a billing read gives, and how it paints.

use serde_json::{json, Value};
use vibe_rs::app::App;
use vibe_rs::post_ready::AccountReads;
use vibe_rs::ui::footer_gauge::{Currency, Spend};
use vibe_rs::weekly_quota::{self, Weekly};

use crate::support::bottom_bar_row;

/// The active model's configured name, which names its provider.
const MODEL: &str = "deeprelay/glm-5.4";
/// The same model's alias, which names no provider: the footer gates on the name.
const ALIAS: &str = "GLM 5.4 (Deeprelay Hosted)[off]";

/// An app with a 600k context and the given weekly reading, and no account read.
fn app(percent: Option<f64>) -> App {
    let mut app = App::default();
    app.session.cwd = Some("/tmp/project".into());
    app.session.startup_config.active_model = ALIAS.into();
    app.session.active_model_name = Some(MODEL.into());
    app.session.tokens = (23_000, 600_000);
    app.weekly = percent.map(|percent| Weekly {
        model: MODEL.into(),
        percent: Some(percent),
        elapsed: None,
        spend: None,
        generating: false,
    });
    app
}

#[test]
fn the_percentage_is_the_weekly_tokens_over_a_quarter_of_the_monthly_allowance() {
    let subscription = |weekly: Value, monthly: Value| {
        json!({
            "quota": { "input_tokens_monthly": monthly },
            "usage": { "weekly_weighted_input_tokens": weekly },
        })
    };

    assert_eq!(
        weekly_quota::percent(&subscription(json!(125_000_000), json!(500_000_000))),
        Some(100.0)
    );
    assert_eq!(
        weekly_quota::percent(&subscription(json!(37_919), json!(500_000_000))),
        Some(37_919.0 * 100.0 / 125_000_000.0)
    );
    assert_eq!(
        weekly_quota::percent(&subscription(json!(0), json!(500_000_000))),
        Some(0.0)
    );
}

#[test]
fn a_billing_response_reads_through_its_usage_and_quota_fields() {
    let response = json!({
        "subscribed": true,
        "plan": { "key": "flat", "name": "Base" },
        "quota": {
            "input_tokens_monthly": 500_000_000,
            "weekly_input_tokens": 125_000_000,
        },
        "usage": {
            "weekly_weighted_input_tokens": 37_919,
            "weekly_by_model": [{ "model": "deeprelay/deepseek-v4.1-flash-1214" }],
        },
    });

    let percent = weekly_quota::percent(&response).expect("percent");
    assert!((percent - 0.030_335_2).abs() < 1e-6, "{percent}");
}

#[test]
fn a_read_without_a_quota_or_a_positive_allowance_reports_nothing() {
    assert_eq!(
        weekly_quota::percent(&json!({ "usage": { "weekly_weighted_input_tokens": 1.0 } })),
        None
    );
    assert_eq!(
        weekly_quota::percent(&json!({ "quota": { "input_tokens_monthly": 500_000_000 } })),
        None
    );
    assert_eq!(
        weekly_quota::percent(&json!({
            "quota": { "input_tokens_monthly": 0 },
            "usage": { "weekly_weighted_input_tokens": 1.0 },
        })),
        None,
        "no allowance, no percentage"
    );
}

#[test]
fn without_a_read_the_footer_paints_no_weekly_gauge() {
    let row = bottom_bar_row(&mut app(None), 120);

    assert!(!row.contains("weekly"), "{row:?}");
}

#[test]
fn the_weekly_gauge_leads_the_usage_and_the_context() {
    let mut app = app(Some(40.0));
    // The account read is keyed by the alias without its thinking level.
    app.whoami.store(
        "GLM 5.4 (Deeprelay Hosted)".into(),
        AccountReads {
            identity: Value::Null,
            account: json!({ "budget": { "usagePercentage": 40.0, "paygEnabled": false } }),
            auth: None,
        },
    );

    let row = bottom_bar_row(&mut app, 120);

    let tail = "weekly ██▍    40% · usage ██▍    40% · ctx ▎      23k/600k";
    assert!(row.ends_with(tail), "{row:?}");
}

#[test]
fn the_week_marker_counts_between_the_week_start_and_its_reset() {
    let subscription = |start: Value, end: Value| {
        json!({
            "usage": {
                "weekly_weighted_input_tokens": 37_919,
                "week_start": start,
                "week_resets_at": end,
            },
            "quota": { "input_tokens_monthly": 500_000_000 },
        })
    };
    let week = || subscription(json!("2026-12-20T01:43:29Z"), json!("2026-12-27T01:43:29Z"));

    // The week opens at 1 797 731 009 and closes 604 800 seconds later: its midpoint.
    assert_eq!(
        weekly_quota::week_elapsed(&week(), 1_797_731_009.0),
        Some(0.0)
    );
    assert_eq!(
        weekly_quota::week_elapsed(&week(), 1_797_731_009.0 + 302_400.0),
        Some(50.0)
    );
    assert_eq!(
        weekly_quota::week_elapsed(&week(), 1_798_335_809.0),
        Some(100.0)
    );
    assert_eq!(
        weekly_quota::week_elapsed(&week(), 1_798_400_000.0),
        Some(100.0),
        "a week past its reset has no more to mark"
    );
}

#[test]
fn a_read_without_its_week_bounds_marks_no_track() {
    assert_eq!(
        weekly_quota::week_elapsed(
            &json!({ "usage": { "week_start": "2026-12-20T01:43:29Z" } }),
            1_797_731_009.0
        ),
        None
    );
    assert_eq!(
        weekly_quota::week_elapsed(
            &json!({ "usage": { "week_resets_at": "2026-12-27T01:43:29Z" } }),
            1_797_731_009.0
        ),
        None
    );
}

#[test]
fn the_weekly_gauge_carries_the_part_of_its_week_already_gone() {
    let mut app = app(Some(40.0));
    app.weekly = Some(Weekly {
        model: MODEL.into(),
        percent: Some(40.0),
        elapsed: Some(50.0),
        spend: None,
        generating: false,
    });

    assert_eq!(
        weekly_quota::gauge(&app).expect("gauge").elapsed,
        Some(50.0)
    );
}

#[test]
fn a_plan_gauge_reads_its_model_by_name_not_by_the_alias_the_bar_shows() {
    let mut app = app(Some(40.0));

    assert!(
        weekly_quota::gauge(&app).is_some(),
        "the alias names no provider, the configured name does: {ALIAS}"
    );
    let row = bottom_bar_row(&mut app, 120);
    assert!(row.contains("weekly ██▍    40%"), "{row:?}");

    // Without a runtime snapshot the name is unknown, so no gauge shows rather than a wrong one.
    app.session.active_model_name = None;
    assert_eq!(weekly_quota::gauge(&app), None);
}

#[test]
fn a_read_is_stale_at_a_turn_start_and_its_end_and_for_a_new_model() {
    let read = |model: &str, generating: bool| Weekly {
        model: model.into(),
        percent: Some(40.0),
        elapsed: None,
        spend: None,
        generating,
    };
    let idle = read(MODEL, false);

    assert!(weekly_quota::stale(None, MODEL, false), "nothing read yet");
    assert!(
        !weekly_quota::stale(Some(&idle), MODEL, false),
        "the same idle read"
    );
    assert!(
        weekly_quota::stale(Some(&idle), MODEL, true),
        "a turn started since the read"
    );
    assert!(
        weekly_quota::stale(Some(&read(MODEL, true)), MODEL, false),
        "the turn ended since the read"
    );
    assert!(
        weekly_quota::stale(Some(&idle), "deeprelay/glm-5.3-flash", false),
        "another model"
    );
    assert!(
        !weekly_quota::stale(Some(&idle), "mistral-medium-3.5", false),
        "another provider never asks"
    );
}

#[test]
fn another_provider_hides_the_read_its_plan_gave() {
    let mut app = app(Some(40.0));
    app.session.startup_config.active_model = "mistral-medium-3.5".into();
    app.session.active_model_name = Some("mistral-vibe-cli".into());

    assert_eq!(weekly_quota::gauge(&app), None);
    assert!(!bottom_bar_row(&mut app, 120).contains("weekly"));
}

#[test]
fn the_weekly_gauge_turns_into_a_level_then_drops_its_percentage() {
    let mut app = app(Some(40.0));
    let mut row = |width| bottom_bar_row(&mut app, width).trim_end().to_owned();

    assert_eq!(
        row(52),
        "/tmp/project weekly ██▍    40% · ctx ▎      23k/600k"
    );
    assert_eq!(row(38), "/tmp/project   weekly ▃ 40% · ctx ▁ 4%");
    // The context gives way before the weekly, which keeps its number a step longer.
    assert_eq!(row(30), "…/project weekly ▃ 40% · ctx ▁");
    assert_eq!(row(26), "…/project weekly ▃ · ctx ▁");
}

#[test]
fn the_cost_reads_against_the_same_rate_at_a_full_week() {
    let response = |cost: Value, weekly: Value| {
        json!({
            "quota": { "input_tokens_monthly": 500_000_000 },
            "usage": {
                "cost_micro_cents": cost,
                "weekly_weighted_input_tokens": weekly,
            },
        })
    };

    // $0.027 spent, 397 169 of the week's 125M weighted tokens: a full week costs $8.58.
    let spend = weekly_quota::spend(&response(json!(2_727_228), json!(397_169))).expect("spend");
    assert_eq!(spend.currency, Currency::Usd);
    assert!((spend.used - 0.027_272_28).abs() < 1e-9, "{}", spend.used);
    assert!((spend.budget - 8.583_335).abs() < 1e-5, "{}", spend.budget);
    assert_eq!(
        weekly_quota::spend(&response(json!(2_727_228), json!(0))),
        None,
        "nothing used, no rate to project: no budget to read against"
    );
    assert_eq!(
        weekly_quota::spend(&json!({ "usage": { "weekly_weighted_input_tokens": 1.0 } })),
        None
    );
}

#[test]
fn the_weekly_gauge_reads_its_cost_before_the_bar_and_drops_it_when_narrow() {
    let mut app = app(Some(0.030_335));
    app.weekly = Some(Weekly {
        model: MODEL.into(),
        percent: Some(0.030_335),
        elapsed: None,
        spend: Some(Spend {
            used: 0.027_272_28,
            budget: 8.583_335,
            currency: Currency::Usd,
        }),
        generating: false,
    });

    let row = bottom_bar_row(&mut app, 120);
    assert!(
        row.ends_with("$0.03/$8.58 · weekly ▏      0% · ctx ▎      23k/600k"),
        "{row:?}"
    );
    assert!(
        !bottom_bar_row(&mut app, 40).contains('$'),
        "a level keeps no amounts"
    );
}
