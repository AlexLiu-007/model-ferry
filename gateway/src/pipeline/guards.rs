//! 请求生命周期守卫：inflight 计数递减（Drop）与预留异步退款（取消/提前返回）。
//!
//! 字段 `pub(crate)` 以便 `pipeline::chat` 构造、`pipeline::stream` 持有。

use crate::ledger::{self, LedgerContext, LedgerReservation};
use crate::observability::metrics::Metrics;
use crate::state::AppState;
use std::sync::Arc;

pub(crate) struct InFlightGuard {
    pub(crate) metrics: Arc<Metrics>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.metrics.inflight_finish();
    }
}

/// 预留清理守卫：请求被取消/提前返回且未结算时异步退款。
pub(crate) struct ReservationGuard {
    pub(crate) state: Arc<AppState>,
    pub(crate) ledger: LedgerContext,
    pub(crate) tenant_id: String,
    pub(crate) request_id: String,
    pub(crate) reservation: LedgerReservation,
    pub(crate) active: bool,
}

impl ReservationGuard {
    pub(crate) fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for ReservationGuard {
    fn drop(&mut self) {
        if !self.active || !self.ledger.strict {
            return;
        }
        let state = Arc::clone(&self.state);
        let ledger = self.ledger.clone();
        let tenant_id = self.tenant_id.clone();
        let request_id = self.request_id.clone();
        let reservation = self.reservation.clone();
        tokio::spawn(async move {
            if let Err(err) = ledger::refund(
                &state.redis,
                state.db.as_ref(),
                &ledger,
                &tenant_id,
                &request_id,
                &reservation,
            )
            .await
            {
                tracing::warn!(error = %err, request_id = %request_id, "async refund after drop failed");
            }
        });
    }
}
