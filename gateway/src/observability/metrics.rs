//! Prometheus 文本指标（请求计数 / 错误 / TTFT·duration histogram / inflight / queue depth / tokens / 计费标志）。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

pub const HISTOGRAM_BUCKETS_MS: [u64; 14] = [
    5, 10, 25, 50, 100, 200, 500, 1_000, 2_500, 5_000, 10_000, 30_000, 60_000, 300_000,
];

/// 各标签 map 的硬上限；超过后新标签折叠到 `other` 兜底，防止随机 model 无限放大内存。
pub const MAX_LABEL_SERIES: usize = 256;
const OVERFLOW_LABEL: &str = "other";

#[derive(Default, Clone, Debug)]
pub struct Histogram {
    counts: Vec<u64>,
    sum_ms: u64,
    count: u64,
}

impl Histogram {
    pub fn observe(&mut self, value_ms: u64) {
        self.ensure();
        for (index, bound) in HISTOGRAM_BUCKETS_MS.iter().enumerate() {
            if value_ms <= *bound {
                self.counts[index] += 1;
            }
        }
        self.sum_ms = self.sum_ms.saturating_add(value_ms);
        self.count += 1;
    }

    fn ensure(&mut self) {
        if self.counts.len() < HISTOGRAM_BUCKETS_MS.len() {
            self.counts = vec![0; HISTOGRAM_BUCKETS_MS.len()];
        }
    }

    fn render(&self, out: &mut String, name: &str, help: &str) {
        let _ = writeln!(out, "# HELP {name} {help}");
        let _ = writeln!(out, "# TYPE {name} histogram");
        for (index, bound) in HISTOGRAM_BUCKETS_MS.iter().enumerate() {
            let count = self.counts.get(index).copied().unwrap_or(0);
            let _ = writeln!(out, "{name}_bucket{{le=\"{bound}\"}} {count}");
        }
        let _ = writeln!(out, "{name}_bucket{{le=\"+Inf\"}} {}", self.count);
        let _ = writeln!(out, "{name}_sum {}", self.sum_ms);
        let _ = writeln!(out, "{name}_count {}", self.count);
    }
}

#[derive(Default)]
pub struct Metrics {
    // counts 向量在首次 observe 时由 Default 初始化
    requests_total: Mutex<BTreeMap<(String, String), u64>>,
    errors_total: Mutex<BTreeMap<String, u64>>,
    tokens_total: Mutex<BTreeMap<String, u64>>,
    charge_flags_total: Mutex<BTreeMap<(String, String, String), u64>>,
    ttft_ms: Mutex<Histogram>,
    duration_ms: Mutex<Histogram>,
    upstream_ttft_ms: Mutex<Histogram>,
    queue_ms: Mutex<Histogram>,
    pub inflight: AtomicI64,
    queue_depth: AtomicI64,
}

fn escape_label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn inc_bounded<K, F>(map: &mut BTreeMap<K, u64>, key: K, overflow: F)
where
    K: Ord + Clone,
    F: FnOnce() -> K,
{
    if map.contains_key(&key) || map.len() < MAX_LABEL_SERIES {
        *map.entry(key).or_insert(0) += 1;
        return;
    }
    let fallback = overflow();
    *map.entry(fallback).or_insert(0) += 1;
}

impl Metrics {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn inflight_start(&self) -> i64 {
        self.inflight.fetch_add(1, Ordering::SeqCst)
    }

    pub fn inflight_finish(&self) {
        self.inflight.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn current_inflight(&self) -> i64 {
        self.inflight.load(Ordering::SeqCst).max(0)
    }

    pub fn queue_enter(&self) -> i64 {
        self.queue_depth.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn queue_leave(&self) {
        self.queue_depth.fetch_sub(1, Ordering::SeqCst);
    }

    pub fn current_queue_depth(&self) -> i64 {
        self.queue_depth.load(Ordering::SeqCst).max(0)
    }

    pub fn record_request(&self, status: &str, model: &str, error_class: Option<&str>) {
        if let Ok(mut map) = self.requests_total.lock() {
            inc_bounded(&mut map, (status.to_owned(), model.to_owned()), || {
                (OVERFLOW_LABEL.to_owned(), OVERFLOW_LABEL.to_owned())
            });
        }
        if let Some(class) = error_class {
            self.record_error(class);
        }
    }

    pub fn record_error(&self, error_class: &str) {
        if let Ok(mut map) = self.errors_total.lock() {
            inc_bounded(&mut map, error_class.to_owned(), || {
                OVERFLOW_LABEL.to_owned()
            });
        }
    }

    pub fn record_tokens(&self, direction: &str, tokens: i64) {
        if tokens <= 0 {
            return;
        }
        if let Ok(mut map) = self.tokens_total.lock() {
            if map.contains_key(direction) || map.len() < MAX_LABEL_SERIES {
                *map.entry(direction.to_owned()).or_insert(0) += tokens as u64;
            } else {
                *map.entry(OVERFLOW_LABEL.to_owned()).or_insert(0) += tokens as u64;
            }
        }
    }

    /// 计费/收费标志（mapping_miss / warnings / overdraft）；标签仅使用快照内 alias/protocol。
    pub fn record_charge_flag(&self, flag: &str, alias: &str, protocol: &str) {
        if let Ok(mut map) = self.charge_flags_total.lock() {
            inc_bounded(
                &mut map,
                (flag.to_owned(), alias.to_owned(), protocol.to_owned()),
                || {
                    (
                        OVERFLOW_LABEL.to_owned(),
                        OVERFLOW_LABEL.to_owned(),
                        OVERFLOW_LABEL.to_owned(),
                    )
                },
            );
        }
    }

    pub fn observe_queue(&self, ms: u64) {
        if let Ok(mut hist) = self.queue_ms.lock() {
            hist.observe(ms);
        }
    }

    pub fn observe_timing(
        &self,
        ttft_ms: Option<u64>,
        upstream_ttft_ms: Option<u64>,
        duration_ms: u64,
    ) {
        if let Ok(mut hist) = self.duration_ms.lock() {
            hist.observe(duration_ms);
        }
        if let Some(ms) = ttft_ms {
            if let Ok(mut hist) = self.ttft_ms.lock() {
                hist.observe(ms);
            }
        }
        if let Some(ms) = upstream_ttft_ms {
            if let Ok(mut hist) = self.upstream_ttft_ms.lock() {
                hist.observe(ms);
            }
        }
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        {
            let requests = self
                .requests_total
                .lock()
                .map(|map| map.clone())
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "# HELP mf_gateway_requests_total Total gateway requests"
            );
            let _ = writeln!(out, "# TYPE mf_gateway_requests_total counter");
            for ((status, model), count) in requests {
                let _ = writeln!(
                    out,
                    "mf_gateway_requests_total{{status=\"{}\",model=\"{}\"}} {count}",
                    escape_label(&status),
                    escape_label(&model)
                );
            }
        }
        {
            let errors = self
                .errors_total
                .lock()
                .map(|map| map.clone())
                .unwrap_or_default();
            let _ = writeln!(out, "# HELP mf_gateway_errors_total Total gateway errors");
            let _ = writeln!(out, "# TYPE mf_gateway_errors_total counter");
            for (class, count) in errors {
                let _ = writeln!(
                    out,
                    "mf_gateway_errors_total{{class=\"{}\"}} {count}",
                    escape_label(&class)
                );
            }
        }
        {
            let tokens = self
                .tokens_total
                .lock()
                .map(|map| map.clone())
                .unwrap_or_default();
            let _ = writeln!(out, "# HELP mf_gateway_tokens_total Total billed tokens");
            let _ = writeln!(out, "# TYPE mf_gateway_tokens_total counter");
            for (direction, count) in tokens {
                let _ = writeln!(
                    out,
                    "mf_gateway_tokens_total{{direction=\"{}\"}} {count}",
                    escape_label(&direction)
                );
            }
        }
        {
            let flags = self
                .charge_flags_total
                .lock()
                .map(|map| map.clone())
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "# HELP mf_gateway_charge_flags_total Total billing charge flags"
            );
            let _ = writeln!(out, "# TYPE mf_gateway_charge_flags_total counter");
            for ((flag, alias, protocol), count) in flags {
                let _ = writeln!(
                    out,
                    "mf_gateway_charge_flags_total{{flag=\"{}\",alias=\"{}\",protocol=\"{}\"}} {count}",
                    escape_label(&flag),
                    escape_label(&alias),
                    escape_label(&protocol)
                );
            }
        }
        if let Ok(hist) = self.ttft_ms.lock() {
            hist.render(&mut out, "mf_gateway_ttft_ms", "Time to first token (ms)");
        }
        if let Ok(hist) = self.duration_ms.lock() {
            hist.render(&mut out, "mf_gateway_duration_ms", "Request duration (ms)");
        }
        if let Ok(hist) = self.upstream_ttft_ms.lock() {
            hist.render(
                &mut out,
                "mf_gateway_upstream_ttft_ms",
                "Upstream time to first byte (ms)",
            );
        }
        if let Ok(hist) = self.queue_ms.lock() {
            hist.render(&mut out, "mf_gateway_queue_ms", "Gateway queue time (ms)");
        }
        let _ = writeln!(out, "# HELP mf_gateway_inflight Current in-flight requests");
        let _ = writeln!(out, "# TYPE mf_gateway_inflight gauge");
        let _ = writeln!(
            out,
            "mf_gateway_inflight {}",
            self.inflight.load(Ordering::SeqCst).max(0)
        );
        let _ = writeln!(out, "# HELP mf_gateway_queue_depth Current queue depth");
        let _ = writeln!(out, "# TYPE mf_gateway_queue_depth gauge");
        let _ = writeln!(
            out,
            "mf_gateway_queue_depth {}",
            self.queue_depth.load(Ordering::SeqCst).max(0)
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_maps_are_bounded_with_other_fallback() {
        let metrics = Metrics::new();
        for index in 0..(MAX_LABEL_SERIES + 50) {
            metrics.record_request("success", &format!("random-model-{index}"), None);
            metrics.record_error(&format!("error-{index}"));
            metrics.record_tokens(&format!("direction-{index}"), 1);
            metrics.record_charge_flag(
                &format!("flag-{index}"),
                &format!("alias-{index}"),
                &format!("protocol-{index}"),
            );
        }
        let rendered = metrics.render();
        assert!(rendered.contains("model=\"other\""));
        assert!(rendered.contains("class=\"other\""));
        assert!(rendered.contains("direction=\"other\""));
        assert!(rendered.contains("alias=\"other\""));
        let request_lines = rendered
            .lines()
            .filter(|line| line.starts_with("mf_gateway_requests_total{"))
            .count();
        assert!(
            request_lines <= MAX_LABEL_SERIES + 1,
            "request series bounded: {request_lines}"
        );
        let error_lines = rendered
            .lines()
            .filter(|line| line.starts_with("mf_gateway_errors_total{"))
            .count();
        assert!(error_lines <= MAX_LABEL_SERIES + 1);
        let flag_lines = rendered
            .lines()
            .filter(|line| line.starts_with("mf_gateway_charge_flags_total{"))
            .count();
        assert!(flag_lines <= MAX_LABEL_SERIES + 1);
    }

    #[test]
    fn charge_flags_and_queue_depth_render() {
        let metrics = Metrics::new();
        metrics.record_charge_flag("mapping_miss", "gpt-x", "openai_chat");
        metrics.record_charge_flag("mapping_miss", "gpt-x", "openai_chat");
        metrics.record_charge_flag("overdraft", "gpt-x", "anthropic_messages");
        assert_eq!(metrics.queue_enter(), 1);
        assert_eq!(metrics.current_queue_depth(), 1);
        let rendered = metrics.render();
        assert!(rendered.contains(
            "mf_gateway_charge_flags_total{flag=\"mapping_miss\",alias=\"gpt-x\",protocol=\"openai_chat\"} 2"
        ));
        assert!(rendered.contains(
            "mf_gateway_charge_flags_total{flag=\"overdraft\",alias=\"gpt-x\",protocol=\"anthropic_messages\"} 1"
        ));
        assert!(rendered.contains("mf_gateway_queue_depth 1"));
        metrics.queue_leave();
        assert_eq!(metrics.current_queue_depth(), 0);
    }
}
