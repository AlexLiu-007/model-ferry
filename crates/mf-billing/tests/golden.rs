mod common;

use common::{assert_case, load_cases, run_case};

const FIXTURES: [&str; 9] = [
    "openai.json",
    "anthropic.json",
    "gemini.json",
    "bedrock.json",
    "deepseek.json",
    "kimi_qwen.json",
    "ark.json",
    "more_providers.json",
    "rules.json",
];

#[test]
fn golden_fixtures_match_expected_charges() {
    let mut total_cases = 0;
    for file in FIXTURES {
        let fixture = load_cases(file);
        assert!(!fixture.cases.is_empty(), "{file} has no cases");
        for case in &fixture.cases {
            let charge = run_case(case)
                .unwrap_or_else(|error| panic!("{} failed to price: {error}", case.name));
            assert_case(case, &charge);
            total_cases += 1;
        }
    }
    assert!(
        total_cases >= 22,
        "expected at least 22 golden cases, got {total_cases}"
    );
}

#[test]
fn golden_fixtures_cover_all_required_protocols() {
    let mut names = Vec::new();
    for file in FIXTURES {
        for case in load_cases(file).cases {
            names.push(case.name);
        }
    }
    for required in [
        "openai_chat",
        "openai_responses",
        "openai_realtime",
        "openai_images",
        "openai_audio_tokens",
        "openai_audio_duration",
        "anthropic_messages",
        "gemini_generate_content",
        "bedrock_converse",
        "deepseek_peak",
        "deepseek_offpeak",
        "kimi_chat",
        "qwen_multimodal",
        "ark_chat",
        "ark_seedream_small",
        "ark_seedream_large",
        "ark_wan_resolution",
        "zhipu_glm",
        "minimax_chat",
        "openrouter_cost_mapped_usd",
        "xai_grok",
        "whisper_seconds",
    ] {
        assert!(
            names.iter().any(|name| name == required),
            "missing golden fixture {required}"
        );
    }
}
