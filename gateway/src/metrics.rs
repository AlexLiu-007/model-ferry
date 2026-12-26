//! Prometheus 文本指标（请求计数 / 错误 / TTFT·duration histogram / inflight / queue depth / tokens）。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

pub const HISTOGRAM_BUCKETS_MS: [u64; 14] = [
    5, 10, 25, 50, 100, 200, 500, 1_000, 2_500, 5_000, 10_000, 30_000, 60_000, 300_000,
];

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

    pub fn record_request(&self, status: &str, model: &str, error_class: Option<&str>) {
        if let Ok(mut map) = self.requests_total.lock() {
            *map.entry((status.to_owned(), model.to_owned()))
                .or_insert(0) += 1;
        }
        if let Some(class) = error_class {
            if let Ok(mut map) = self.errors_total.lock() {
                *map.entry(class.to_owned()).or_insert(0) += 1;
            }
        }
    }

    pub fn record_error(&self, error_class: &str) {
        if let Ok(mut map) = self.errors_total.lock() {
            *map.entry(error_class.to_owned()).or_insert(0) += 1;
        }
    }

    pub fn record_tokens(&self, direction: &str, tokens: i64) {
        if tokens <= 0 {
            return;
        }
        if let Ok(mut map) = self.tokens_total.lock() {
            *map.entry(direction.to_owned()).or_insert(0) += tokens as u64;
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
            self.queue_depth.load(Ordering::SeqCst)
        );
        out
    }
}
