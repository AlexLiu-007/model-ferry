use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgConnection, Postgres};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerKind {
    Reserve,
    Commit,
    Refund,
    Topup,
    RechargeApprove,
    RechargeReject,
    Adjust,
}

impl LedgerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserve => "reserve",
            Self::Commit => "commit",
            Self::Refund => "refund",
            Self::Topup => "topup",
            Self::RechargeApprove => "recharge_approve",
            Self::RechargeReject => "recharge_reject",
            Self::Adjust => "adjust",
        }
    }
}

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct LedgerEntrySummary {
    pub id: Uuid,
    pub idempotency_key: String,
    pub tenant_id: Uuid,
    pub wallet_id: Uuid,
    pub user_id: Option<Uuid>,
    pub kind: String,
    pub amount: i64,
    pub balance_after: i64,
    pub frozen_delta: i64,
    pub frozen_after: i64,
    pub ref_id: Option<String>,
    pub operator_type: Option<String>,
    pub operator_id: Option<String>,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

pub struct NewLedgerEntry {
    pub idempotency_key: String,
    pub tenant_id: Uuid,
    pub wallet_id: Uuid,
    pub user_id: Option<Uuid>,
    pub kind: LedgerKind,
    pub amount: i64,
    pub ref_id: Option<String>,
    pub operator_type: String,
    pub operator_id: String,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WalletSnapshot {
    pub balance: i64,
    pub version: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlannedBalance {
    pub balance: i64,
    pub version: i64,
    pub applied: bool,
}

#[derive(Debug)]
pub enum AppendOutcome {
    Applied {
        entry: LedgerEntrySummary,
        balance: i64,
        version: i64,
    },
    Duplicate {
        entry: LedgerEntrySummary,
        balance: i64,
        version: i64,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum LedgerError {
    #[error("amount must not be zero")]
    InvalidAmount,
    #[error("balance overflow")]
    BalanceOverflow,
    #[error("wallet not found")]
    NotFound,
    #[error("ledger operation failed")]
    Database(#[source] sqlx::Error),
}

#[derive(FromRow)]
struct WalletLockRow {
    id: Uuid,
    balance: i64,
    frozen: i64,
    version: i64,
}

pub fn plan_apply(
    amount: i64,
    wallet: WalletSnapshot,
    duplicate: bool,
) -> Result<PlannedBalance, LedgerError> {
    if amount == 0 {
        return Err(LedgerError::InvalidAmount);
    }
    if duplicate {
        return Ok(PlannedBalance {
            balance: wallet.balance,
            version: wallet.version,
            applied: false,
        });
    }
    let balance = wallet
        .balance
        .checked_add(amount)
        .ok_or(LedgerError::BalanceOverflow)?;
    let version = wallet
        .version
        .checked_add(1)
        .ok_or(LedgerError::BalanceOverflow)?;
    Ok(PlannedBalance {
        balance,
        version,
        applied: true,
    })
}

pub async fn append_entry(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    entry: NewLedgerEntry,
) -> Result<AppendOutcome, LedgerError> {
    if entry.amount == 0 {
        return Err(LedgerError::InvalidAmount);
    }
    let wallet = sqlx::query_as::<_, WalletLockRow>(
        "SELECT id, balance, frozen, version FROM wallets WHERE id = $1 AND tenant_id = $2 FOR UPDATE",
    )
    .bind(entry.wallet_id)
    .bind(entry.tenant_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(LedgerError::Database)?
    .ok_or(LedgerError::NotFound)?;

    let inserted = sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO quota_ledger \
         (idempotency_key, tenant_id, wallet_id, user_id, kind, amount, balance_after, \
          frozen_delta, frozen_after, ref_id, operator_type, operator_id, note) \
         VALUES ($1, $2, $3, $4, $5, $6, 0, 0, $7, $8, $9, $10, $11) \
         ON CONFLICT (idempotency_key) DO NOTHING \
         RETURNING id",
    )
    .bind(&entry.idempotency_key)
    .bind(entry.tenant_id)
    .bind(entry.wallet_id)
    .bind(entry.user_id)
    .bind(entry.kind.as_str())
    .bind(entry.amount)
    .bind(wallet.frozen)
    .bind(&entry.ref_id)
    .bind(&entry.operator_type)
    .bind(&entry.operator_id)
    .bind(&entry.note)
    .fetch_optional(&mut **tx)
    .await
    .map_err(LedgerError::Database)?;

    match inserted {
        None => {
            let existing = find_by_idempotency_key(tx, &entry.idempotency_key)
                .await?
                .ok_or(LedgerError::NotFound)?;
            Ok(AppendOutcome::Duplicate {
                entry: existing,
                balance: wallet.balance,
                version: wallet.version,
            })
        }
        Some(entry_id) => {
            let (balance, version): (i64, i64) = sqlx::query_as(
                "UPDATE wallets SET balance = balance + $2, version = version + 1, updated_at = now() \
                 WHERE id = $1 RETURNING balance, version",
            )
            .bind(wallet.id)
            .bind(entry.amount)
            .fetch_one(&mut **tx)
            .await
            .map_err(LedgerError::Database)?;
            sqlx::query("UPDATE quota_ledger SET balance_after = $2 WHERE id = $1")
                .bind(entry_id)
                .bind(balance)
                .execute(&mut **tx)
                .await
                .map_err(LedgerError::Database)?;
            let applied = find_by_idempotency_key(tx, &entry.idempotency_key)
                .await?
                .ok_or(LedgerError::NotFound)?;
            Ok(AppendOutcome::Applied {
                entry: applied,
                balance,
                version,
            })
        }
    }
}

async fn find_by_idempotency_key(
    connection: &mut PgConnection,
    idempotency_key: &str,
) -> Result<Option<LedgerEntrySummary>, LedgerError> {
    sqlx::query_as::<_, LedgerEntrySummary>(
        "SELECT id, idempotency_key, tenant_id, wallet_id, user_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note, created_at \
         FROM quota_ledger WHERE idempotency_key = $1",
    )
    .bind(idempotency_key)
    .fetch_optional(connection)
    .await
    .map_err(LedgerError::Database)
}

pub async fn count_entries(
    connection: &mut PgConnection,
    wallet_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM quota_ledger WHERE wallet_id = $1")
        .bind(wallet_id)
        .fetch_one(connection)
        .await
}

pub async fn list_entries(
    connection: &mut PgConnection,
    wallet_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<LedgerEntrySummary>, sqlx::Error> {
    sqlx::query_as::<_, LedgerEntrySummary>(
        "SELECT id, idempotency_key, tenant_id, wallet_id, user_id, kind, amount, balance_after, \
                frozen_delta, frozen_after, ref_id, operator_type, operator_id, note, created_at \
         FROM quota_ledger WHERE wallet_id = $1 \
         ORDER BY created_at DESC, id DESC \
         LIMIT $2 OFFSET $3",
    )
    .bind(wallet_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(connection)
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_plan_is_idempotent_and_keeps_ledger_sum_invariant() {
        let mut wallet = WalletSnapshot {
            balance: 0,
            version: 0,
        };
        let mut ledger_sum: i64 = 0;
        let idempotency_key = "topup-1";

        let mut applied = Vec::new();
        for (key, amount) in [(idempotency_key, 100_i64), ("adjust-1", -30)] {
            let plan = plan_apply(amount, wallet.clone(), false).expect("valid entry");
            assert!(plan.applied);
            wallet = WalletSnapshot {
                balance: plan.balance,
                version: plan.version,
            };
            ledger_sum += amount;
            applied.push((key, plan));
            assert_eq!(wallet.balance, ledger_sum);
        }
        assert_eq!(applied[0].1.balance, 100);
        assert_eq!(applied[0].1.version, 1);
        assert_eq!(applied[1].1.balance, 70);
        assert_eq!(applied[1].1.version, 2);

        let duplicate = plan_apply(100, wallet.clone(), true).expect("duplicate is accepted");
        assert!(!duplicate.applied);
        assert_eq!(duplicate.balance, wallet.balance);
        assert_eq!(duplicate.version, wallet.version);
        assert_eq!(ledger_sum, 70);

        assert!(matches!(
            plan_apply(0, wallet.clone(), false),
            Err(LedgerError::InvalidAmount)
        ));
        assert!(matches!(
            plan_apply(
                i64::MAX,
                WalletSnapshot {
                    balance: 1,
                    version: 0
                },
                false
            ),
            Err(LedgerError::BalanceOverflow)
        ));
        assert_eq!(LedgerKind::RechargeApprove.as_str(), "recharge_approve");
        assert_eq!(LedgerKind::Adjust.as_str(), "adjust");
    }
}
