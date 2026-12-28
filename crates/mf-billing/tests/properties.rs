use chrono::{DateTime, FixedOffset};
use mf_billing::{
    compile_price_book, price, Charge, FxRate, FxSnapshot, HolidaySet, PriceBookConfig, PriceInput,
    PriceItemConfig, Rate, UsageDoc,
};
use serde_json::json;
use std::collections::BTreeMap;

fn timestamp() -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339("2026-01-05T10:00:00+08:00").expect("timestamp")
}

fn sample_book(currency: &str) -> mf_billing::CompiledPriceBook {
    let mut text_input = PriceItemConfig {
        item_code: "text_input".into(),
        unit: "token".into(),
        category: "input".into(),
        per_units: 1_000_000,
        prices: BTreeMap::from([
            ("long".to_owned(), 3_000_000),
            ("default".to_owned(), 1_000_000),
        ]),
        cost_prices: BTreeMap::from([
            ("long".to_owned(), 2_000_000),
            ("default".to_owned(), 700_000),
        ]),
        cost_mode: "computed".into(),
        cost_mapping: None,
        status: "active".into(),
    };
    text_input.cost_mode = "computed".into();
    let cache_read = PriceItemConfig {
        item_code: "cache_read".into(),
        unit: "token".into(),
        category: "cache".into(),
        per_units: 1_000_000,
        prices: BTreeMap::from([("default".to_owned(), 250_000)]),
        cost_prices: BTreeMap::from([("default".to_owned(), 100_000)]),
        cost_mode: "computed".into(),
        cost_mapping: None,
        status: "active".into(),
    };
    let text_output = PriceItemConfig {
        item_code: "text_output".into(),
        unit: "token".into(),
        category: "output".into(),
        per_units: 1_000_000,
        prices: BTreeMap::from([
            ("long".to_owned(), 6_000_000),
            ("default".to_owned(), 2_000_000),
        ]),
        cost_prices: BTreeMap::from([("default".to_owned(), 1_200_000)]),
        cost_mode: "computed".into(),
        cost_mapping: None,
        status: "active".into(),
    };
    let request = PriceItemConfig {
        item_code: "request".into(),
        unit: "request".into(),
        category: "fixed".into(),
        per_units: 1,
        prices: BTreeMap::from([("default".to_owned(), 500)]),
        cost_prices: BTreeMap::from([("default".to_owned(), 0)]),
        cost_mode: "computed".into(),
        cost_mapping: None,
        status: "active".into(),
    };
    let mappings = BTreeMap::from([
        ("text_input".to_owned(), json!("usage.prompt_tokens")),
        ("cache_read".to_owned(), json!("usage.cached_tokens")),
        ("text_output".to_owned(), json!("usage.completion_tokens")),
        ("request".to_owned(), json!({"constant": 1})),
    ]);
    compile_price_book(&PriceBookConfig {
        alias_id: None,
        alias_name: "prop".into(),
        currency: currency.into(),
        tier_scheme: json!({
            "levels": [
                {"key": "long", "when": {"context": ">100000"}},
                {"key": "default", "when": {}}
            ]
        }),
        schedule: json!({
            "timezone": "Asia/Shanghai",
            "rules": [
                {"key": "peak", "when": {"days": "mon-fri", "time": "09:00-12:00"}, "multiplier_bp": 12000},
                {"key": "offpeak", "when": {}, "multiplier_bp": 8000}
            ]
        }),
        items: vec![text_input, cache_read, text_output, request],
        mappings,
        config_revision: Some(42),
    })
    .expect("compile sample book")
}

fn sample_fx() -> FxSnapshot {
    let mut fx = FxSnapshot::empty();
    fx.insert(
        "USD",
        FxRate::new(Rate::parse_decimal("7.1234567890").unwrap(), 237).unwrap(),
    );
    fx
}

fn charge_for(
    doc: &UsageDoc,
    book: &mf_billing::CompiledPriceBook,
    fx: &FxSnapshot,
    group_bp: i32,
    holidays: &HolidaySet,
) -> Charge {
    price(&PriceInput {
        doc,
        book,
        fx,
        group_bp,
        channel_discount_bp: 10_000,
        sale_discount_source: "none",
        requested_at: timestamp(),
        holidays,
    })
    .expect("pricing succeeds")
}

#[test]
fn pricing_is_deterministic_and_round_trips() {
    let book = sample_book("USD");
    let fx = sample_fx();
    let holidays = HolidaySet::default();
    for (prompt, cached, completion) in [
        (0, 0, 0),
        (77, 3, 19),
        (100_000, 12_345, 8_000),
        (500_000, 500_001, 300_000),
    ] {
        let doc = UsageDoc::new(json!({
            "prompt_tokens": prompt,
            "cached_tokens": cached,
            "completion_tokens": completion
        }));
        let first = charge_for(&doc, &book, &fx, 12_345, &holidays);
        let second = charge_for(&doc, &book, &fx, 12_345, &holidays);
        assert_eq!(first, second);
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
        let round_trip: Charge =
            serde_json::from_str(&serde_json::to_string(&first).unwrap()).unwrap();
        assert_eq!(round_trip, first);
    }
}

#[test]
fn line_sums_and_fx_invariants_hold_across_grid() {
    let book = sample_book("USD");
    let fx = sample_fx();
    let holidays = HolidaySet::default();
    for group_bp in [1, 10_000, 25_000, 100_000] {
        for prompt in [0, 1, 999, 100_000, 100_001, 777_777] {
            for completion in [0, 5, 3_333] {
                let doc = UsageDoc::new(json!({
                    "prompt_tokens": prompt,
                    "cached_tokens": prompt / 3,
                    "completion_tokens": completion
                }));
                let charge = charge_for(&doc, &book, &fx, group_bp, &holidays);
                let mut sum_pricing = 0i64;
                let mut sum_market = 0i64;
                let mut sum_cny = 0i64;
                let mut sum_fx_cost = 0i64;
                let mut sum_cost_cny = 0i64;
                for line in &charge.lines {
                    assert_eq!(
                        line.fx_cost_cny_micro,
                        line.amount_cny_micro - line.amount_market_cny_micro,
                        "fx_cost invariant"
                    );
                    assert!(line.fx_cost_cny_micro >= 0);
                    assert!(line.amount_cny_micro >= line.amount_market_cny_micro);
                    assert_eq!(line.fx_market_rate.format_decimal(), "7.1234567890");
                    assert_eq!(line.cost_fx_rate.format_decimal(), "7.1234567890");
                    assert_eq!(line.group_multiplier_bp, group_bp);
                    sum_pricing += line.amount_pricing_micro;
                    sum_market += line.amount_market_cny_micro;
                    sum_cny += line.amount_cny_micro;
                    sum_fx_cost += line.fx_cost_cny_micro;
                    sum_cost_cny += line.cost_amount_cny_micro;
                }
                assert_eq!(charge.total_pricing_micro, sum_pricing);
                assert_eq!(charge.total_market_cny_micro, sum_market);
                assert_eq!(charge.charge_cny_micro, sum_cny);
                assert_eq!(charge.fx_cost_cny_micro, sum_fx_cost);
                assert_eq!(charge.cost_cny_micro, sum_cost_cny);
                assert_eq!(
                    charge.margin_cny_micro,
                    charge.charge_cny_micro - charge.cost_cny_micro
                );
                assert_eq!(
                    charge.fx_cost_cny_micro,
                    charge.charge_cny_micro - charge.total_market_cny_micro
                );
            }
        }
    }
}

#[test]
fn amount_is_monotonic_in_quantity_and_effective_rate_ge_market() {
    let book = sample_book("CNY");
    let fx = sample_fx();
    let holidays = HolidaySet::default();
    let mut previous = 0i64;
    for prompt in [0, 1, 2, 10, 100, 1000, 10_000, 100_000, 1_000_000] {
        let doc = UsageDoc::new(json!({
            "prompt_tokens": prompt,
            "cached_tokens": 0,
            "completion_tokens": 0
        }));
        let charge = charge_for(&doc, &book, &fx, 10_000, &holidays);
        assert!(
            charge.charge_cny_micro >= previous,
            "charge must be non-decreasing"
        );
        previous = charge.charge_cny_micro;
    }
    let book_usd = sample_book("USD");
    let fx = sample_fx();
    let rate = mf_billing::resolve_rate(&fx, "USD").unwrap();
    assert!(rate.effective_rate > rate.market_rate);
    let doc = UsageDoc::new(
        json!({"prompt_tokens": 12345, "cached_tokens": 1, "completion_tokens": 678}),
    );
    let charge = charge_for(&doc, &book_usd, &fx, 10_000, &holidays);
    for line in &charge.lines {
        assert!(line.fx_effective_rate > line.fx_market_rate);
        assert_eq!(line.fx_markup_bp, 237);
    }
}

#[test]
fn half_up_rounding_holds_for_fx_conversion() {
    // 构造精确的 .5 micro-CNY 舍入点：line=1 micro USD，market=0.5? 不允许 <1 汇率语义但仍 >0。
    // 使用 market=7.0000000000、line=1 → 7；line=3 → 21；再用 markup 让它产生 .5 边界：
    // market 7.0000000001? 以 10 位小数可控：line=5,000,000,000 × 7.0000000001 = 35000000000.5 → half-up 35000000001
    let mut fx = FxSnapshot::empty();
    fx.insert(
        "USD",
        FxRate::new(Rate::parse_decimal("7.0000000001").unwrap(), 0).unwrap(),
    );
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let book = compile_price_book(&PriceBookConfig {
        alias_id: None,
        alias_name: "half-up".into(),
        currency: "USD".into(),
        tier_scheme: json!({"levels": []}),
        schedule: json!({}),
        items: vec![PriceItemConfig {
            item_code: "text_input".into(),
            unit: "token".into(),
            category: "input".into(),
            per_units: 1_000_000,
            prices: BTreeMap::from([("default".to_owned(), 5_000_000_000)]),
            cost_prices: BTreeMap::from([("default".to_owned(), 0)]),
            cost_mode: "computed".into(),
            cost_mapping: None,
            status: "active".into(),
        }],
        mappings,
        config_revision: None,
    })
    .unwrap();
    let doc = UsageDoc::new(json!({"prompt_tokens": 1_000_000}));
    let charge = price(&PriceInput {
        doc: &doc,
        book: &book,
        fx: &fx,
        group_bp: 10_000,
        channel_discount_bp: 10_000,
        sale_discount_source: "none",
        requested_at: timestamp(),
        holidays: &HolidaySet::default(),
    })
    .unwrap();
    // line_exact = 1,000,000 tokens × 5,000,000,000 micro/1M = 5,000,000,000 micro USD
    // × 7.0000000001 = 35,000,000,000.5 → half-up 35,000,000,001
    assert_eq!(charge.lines[0].amount_pricing_micro, 5_000_000_000);
    assert_eq!(charge.lines[0].amount_cny_micro, 35_000_000_001);
    assert_eq!(charge.lines[0].amount_market_cny_micro, 35_000_000_001);
    assert_eq!(charge.lines[0].fx_cost_cny_micro, 0);
}
