//! 进程内渠道/Key 冷却（连续失败阈值 3，默认冷却 30s，可用 `GATEWAY_CHANNEL_COOLDOWN_SECONDS=0` 关闭）。
//! 冷却中的渠道/Key 仅在全部候选都处于冷却时才兜底使用；上游 `Retry-After` 可覆盖本次冷却时长。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const FAILURE_THRESHOLD: u32 = 3;

#[derive(Clone, Debug, Default)]
struct Entry {
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
}

pub struct CooldownTracker {
    entries: Mutex<HashMap<String, Entry>>,
    cooldown: Duration,
}

impl CooldownTracker {
    pub fn new(cooldown: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            cooldown,
        }
    }

    pub fn disabled(&self) -> bool {
        self.cooldown.is_zero()
    }

    /// 是否仍在冷却期；冷却到期后清除状态。
    pub fn is_cooling(&self, id: &str, now: Instant) -> bool {
        if self.disabled() {
            return false;
        }
        let Ok(mut entries) = self.entries.lock() else {
            return false;
        };
        let Some(entry) = entries.get_mut(id) else {
            return false;
        };
        match entry.cooldown_until {
            Some(until) if until > now => true,
            Some(_) => {
                entry.cooldown_until = None;
                entry.consecutive_failures = 0;
                false
            }
            None => false,
        }
    }

    /// 记录一次失败；达到阈值后进入冷却（优先使用上游 `Retry-After`，否则配置的默认冷却）。
    pub fn record_failure(&self, id: &str, now: Instant, retry_after: Option<Duration>) {
        if self.disabled() {
            return;
        }
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        let entry = entries.entry(id.to_owned()).or_default();
        // 上游显式 Retry-After 立即生效；否则连续失败达到阈值后使用配置的默认冷却。
        if let Some(duration) = retry_after {
            entry.cooldown_until = Some(now + duration);
            entry.consecutive_failures = 0;
            return;
        }
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        if entry.consecutive_failures >= FAILURE_THRESHOLD {
            entry.cooldown_until = Some(now + self.cooldown);
            entry.consecutive_failures = 0;
        }
    }

    pub fn record_success(&self, id: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(id);
        }
    }

    pub fn active_cooldowns(&self, now: Instant) -> usize {
        let Ok(entries) = self.entries.lock() else {
            return 0;
        };
        entries
            .values()
            .filter(|entry| entry.cooldown_until.is_some_and(|until| until > now))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threshold_three_triggers_cooldown_and_success_resets() {
        let tracker = CooldownTracker::new(Duration::from_secs(30));
        let now = Instant::now();
        tracker.record_failure("channel:ch1", now, None);
        tracker.record_failure("channel:ch1", now, None);
        assert!(!tracker.is_cooling("channel:ch1", now));
        tracker.record_failure("channel:ch1", now, None);
        assert!(tracker.is_cooling("channel:ch1", now));
        assert!(!tracker.is_cooling("channel:ch1", now + Duration::from_secs(31)));

        tracker.record_failure("channel:ch1", now, None);
        tracker.record_success("channel:ch1");
        tracker.record_failure("channel:ch1", now, None);
        tracker.record_failure("channel:ch1", now, None);
        assert!(
            !tracker.is_cooling("channel:ch1", now),
            "success must reset failure counter"
        );
    }

    #[test]
    fn retry_after_overrides_default_cooldown_and_zero_disables() {
        let tracker = CooldownTracker::new(Duration::from_secs(30));
        let now = Instant::now();
        for _ in 0..FAILURE_THRESHOLD {
            tracker.record_failure("key:k1", now, Some(Duration::from_secs(120)));
        }
        assert!(tracker.is_cooling("key:k1", now + Duration::from_secs(119)));
        assert!(!tracker.is_cooling("key:k1", now + Duration::from_secs(121)));

        let disabled = CooldownTracker::new(Duration::ZERO);
        for _ in 0..FAILURE_THRESHOLD {
            disabled.record_failure("channel:ch2", now, Some(Duration::from_secs(60)));
        }
        assert!(!disabled.is_cooling("channel:ch2", now));
    }
}
