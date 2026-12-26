//! 账本计划：reserve / commit / refund 金额与幂等键 `usage:{request_id}:reserve|commit|refund`。

use crate::model::{LedgerEntry, LedgerKind, LedgerOutcome, LedgerPlan, PriceError};

pub fn reserve_key(request_id: &str) -> String {
    format!("usage:{request_id}:reserve")
}

pub fn commit_key(request_id: &str) -> String {
    format!("usage:{request_id}:commit")
}

pub fn refund_key(request_id: &str) -> String {
    format!("usage:{request_id}:refund")
}

/// 生成账本计划（ADR-007 §8.2/§8.3）：
/// - `reserve_micro > 0` 表示 strict 预留过：先 reserve(+frozen)，成功 commit(-charge, -frozen)，失败/取消/孤儿 refund(0, -frozen)；
/// - `reserve_micro == 0` 表示 soft 未预留：成功仅 commit(-charge, 0)，失败无账本动作。
///
/// 失败/取消/孤儿一律 0 计费（落地前调用方已按 0 计费）。
pub fn plan_ledger(
    reserve_micro: i64,
    charge_micro: i64,
    outcome: LedgerOutcome,
    request_id: &str,
) -> Result<LedgerPlan, PriceError> {
    if reserve_micro < 0 || charge_micro < 0 {
        return Err(PriceError::InvalidRequest(
            "negative ledger amount".to_owned(),
        ));
    }
    if request_id.trim().is_empty() {
        return Err(PriceError::InvalidRequest(
            "request_id must not be empty".to_owned(),
        ));
    }
    let reserve_key = reserve_key(request_id);
    let commit_key = commit_key(request_id);
    let refund_key = refund_key(request_id);
    let reserve = if reserve_micro > 0 {
        Some(LedgerEntry {
            kind: LedgerKind::Reserve,
            request_id: request_id.to_owned(),
            idempotency_key: reserve_key.clone(),
            amount: 0,
            frozen_delta: reserve_micro,
        })
    } else {
        None
    };
    match outcome {
        LedgerOutcome::Success => {
            let commit = LedgerEntry {
                kind: LedgerKind::Commit,
                request_id: request_id.to_owned(),
                idempotency_key: commit_key.clone(),
                amount: charge_micro.checked_neg().ok_or(PriceError::Overflow)?,
                frozen_delta: reserve_micro.checked_neg().ok_or(PriceError::Overflow)?,
            };
            Ok(LedgerPlan {
                request_id: request_id.to_owned(),
                reserve_micro,
                commit_micro: charge_micro,
                refund_micro: 0,
                reserve,
                commit: Some(commit),
                refund: None,
                reserve_key,
                commit_key,
                refund_key,
            })
        }
        LedgerOutcome::Failed | LedgerOutcome::Canceled | LedgerOutcome::Orphan => {
            let refund = if reserve_micro > 0 {
                Some(LedgerEntry {
                    kind: LedgerKind::Refund,
                    request_id: request_id.to_owned(),
                    idempotency_key: refund_key.clone(),
                    amount: 0,
                    frozen_delta: reserve_micro.checked_neg().ok_or(PriceError::Overflow)?,
                })
            } else {
                None
            };
            Ok(LedgerPlan {
                request_id: request_id.to_owned(),
                reserve_micro,
                commit_micro: 0,
                refund_micro: reserve_micro,
                reserve,
                commit: None,
                refund,
                reserve_key,
                commit_key,
                refund_key,
            })
        }
    }
}
