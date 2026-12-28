use chrono::{DateTime, FixedOffset};
use mf_billing::{
    compile_mapping, compile_price_book, eval_micro, merge_stream_usage, plan_ledger, price,
    CompiledPriceBook, FxRate, FxSnapshot, HolidaySet, LedgerKind, LedgerOutcome, MergeStrategy,
    PriceBookConfig, PriceError, PriceInput, PriceItemConfig, Rate, UsageDoc,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn at(raw: &str) -> DateTime<FixedOffset> {
    DateTime::parse_from_rfc3339(raw).expect("timestamp")
}

fn item(code: &str, unit: &str, category: &str, per_units: i64, price: i64) -> PriceItemConfig {
    PriceItemConfig {
        item_code: code.into(),
        unit: unit.into(),
        category: category.into(),
        per_units,
        prices: BTreeMap::from([("default".to_owned(), price)]),
        cost_prices: BTreeMap::from([("default".to_owned(), 0)]),
        cost_mode: "computed".into(),
        cost_mapping: None,
        status: "active".into(),
    }
}

fn book(
    currency: &str,
    tier_scheme: Value,
    schedule: Value,
    items: Vec<PriceItemConfig>,
    mappings: BTreeMap<String, Value>,
) -> CompiledPriceBook {
    compile_price_book(&PriceBookConfig {
        alias_id: None,
        alias_name: "test-alias".into(),
        currency: currency.into(),
        tier_scheme,
        schedule,
        items,
        mappings,
        config_revision: None,
    })
    .expect("compile book")
}

fn fx_usd(market: &str, markup_bp: i32) -> FxSnapshot {
    let mut snapshot = FxSnapshot::empty();
    snapshot.insert(
        "USD",
        FxRate::new(Rate::parse_decimal(market).unwrap(), markup_bp).unwrap(),
    );
    snapshot
}

fn price_doc(
    doc: &UsageDoc,
    book: &CompiledPriceBook,
    fx: &FxSnapshot,
    group_bp: i32,
    timestamp: &str,
) -> Result<mf_billing::Charge, PriceError> {
    price(&PriceInput {
        doc,
        book,
        fx,
        group_bp,
        channel_discount_bp: 10_000,
        sale_discount_source: "none",
        requested_at: at(timestamp),
        holidays: &HolidaySet::default(),
    })
}

#[test]
fn mapping_compile_and_eval_shapes() {
    let doc = UsageDoc::new(json!({
        "prompt_tokens": 1000,
        "details": {"cached": 200, "nested": {"value": 7}},
        "items": [
            {"modality": "TEXT", "tokens": 10},
            {"modality": "TEXT", "tokens": 20},
            {"modality": "IMAGE", "tokens": 5}
        ],
        "cost": 0.0312
    }));

    let shorthand = compile_mapping(&json!("usage.prompt_tokens")).unwrap();
    assert_eq!(
        eval_micro(&shorthand, &doc).unwrap(),
        (1_000_000_000, false)
    );

    let fallback = compile_mapping(&json!({
        "sources": [{"paths": ["usage.missing", "usage.details.nested.value"], "sign": 1}]
    }))
    .unwrap();
    assert_eq!(eval_micro(&fallback, &doc).unwrap(), (7_000_000, false));

    let linear = compile_mapping(&json!({
        "sources": [
            {"paths": ["usage.prompt_tokens"], "sign": 1},
            {"paths": ["usage.details.cached"], "sign": -1}
        ],
        "scale_num": 1,
        "scale_den": 2
    }))
    .unwrap();
    assert_eq!(eval_micro(&linear, &doc).unwrap(), (400_000_000, false));

    let clamped = compile_mapping(&json!({
        "sources": [{"path": "usage.details.cached", "sign": -1}],
        "clamp_min": 2
    }))
    .unwrap();
    assert_eq!(eval_micro(&clamped, &doc).unwrap(), (2_000_000, false));

    let constant = compile_mapping(&json!({"constant": 1})).unwrap();
    assert_eq!(eval_micro(&constant, &doc).unwrap(), (1_000_000, false));

    let scaled_source = compile_mapping(&json!({
        "sources": [{"path": "usage.details.nested.value", "scale_num": 3, "scale_den": 2}]
    }))
    .unwrap();
    assert_eq!(
        eval_micro(&scaled_source, &doc).unwrap(),
        (10_500_000, false)
    );

    let array_sum = compile_mapping(&json!({
        "array": {"path": "usage.items", "where": {"modality": "TEXT"}, "value_field": "tokens", "agg": "sum"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&array_sum, &doc).unwrap(), (30_000_000, false));

    let array_first = compile_mapping(&json!({
        "array": {"path": "usage.items", "where": {"modality": "TEXT"}, "value_field": "tokens", "agg": "first"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&array_first, &doc).unwrap(), (10_000_000, false));

    let array_last = compile_mapping(&json!({
        "array": {"path": "usage.items", "where": {"modality": "TEXT"}, "value_field": "tokens", "agg": "last"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&array_last, &doc).unwrap(), (20_000_000, false));

    let array_count = compile_mapping(&json!({
        "array": {"path": "usage.items", "where": {"modality": "TEXT"}, "agg": "count"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&array_count, &doc).unwrap(), (2_000_000, false));

    let decimal_cost = compile_mapping(&json!({
        "sources": [{"paths": ["usage.cost"], "sign": 1}]
    }))
    .unwrap();
    assert_eq!(eval_micro(&decimal_cost, &doc).unwrap(), (31_200, false));

    let missing = compile_mapping(&json!("usage.not_present")).unwrap();
    assert_eq!(eval_micro(&missing, &doc).unwrap(), (0, true));

    let missing_array = compile_mapping(&json!({
        "array": {"path": "usage.absent", "value_field": "tokens", "agg": "sum"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&missing_array, &doc).unwrap(), (0, true));

    // 数组存在但没有匹配项：0 且不标记缺失
    let empty_match = compile_mapping(&json!({
        "array": {"path": "usage.items", "where": {"modality": "AUDIO"}, "value_field": "tokens", "agg": "sum"}
    }))
    .unwrap();
    assert_eq!(eval_micro(&empty_match, &doc).unwrap(), (0, false));

    // REQ-048 optional：可选减项缺失按 0 计且不标记 mapping_miss；主正项缺失仍标记。
    let optional_subtract = compile_mapping(&json!({
        "sources": [
            {"paths": ["usage.prompt_tokens"], "sign": 1},
            {"paths": ["usage.details.absent"], "sign": -1, "optional": true}
        ]
    }))
    .unwrap();
    assert_eq!(
        eval_micro(&optional_subtract, &doc).unwrap(),
        (1_000_000_000, false)
    );
    let optional_mapping = compile_mapping(&json!({
        "sources": [{"paths": ["usage.absent"]}],
        "optional": true
    }))
    .unwrap();
    assert_eq!(eval_micro(&optional_mapping, &doc).unwrap(), (0, false));
    let optional_array = compile_mapping(&json!({
        "sources": [{"array": {"path": "usage.absent", "value_field": "tokens", "agg": "sum"}}],
        "optional": true
    }))
    .unwrap();
    assert_eq!(eval_micro(&optional_array, &doc).unwrap(), (0, false));
    let primary_missing = compile_mapping(&json!({
        "sources": [
            {"paths": ["usage.not_present"], "sign": 1},
            {"paths": ["usage.details.absent"], "sign": -1, "optional": true}
        ]
    }))
    .unwrap();
    assert_eq!(eval_micro(&primary_missing, &doc).unwrap(), (0, true));
}

#[test]
fn mapping_compile_rejects_invalid_configs() {
    for invalid in [
        json!(""),
        json!("unknown.prompt_tokens"),
        json!("usage..tokens"),
        json!("usage tokens"),
        json!({}),
        json!({"sources": []}),
        json!({"sources": [{"paths": ["usage.a"], "sign": 2}]}),
        json!({"sources": [{"paths": ["usage.a"], "scale_num": 0}]}),
        json!({"sources": [{"paths": ["usage.a"], "array": {"path": "usage.b"}}]}),
        json!({"constant": -1}),
        json!({"constant": 1, "clamp_min": -1}),
        json!({"sources": [{"paths": ["usage.a"]}], "extra": true}),
        json!({"array": {"path": "usage.items", "agg": "avg"}}),
        json!({"sources": [{"paths": ["usage.a"], "optional": "yes"}]}),
        json!({"sources": [{"paths": ["usage.a"]}], "optional": 1}),
    ] {
        assert!(
            compile_mapping(&invalid).is_err(),
            "should reject {invalid}"
        );
    }
}

#[test]
fn context_dimension_includes_cache_token_items() {
    let mut mappings = BTreeMap::new();
    mappings.insert("text_input".to_owned(), json!("usage.prompt_tokens"));
    mappings.insert("cache_read".to_owned(), json!("usage.cached_tokens"));
    let mut text_input = item("text_input", "token", "input", 1_000_000, 1_000_000);
    text_input.prices = BTreeMap::from([
        ("short".to_owned(), 1_000_000),
        ("long".to_owned(), 2_000_000),
    ]);
    let mut cache = item("cache_read", "token", "cache", 1_000_000, 1_000_000);
    cache.prices = BTreeMap::from([
        ("short".to_owned(), 1_000_000),
        ("long".to_owned(), 1_000_000),
    ]);
    let tier = json!({
        "levels": [
            {"key": "short", "when": {"context": "<=272000"}},
            {"key": "long", "when": {}}
        ]
    });
    let compiled = book("CNY", tier, json!({}), vec![text_input, cache], mappings);
    // text_input 200000 + cache_read 100000 = context 300000 > 272000 → long
    let doc = UsageDoc::new(json!({"prompt_tokens": 200000, "cached_tokens": 100000}));
    let charge = price_doc(
        &doc,
        &compiled,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    )
    .unwrap();
    assert_eq!(charge.level_key, "long");
    assert_eq!(charge.charge_cny_micro, 200_000 * 2 + 100_000);
}

#[test]
fn pixels_resolution_service_tier_and_dimension_overrides() {
    // pixels fallback: response → request → usage.output_tokens * 256
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let pixel_book = book(
        "CNY",
        json!({"levels": [
            {"key": "low", "when": {"pixels": "<1000000"}},
            {"key": "high", "when": {}}
        ]}),
        json!({}),
        vec![item("text_input", "token", "input", 1_000_000, 1_000_000)],
        mappings.clone(),
    );

    let mut doc = UsageDoc::new(json!({"prompt_tokens": 100, "output_tokens": 100}));
    doc.response = json!({"width": 1024, "height": 1024});
    assert_eq!(
        price_doc(
            &doc,
            &pixel_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "high"
    );
    doc.response = json!({});
    doc.request = json!({"width": 640, "height": 480});
    assert_eq!(
        price_doc(
            &doc,
            &pixel_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "low"
    );
    doc.request = json!({});
    // output_tokens 100 * 256 = 25600 < 1000000
    doc.usage = json!({"prompt_tokens": 100, "output_tokens": 100});
    assert_eq!(
        price_doc(
            &doc,
            &pixel_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "low"
    );
    doc.usage = json!({"prompt_tokens": 100, "output_tokens": 5000});
    assert_eq!(
        price_doc(
            &doc,
            &pixel_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "high"
    );

    // service_tier: usage 优先，小写；in[] + == 多条件 AND
    let tier_book = book(
        "CNY",
        json!({
            "dimensions": {"resolution": {"mode": "path", "path": "response.resolution"}},
            "levels": [
                {"key": "batch_hd", "when": {"service_tier": "in[batch,flex]", "resolution": "1080P"}},
                {"key": "default", "when": {}}
            ]
        }),
        json!({}),
        vec![item("text_input", "token", "input", 1_000_000, 1_000_000)],
        mappings.clone(),
    );
    let mut doc = UsageDoc::new(json!({"prompt_tokens": 100}));
    doc.usage["service_tier"] = json!("Batch");
    doc.response = json!({"resolution": "1080p"});
    assert_eq!(
        price_doc(
            &doc,
            &tier_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "batch_hd"
    );
    doc.response = json!({"resolution": "720P"});
    assert_eq!(
        price_doc(
            &doc,
            &tier_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "default"
    );

    // dimensions overrides: pixels product paths + fallback; context sum_items; resolution path
    let override_book = book(
        "CNY",
        json!({
            "dimensions": {
                "pixels": {"mode": "product", "paths": ["request.w", "request.h"], "fallback": "usage.output_tokens*256"},
                "context": {"mode": "sum_items", "items": ["text_input"]},
                "resolution": {"mode": "path", "path": "request.res"}
            },
            "levels": [
                {"key": "exact", "when": {"pixels": 307200, "resolution": "4K"}},
                {"key": "fallback", "when": {"pixels": "==256000"}},
                {"key": "other", "when": {}}
            ]
        }),
        json!({}),
        vec![
            item("text_input", "token", "input", 1_000_000, 1_000_000),
            item("text_output", "token", "output", 1_000_000, 1_000_000),
        ],
        BTreeMap::from([
            ("text_input".to_owned(), json!("usage.prompt_tokens")),
            ("text_output".to_owned(), json!("usage.completion_tokens")),
        ]),
    );
    let mut doc =
        UsageDoc::new(json!({"prompt_tokens": 10, "completion_tokens": 1, "output_tokens": 1000}));
    doc.request = json!({"w": 640, "h": 480, "res": "4k"});
    assert_eq!(
        price_doc(
            &doc,
            &override_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "exact"
    );
    doc.request = json!({});
    assert_eq!(
        price_doc(
            &doc,
            &override_book,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00"
        )
        .unwrap()
        .level_key,
        "fallback"
    );
}

#[test]
fn schedule_timezone_days_cross_night_holidays_and_applies_to() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let mut priced = item("text_input", "token", "input", 1_000_000, 1_000_000);
    priced.cost_prices = BTreeMap::from([("default".to_owned(), 400_000)]);
    let schedule = json!({
        "timezone": "Asia/Shanghai",
        "holiday_calendar": "CN",
        "rules": [
            {"key": "night", "when": {"time": "22:00-06:00"}, "multiplier_bp": 4000},
            {"key": "weekend", "when": {"days": ["sat", "sun"]}, "multiplier_bp": 6000},
            {"key": "holiday_only", "when": {"holiday": "only"}, "multiplier_bp": 3000},
            {"key": "peak", "when": {"days": "mon-fri", "time": "09:00-12:00", "holiday": "exclude"}, "multiplier_bp": 12000},
            {"key": "default", "when": {}, "multiplier_bp": 10000}
        ]
    });
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        schedule,
        vec![priced],
        mappings,
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1000}));
    let holidays = HolidaySet::from_dates(["2026-01-05".parse().unwrap()]);

    let run = |ts: &str, holidays: &HolidaySet| {
        price(&PriceInput {
            doc: &doc,
            book: &compiled,
            fx: &FxSnapshot::empty(),
            group_bp: 10_000,
            channel_discount_bp: 10_000,
            sale_discount_source: "none",
            requested_at: at(ts),
            holidays,
        })
        .unwrap()
    };

    // 周一 10:00 上海 → peak；UTC 02:00 换算后同为上海 10:00
    let charge = run("2026-01-05T10:00:00+08:00", &HolidaySet::default());
    assert_eq!(charge.schedule_rule_key.as_deref(), Some("peak"));
    assert_eq!(charge.lines[0].time_multiplier_bp, 12_000);
    assert_eq!(charge.lines[0].amount_pricing_micro, 1200);
    // 默认 applies_to=both：时段倍率同时作用于成本（12000bp）
    assert_eq!(charge.lines[0].cost_amount_pricing_micro, 480);
    let utc = run("2026-01-05T02:00:00Z", &HolidaySet::default());
    assert_eq!(utc.schedule_rule_key.as_deref(), Some("peak"));

    // 跨夜窗口：23:30 与 05:30 命中 night
    assert_eq!(
        run("2026-01-05T23:30:00+08:00", &HolidaySet::default())
            .schedule_rule_key
            .as_deref(),
        Some("night")
    );
    assert_eq!(
        run("2026-01-06T05:30:00+08:00", &HolidaySet::default())
            .schedule_rule_key
            .as_deref(),
        Some("night")
    );
    // 周末
    let weekend = run("2026-01-10T10:00:00+08:00", &HolidaySet::default());
    assert_eq!(weekend.schedule_rule_key.as_deref(), Some("weekend"));
    assert_eq!(weekend.lines[0].amount_pricing_micro, 600);
    // 节假日：peak exclude 不命中 → holiday_only；非节假日同一时刻 peak
    let holiday = run("2026-01-05T10:00:00+08:00", &holidays);
    assert_eq!(holiday.schedule_rule_key.as_deref(), Some("holiday_only"));
    assert_eq!(holiday.lines[0].amount_pricing_micro, 300);
}

#[test]
fn schedule_without_fallback_uses_base_multiplier() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let priced = item("text_input", "token", "input", 1_000_000, 1_000_000);
    let schedule = json!({
        "timezone": "Asia/Shanghai",
        "rules": [
            {"key": "peak-am", "when": {"days": "mon-fri", "time": ["09:00-12:00"]}, "multiplier_bp": 20000},
            {"key": "peak-pm", "when": {"days": "mon-fri", "time": ["14:00-18:00"]}, "multiplier_bp": 20000}
        ]
    });
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        schedule,
        vec![priced],
        mappings,
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1000}));
    let run = |ts: &str| {
        price(&PriceInput {
            doc: &doc,
            book: &compiled,
            fx: &FxSnapshot::empty(),
            group_bp: 10_000,
            channel_discount_bp: 10_000,
            sale_discount_source: "none",
            requested_at: at(ts),
            holidays: &HolidaySet::default(),
        })
        .unwrap()
    };
    let peak = run("2026-01-05T10:00:00+08:00");
    assert_eq!(peak.schedule_rule_key.as_deref(), Some("peak-am"));
    assert_eq!(peak.lines[0].time_multiplier_bp, 20_000);
    assert_eq!(peak.lines[0].amount_pricing_micro, 2000);
    // 非高峰/周末未命中任何规则 → 基础倍率 1×。
    for ts in ["2026-01-05T13:00:00+08:00", "2026-01-03T10:00:00+08:00"] {
        let base = run(ts);
        assert_eq!(base.schedule_rule_key, None);
        assert_eq!(base.lines[0].time_multiplier_bp, 10_000);
        assert_eq!(base.lines[0].amount_pricing_micro, 1000);
    }
}

#[test]
fn schedule_applies_to_sale_or_cost() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let mut priced = item("text_input", "token", "input", 1_000_000, 1_000_000);
    priced.cost_prices = BTreeMap::from([("default".to_owned(), 400_000)]);
    let doc = UsageDoc::new(json!({"prompt_tokens": 1000}));

    let sale_only = book(
        "CNY",
        json!({"levels": []}),
        json!({"rules": [{"key": "sale_x2", "when": {}, "multiplier_bp": 20000, "applies_to": "sale"}]}),
        vec![priced.clone()],
        mappings.clone(),
    );
    let charge = price_doc(
        &doc,
        &sale_only,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    )
    .unwrap();
    assert_eq!(charge.lines[0].amount_pricing_micro, 2000);
    assert_eq!(charge.lines[0].cost_amount_pricing_micro, 400);
    assert_eq!(charge.lines[0].time_multiplier_bp, 20_000);

    let cost_only = book(
        "CNY",
        json!({"levels": []}),
        json!({"rules": [{"key": "cost_x2", "when": {}, "multiplier_bp": 20000, "applies_to": "cost"}]}),
        vec![priced],
        mappings,
    );
    let charge = price_doc(
        &doc,
        &cost_only,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    )
    .unwrap();
    assert_eq!(charge.lines[0].amount_pricing_micro, 1000);
    assert_eq!(charge.lines[0].cost_amount_pricing_micro, 800);
    // applies_to=cost：售价行未应用时段倍率，行上记录 10000
    assert_eq!(charge.lines[0].time_multiplier_bp, 10_000);
    assert_eq!(charge.schedule_rule_key.as_deref(), Some("cost_x2"));
}

#[test]
fn fx_group_and_mapped_cost_behaviour() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let mut priced = item("text_input", "token", "input", 1_000_000, 2_500_000);
    priced.cost_prices = BTreeMap::from([("default".to_owned(), 1_000_000)]);
    let compiled = book(
        "USD",
        json!({"levels": []}),
        json!({}),
        vec![priced],
        mappings.clone(),
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1_000_000}));

    // 缺汇率 → MissingFx
    match price_doc(
        &doc,
        &compiled,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    ) {
        Err(PriceError::MissingFx(currency)) => assert_eq!(currency, "USD"),
        other => panic!("expected MissingFx, got {other:?}"),
    }

    // group_bp 只作用售价行
    let fx = fx_usd("7.10", 200);
    let charge = price_doc(&doc, &compiled, &fx, 15_000, "2026-01-05T10:00:00+08:00").unwrap();
    let line = &charge.lines[0];
    assert_eq!(line.amount_pricing_micro, 3_750_000);
    assert_eq!(line.cost_amount_pricing_micro, 1_000_000);
    assert_eq!(line.amount_market_cny_micro, 3_750_000 * 710 / 100);
    assert_eq!(line.amount_cny_micro, 3_750_000 * 7242 / 1000);
    assert_eq!(
        line.fx_cost_cny_micro,
        line.amount_cny_micro - line.amount_market_cny_micro
    );
    assert_eq!(line.cost_fx_rate.format_decimal(), "7.1000000000");
    assert_eq!(line.cost_amount_cny_micro, 7_100_000);
    assert_eq!(charge.margin_cny_micro, charge.charge_cny_micro - 7_100_000);
    assert_eq!(charge.fx.markup_bp, 200);
    assert_eq!(charge.fx.effective_rate.format_decimal(), "7.2420000000");
    assert_eq!(
        charge.fx_cost_cny_micro,
        charge.charge_cny_micro - charge.total_market_cny_micro
    );

    // group_bp 越界
    assert!(matches!(
        price_doc(&doc, &compiled, &fx, 0, "2026-01-05T10:00:00+08:00"),
        Err(PriceError::InvalidRequest(_))
    ));
    assert!(matches!(
        price_doc(&doc, &compiled, &fx, 100_001, "2026-01-05T10:00:00+08:00"),
        Err(PriceError::InvalidRequest(_))
    ));

    // mapped 成本使用自身币种市场汇率（不加价、不乘分组）
    let mut mapped = item("text_input", "token", "input", 1_000_000, 2_500_000);
    mapped.cost_mode = "mapped".into();
    mapped.cost_mapping = Some(json!({
        "sources": [{"paths": ["usage.cost"], "sign": 1}],
        "currency": "EUR"
    }));
    let mapped_book = book(
        "CNY",
        json!({"levels": []}),
        json!({}),
        vec![mapped],
        mappings,
    );
    let mut fx = FxSnapshot::empty();
    fx.insert(
        "EUR",
        FxRate::new(Rate::parse_decimal("8.00").unwrap(), 500).unwrap(),
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1000, "cost": 0.05}));
    let charge = price_doc(&doc, &mapped_book, &fx, 20_000, "2026-01-05T10:00:00+08:00").unwrap();
    let line = &charge.lines[0];
    // 售价 CNY：rate 1，分组 2.0 生效
    assert_eq!(line.amount_pricing_micro, 5000);
    assert_eq!(line.amount_cny_micro, 5000);
    assert_eq!(line.fx_cost_cny_micro, 0);
    // 成本：0.05 EUR × 1e6 = 50000 micro EUR × 市场汇率 8.00 = 400000 CNY
    assert_eq!(line.cost_amount_pricing_micro, 50_000);
    assert_eq!(line.cost_fx_rate.format_decimal(), "8.0000000000");
    assert_eq!(line.cost_amount_cny_micro, 400_000);

    // mapped 成本缺币种汇率
    let charge = price_doc(
        &doc,
        &mapped_book,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    );
    assert!(matches!(charge, Err(PriceError::MissingFx(currency)) if currency == "EUR"));
}

#[test]
fn channel_cost_discount_only_affects_cost() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let mut priced = item("text_input", "token", "input", 1_000_000, 2_000_000);
    priced.cost_prices = BTreeMap::from([("default".to_owned(), 1_000_000)]);
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        json!({}),
        vec![priced],
        mappings,
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1_000_000}));
    let charge = price(&PriceInput {
        doc: &doc,
        book: &compiled,
        fx: &FxSnapshot::empty(),
        group_bp: 8_000,
        channel_discount_bp: 5_000,
        sale_discount_source: "tenant_discount",
        requested_at: at("2026-01-05T10:00:00+08:00"),
        holidays: &HolidaySet::default(),
    })
    .expect("pricing succeeds");
    let line = &charge.lines[0];
    assert_eq!(line.amount_pricing_micro, 1_600_000);
    assert_eq!(line.cost_amount_pricing_micro, 500_000);
    assert_eq!(line.cost_amount_cny_micro, 500_000);
    assert_eq!(line.group_multiplier_bp, 8_000);
    assert_eq!(line.channel_discount_bp, 5_000);
    assert_eq!(line.sale_discount_source, "tenant_discount");
    assert_eq!(charge.charge_cny_micro, 1_600_000);
    assert_eq!(charge.cost_cny_micro, 500_000);
    assert_eq!(charge.margin_cny_micro, 1_100_000);
}

#[test]
fn price_book_compile_validation_errors() {
    let base_item = item("text_input", "token", "input", 1_000_000, 1_000_000);
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);

    let cases: Vec<(CompiledPriceBookResult, &str)> = vec![
        (
            build(
                "USD",
                json!({"levels": [{"key": "only", "when": {"context": "<=1"}}]}),
                json!({}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "missing default level",
        ),
        (
            build(
                "USD",
                json!({"levels": [{"key": "a", "when": {}}, {"key": "a", "when": {}}]}),
                json!({}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "duplicate level key",
        ),
        (
            build(
                "USD",
                json!({"levels": [{"key": "a", "when": {"unknown": 1}}, {"key": "d", "when": {}}]}),
                json!({}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "unknown dimension",
        ),
        (
            build(
                "usd",
                json!({"levels": []}),
                json!({}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "invalid currency",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![item("text_input", "bogus", "input", 1_000_000, 1)],
                mappings.clone(),
            ),
            "invalid unit",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![item("text_input", "token", "bogus", 1_000_000, 1)],
                mappings.clone(),
            ),
            "invalid category",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![item("text_input", "token", "input", 0, 1)],
                mappings.clone(),
            ),
            "per_units zero",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![item("text_input", "token", "input", 1_000_000, -1)],
                mappings.clone(),
            ),
            "negative price",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![item(
                    "text_input",
                    "token",
                    "input",
                    1_000_000,
                    1_000_000_000_000_001,
                )],
                mappings.clone(),
            ),
            "price above max",
        ),
        (
            build(
                "USD",
                json!({"levels": "x"}),
                json!({}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "tier_scheme levels not array",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({"rules": [{"when": {"days": "mon"}, "multiplier_bp": 1000001}]}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "schedule multiplier above max",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({"timezone": "Mars/Olympus"}),
                vec![base_item.clone()],
                mappings.clone(),
            ),
            "invalid timezone",
        ),
        (
            build(
                "USD",
                json!({"levels": []}),
                json!({}),
                vec![base_item.clone()],
                BTreeMap::from([("text_input".to_owned(), json!("bad.scope"))]),
            ),
            "invalid mapping path",
        ),
    ];
    for (index, (result, label)) in cases.into_iter().enumerate() {
        assert!(
            matches!(result, Err(PriceError::InvalidBook(_))),
            "case {index} ({label}) should fail with InvalidBook, got {result:?}"
        );
    }

    // 价格映射缺档位 / 缺 default
    let mut missing_level = base_item.clone();
    missing_level.prices = BTreeMap::from([("a".to_owned(), 1)]);
    let result = build(
        "USD",
        json!({"levels": [{"key": "a", "when": {}}, {"key": "default", "when": {}}]}),
        json!({}),
        vec![missing_level],
        mappings.clone(),
    );
    assert!(matches!(result, Err(PriceError::InvalidBook(_))));

    let mut mapped_missing_currency = base_item;
    mapped_missing_currency.cost_mode = "mapped".into();
    mapped_missing_currency.cost_mapping =
        Some(json!({"sources": [{"paths": ["usage.cost"], "sign": 1}]}));
    let result = build(
        "USD",
        json!({"levels": []}),
        json!({}),
        vec![mapped_missing_currency],
        mappings,
    );
    assert!(matches!(result, Err(PriceError::InvalidBook(_))));
}

type CompiledPriceBookResult = Result<CompiledPriceBook, PriceError>;

fn build(
    currency: &str,
    tier_scheme: Value,
    schedule: Value,
    items: Vec<PriceItemConfig>,
    mappings: BTreeMap<String, Value>,
) -> CompiledPriceBookResult {
    compile_price_book(&PriceBookConfig {
        alias_id: None,
        alias_name: "bad".into(),
        currency: currency.into(),
        tier_scheme,
        schedule,
        items,
        mappings,
        config_revision: None,
    })
}

#[test]
fn disabled_items_are_not_billed_and_context_is_copied() {
    let mappings = BTreeMap::from([
        ("text_input".to_owned(), json!("usage.prompt_tokens")),
        ("text_output".to_owned(), json!("usage.completion_tokens")),
    ]);
    let mut output = item("text_output", "token", "output", 1_000_000, 2_000_000);
    output.status = "disabled".into();
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        json!({}),
        vec![
            item("text_input", "token", "input", 1_000_000, 1_000_000),
            output,
        ],
        mappings,
    );
    let mut doc = UsageDoc::new(json!({"prompt_tokens": 100, "completion_tokens": 999}));
    doc.meta.model = "alias-a".into();
    doc.meta.upstream_model = "upstream-a".into();
    doc.meta.provider_code = "openai".into();
    doc.meta.channel_name = "main".into();
    doc.meta.trace_id = "trace-1".into();
    doc.meta.upstream_request_id = "up-1".into();
    doc.meta.estimated = true;
    let charge = price_doc(
        &doc,
        &compiled,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    )
    .unwrap();
    assert_eq!(charge.lines.len(), 1);
    let context = &charge.lines[0].context;
    assert_eq!(context.model, "alias-a");
    assert_eq!(context.upstream_model, "upstream-a");
    assert_eq!(context.provider_code, "openai");
    assert_eq!(context.channel_name, "main");
    assert_eq!(context.trace_id, "trace-1");
    assert_eq!(context.upstream_request_id, "up-1");
    assert!(charge.flags.estimated);
}

#[test]
fn overflow_returns_overflow_error() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let priced = item("text_input", "token", "input", 1, 1_000_000_000_000_000);
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        json!({}),
        vec![priced],
        mappings,
    );
    let doc = UsageDoc::new(json!({"prompt_tokens": 1_000_000_000}));
    let result = price_doc(
        &doc,
        &compiled,
        &FxSnapshot::empty(),
        10_000,
        "2026-01-05T10:00:00+08:00",
    );
    assert!(
        matches!(result, Err(PriceError::Overflow)),
        "got {result:?}"
    );
}

#[test]
fn half_up_rounding_per_line() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let compiled = book(
        "CNY",
        json!({"levels": []}),
        json!({}),
        vec![item("text_input", "token", "input", 1_000_000, 500_000)],
        mappings,
    );
    // 1 token × 0.5 micro = 0.5 → 1（half-up）；3 token × 0.5 = 1.5 → 2
    for (tokens, expected) in [(1, 1), (2, 1), (3, 2), (5, 3), (7, 4)] {
        let doc = UsageDoc::new(json!({"prompt_tokens": tokens}));
        let charge = price_doc(
            &doc,
            &compiled,
            &FxSnapshot::empty(),
            10_000,
            "2026-01-05T10:00:00+08:00",
        )
        .unwrap();
        assert_eq!(
            charge.lines[0].amount_pricing_micro, expected,
            "tokens={tokens}"
        );
    }
}

#[test]
fn ledger_plan_strict_and_soft_semantics() {
    let success = plan_ledger(500, 300, LedgerOutcome::Success, "req-1").unwrap();
    assert_eq!(success.reserve_micro, 500);
    assert_eq!(success.commit_micro, 300);
    assert_eq!(success.refund_micro, 0);
    assert_eq!(success.reserve.as_ref().unwrap().kind, LedgerKind::Reserve);
    assert_eq!(success.reserve.as_ref().unwrap().amount, 0);
    assert_eq!(success.reserve.as_ref().unwrap().frozen_delta, 500);
    assert_eq!(
        success.reserve.as_ref().unwrap().idempotency_key,
        "usage:req-1:reserve"
    );
    let commit = success.commit.as_ref().unwrap();
    assert_eq!(commit.kind, LedgerKind::Commit);
    assert_eq!(commit.amount, -300);
    assert_eq!(commit.frozen_delta, -500);
    assert_eq!(commit.idempotency_key, "usage:req-1:commit");
    assert!(success.refund.is_none());

    for outcome in [
        LedgerOutcome::Failed,
        LedgerOutcome::Canceled,
        LedgerOutcome::Orphan,
    ] {
        let failed = plan_ledger(500, 300, outcome, "req-2").unwrap();
        assert_eq!(failed.commit_micro, 0);
        assert_eq!(failed.refund_micro, 500);
        assert!(failed.commit.is_none());
        let refund = failed.refund.as_ref().unwrap();
        assert_eq!(refund.kind, LedgerKind::Refund);
        assert_eq!(refund.amount, 0);
        assert_eq!(refund.frozen_delta, -500);
        assert_eq!(refund.idempotency_key, "usage:req-2:refund");
    }

    // soft 模式无预留：成功仅 commit(-charge, 0)，失败无动作
    let soft_success = plan_ledger(0, 250, LedgerOutcome::Success, "req-3").unwrap();
    assert!(soft_success.reserve.is_none());
    let commit = soft_success.commit.as_ref().unwrap();
    assert_eq!(commit.amount, -250);
    assert_eq!(commit.frozen_delta, 0);
    let soft_failed = plan_ledger(0, 250, LedgerOutcome::Failed, "req-4").unwrap();
    assert!(soft_failed.commit.is_none());
    assert!(soft_failed.refund.is_none());
    assert_eq!(soft_failed.refund_micro, 0);

    assert!(plan_ledger(-1, 0, LedgerOutcome::Success, "req-5").is_err());
    assert!(plan_ledger(0, -1, LedgerOutcome::Success, "req-5").is_err());
    assert!(plan_ledger(0, 0, LedgerOutcome::Success, " ").is_err());
}

#[test]
fn merge_stream_usage_strategies() {
    let docs = vec![
        json!({"prompt_tokens": 100, "completion_tokens": null, "details": {"cached": 10, "reasoning": 1}}),
        json!({"prompt_tokens": null, "completion_tokens": 50, "details": {"cached": 20, "reasoning": null}}),
        json!({"completion_tokens": 80, "details": {"extra": true}}),
    ];
    let last = merge_stream_usage(MergeStrategy::LastNonNull, &docs);
    assert_eq!(last["prompt_tokens"], 100);
    assert_eq!(last["completion_tokens"], 80);
    assert_eq!(last["details"]["cached"], 20);
    assert_eq!(last["details"]["reasoning"], 1);
    assert_eq!(last["details"]["extra"], true);

    let sum = merge_stream_usage(MergeStrategy::Sum, &docs);
    assert_eq!(sum["prompt_tokens"], 100);
    assert_eq!(sum["completion_tokens"], 130);
    assert_eq!(sum["details"]["cached"], 30);
    assert_eq!(sum["details"]["reasoning"], 1);
    assert_eq!(sum["details"]["extra"], true);

    let decimals = merge_stream_usage(
        MergeStrategy::Sum,
        &[json!({"seconds": 0.1}), json!({"seconds": 0.2})],
    );
    assert_eq!(decimals["seconds"], json!(0.3));

    assert_eq!(
        merge_stream_usage(MergeStrategy::LastNonNull, &[]),
        json!({})
    );
}

#[test]
fn serialization_round_trips_are_stable() {
    let mappings = BTreeMap::from([("text_input".to_owned(), json!("usage.prompt_tokens"))]);
    let mut priced = item("text_input", "token", "input", 1_000_000, 2_500_000);
    priced.cost_prices = BTreeMap::from([("default".to_owned(), 1_000_000)]);
    let compiled = book(
        "USD",
        json!({"levels": [{"key": "long", "when": {"context": ">100"}}, {"key": "default", "when": {}}]}),
        json!({"rules": [{"key": "peak", "when": {"time": "09:00-12:00"}, "multiplier_bp": 12000}, {"key": "default", "when": {}, "multiplier_bp": 10000}]}),
        vec![priced],
        mappings,
    );
    let book_json = serde_json::to_value(&compiled).unwrap();
    let restored: CompiledPriceBook = serde_json::from_value(book_json).unwrap();
    assert_eq!(restored, compiled);

    let fx = fx_usd("7.10", 200);
    let fx_json = serde_json::to_value(&fx).unwrap();
    let restored_fx: FxSnapshot = serde_json::from_value(fx_json).unwrap();
    assert_eq!(restored_fx, fx);

    let doc = UsageDoc::new(json!({"prompt_tokens": 1000}));
    let charge = price_doc(&doc, &compiled, &fx, 10_000, "2026-01-05T10:00:00+08:00").unwrap();
    let charge_json = serde_json::to_value(&charge).unwrap();
    let restored_charge: mf_billing::Charge = serde_json::from_value(charge_json.clone()).unwrap();
    assert_eq!(restored_charge, charge);
    // 费率序列化为十进制字符串
    assert_eq!(
        charge_json["lines"][0]["fx_market_rate"],
        Value::String("7.1000000000".into())
    );
}
