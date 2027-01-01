//! 站内通知中心：列表、未读数、标记已读、按 dedupe_key 幂等写入。

use crate::api::error::ApiError;
use crate::api::routes::admin::AdminAuth;
use crate::api::routes::portal::auth::PortalAuth;
use crate::state::AppState;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

const LIST_LIMIT: i64 = 50;
const DEFAULT_LOW_BALANCE_THRESHOLD_MICRO: i64 = 10_000_000;

#[derive(Clone, Debug, FromRow, Serialize)]
pub struct NotificationItem {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub action_url: Option<String>,
    pub read_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
pub struct NotificationListResponse {
    pub items: Vec<NotificationItem>,
    pub unread_count: i64,
}

pub fn admin_notification_router() -> Router<AppState> {
    Router::new()
        .route("/", get(admin_list))
        .route("/read-all", post(admin_read_all))
        .route("/{id}/read", post(admin_read))
}

pub fn portal_notification_router() -> Router<AppState> {
    Router::new()
        .route("/", get(portal_list))
        .route("/read-all", post(portal_read_all))
        .route("/{id}/read", post(portal_read))
}

async fn admin_list(State(state): State<AppState>, admin: AdminAuth) -> Response {
    list_response(&state, "admin", admin.0.user.id).await
}

async fn portal_list(State(state): State<AppState>, auth: PortalAuth) -> Response {
    list_response(&state, "portal", auth.0.user_id).await
}

async fn list_response(state: &AppState, recipient_type: &str, recipient_id: Uuid) -> Response {
    ensure_context_notifications(state, recipient_type, recipient_id).await;
    let pool = state.db.writer();
    let items = match sqlx::query_as::<_, NotificationItem>(
        "SELECT id, kind, title, body, action_url, read_at, created_at \
         FROM notifications \
         WHERE recipient_type = $1 AND recipient_id = $2 \
         ORDER BY created_at DESC, id DESC LIMIT $3",
    )
    .bind(recipient_type)
    .bind(recipient_id)
    .bind(LIST_LIMIT)
    .fetch_all(pool)
    .await
    {
        Ok(items) => items,
        Err(error) => {
            tracing::error!(error = %error, "list notifications failed");
            return ApiError::internal_error().into_response("notifications");
        }
    };
    let unread_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notifications \
         WHERE recipient_type = $1 AND recipient_id = $2 AND read_at IS NULL",
    )
    .bind(recipient_type)
    .bind(recipient_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0);
    Json(NotificationListResponse {
        items,
        unread_count,
    })
    .into_response()
}

async fn admin_read(
    State(state): State<AppState>,
    admin: AdminAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(id)) = path else {
        return ApiError::invalid_request().into_response("notifications");
    };
    mark_read_response(&state, "admin", admin.0.user.id, id).await
}

async fn portal_read(
    State(state): State<AppState>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(id)) = path else {
        return ApiError::invalid_request().into_response("notifications");
    };
    mark_read_response(&state, "portal", auth.0.user_id, id).await
}

async fn mark_read_response(
    state: &AppState,
    recipient_type: &str,
    recipient_id: Uuid,
    id: Uuid,
) -> Response {
    let result = sqlx::query(
        "UPDATE notifications SET read_at = COALESCE(read_at, now()) \
         WHERE id = $1 AND recipient_type = $2 AND recipient_id = $3",
    )
    .bind(id)
    .bind(recipient_type)
    .bind(recipient_id)
    .execute(state.db.writer())
    .await;
    match result {
        Ok(rows) if rows.rows_affected() > 0 => axum::http::StatusCode::NO_CONTENT.into_response(),
        Ok(_) => ApiError::not_found().into_response("notifications"),
        Err(error) => {
            tracing::error!(error = %error, "mark notification read failed");
            ApiError::internal_error().into_response("notifications")
        }
    }
}

async fn admin_read_all(State(state): State<AppState>, admin: AdminAuth) -> Response {
    read_all_response(&state, "admin", admin.0.user.id).await
}

async fn portal_read_all(State(state): State<AppState>, auth: PortalAuth) -> Response {
    read_all_response(&state, "portal", auth.0.user_id).await
}

async fn read_all_response(state: &AppState, recipient_type: &str, recipient_id: Uuid) -> Response {
    match sqlx::query(
        "UPDATE notifications SET read_at = now() \
         WHERE recipient_type = $1 AND recipient_id = $2 AND read_at IS NULL",
    )
    .bind(recipient_type)
    .bind(recipient_id)
    .execute(state.db.writer())
    .await
    {
        Ok(result) => {
            Json(serde_json::json!({ "updated": result.rows_affected() })).into_response()
        }
        Err(error) => {
            tracing::error!(error = %error, "mark all notifications read failed");
            ApiError::internal_error().into_response("notifications")
        }
    }
}

/// 幂等写入通知；dedupe_key 相同则忽略。
pub async fn create_if_absent(
    pool: &PgPool,
    recipient_type: &str,
    recipient_id: Uuid,
    kind: &str,
    title: &str,
    body: &str,
    action_url: Option<&str>,
    dedupe_key: &str,
) {
    let result = sqlx::query(
        "INSERT INTO notifications \
         (recipient_type, recipient_id, kind, title, body, action_url, dedupe_key) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) \
         ON CONFLICT (recipient_type, recipient_id, dedupe_key) DO NOTHING",
    )
    .bind(recipient_type)
    .bind(recipient_id)
    .bind(kind)
    .bind(title)
    .bind(body)
    .bind(action_url)
    .bind(dedupe_key)
    .execute(pool)
    .await;
    if let Err(error) = result {
        tracing::warn!(error = %error, "create notification failed");
    }
}

/// 登录时按当前密码/余额状态补齐持久化通知（幂等）。
async fn ensure_context_notifications(state: &AppState, recipient_type: &str, recipient_id: Uuid) {
    let pool = state.db.writer();
    if recipient_type == "admin" {
        let row: Result<Option<(Option<DateTime<Utc>>, bool)>, sqlx::Error> = sqlx::query_as(
            "SELECT password_expires_at, password_must_change FROM admin_users WHERE id = $1",
        )
        .bind(recipient_id)
        .fetch_optional(pool)
        .await;
        if let Ok(Some((expires_at, must_change))) = row {
            if let Some(view) =
                crate::modules::auth::password_expiry::view(expires_at, must_change, Utc::now())
            {
                ensure_password_notification(pool, "admin", recipient_id, &view, "/").await;
            }
        }
        return;
    }
    let row: Result<Option<(Option<DateTime<Utc>>, bool, Uuid)>, sqlx::Error> = sqlx::query_as(
        "SELECT password_expires_at, password_must_change, tenant_id FROM users WHERE id = $1",
    )
    .bind(recipient_id)
    .fetch_optional(pool)
    .await;
    if let Ok(Some((expires_at, must_change, tenant_id))) = row {
        if let Some(view) =
            crate::modules::auth::password_expiry::view(expires_at, must_change, Utc::now())
        {
            ensure_password_notification(pool, "portal", recipient_id, &view, "/profile").await;
        }
        ensure_low_balance_notification(pool, recipient_id, tenant_id).await;
        ensure_key_quota_notifications(pool, recipient_id, tenant_id).await;
    }
}

async fn ensure_password_notification(
    pool: &PgPool,
    recipient_type: &str,
    recipient_id: Uuid,
    view: &crate::modules::auth::password_expiry::PasswordExpiryView,
    action_url: &str,
) {
    if !view.reminder_due && !view.change_required {
        return;
    }
    let title = if view.expired {
        "登录密码已过期"
    } else if view.must_change {
        "正在使用临时密码"
    } else {
        "登录密码即将到期"
    };
    let body = format!(
        "密码将在 {} 到期（剩余 {} 天），请及时修改密码。",
        view.expires_at.format("%Y-%m-%d %H:%M UTC"),
        view.days_remaining
    );
    let dedupe_key = format!("password_expiry:{}", view.expires_at.timestamp());
    create_if_absent(
        pool,
        recipient_type,
        recipient_id,
        "password_expiry",
        title,
        &body,
        Some(action_url),
        &dedupe_key,
    )
    .await;
}

async fn ensure_low_balance_notification(pool: &PgPool, recipient_id: Uuid, tenant_id: Uuid) {
    let threshold = std::env::var("LOW_BALANCE_THRESHOLD_MICRO")
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_LOW_BALANCE_THRESHOLD_MICRO);
    let balance: Option<i64> =
        sqlx::query_scalar("SELECT balance FROM wallets WHERE tenant_id = $1")
            .bind(tenant_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    if let Some(balance) = balance {
        if balance < threshold {
            let day = Utc::now().format("%Y-%m-%d");
            let dedupe_key = format!("low_balance:{tenant_id}:{day}");
            let body = format!(
                "当前账户余额为 {:.2} 元，低于预警阈值 {:.2} 元，请及时充值。",
                balance as f64 / 1_000_000.0,
                threshold as f64 / 1_000_000.0
            );
            create_if_absent(
                pool,
                "portal",
                recipient_id,
                "low_balance",
                "账户余额不足预警",
                &body,
                Some("/recharge"),
                &dedupe_key,
            )
            .await;
        }
    }
}

/// 供登录/重置密码流程调用的密码到期通知入口。
pub async fn notify_password_expiry(
    pool: &PgPool,
    recipient_type: &str,
    recipient_id: Uuid,
    view: &crate::modules::auth::password_expiry::PasswordExpiryView,
) {
    let action_url = if recipient_type == "admin" {
        "/"
    } else {
        "/profile"
    };
    ensure_password_notification(pool, recipient_type, recipient_id, view, action_url).await;
}

/// 供登录流程调用的低余额通知入口。
pub async fn notify_low_balance(pool: &PgPool, recipient_id: Uuid, tenant_id: Uuid) {
    ensure_low_balance_notification(pool, recipient_id, tenant_id).await;
}

/// 供登录流程调用的 API Key 月度配额预警入口。
pub async fn notify_key_quota(pool: &PgPool, recipient_id: Uuid, tenant_id: Uuid) {
    ensure_key_quota_notifications(pool, recipient_id, tenant_id).await;
}

/// 检查租户下有月度软配额的 Key：当前自然月用量 >= 80% 时写入站内预警（按月+Key 去重）。
async fn ensure_key_quota_notifications(pool: &PgPool, recipient_id: Uuid, tenant_id: Uuid) {
    #[derive(sqlx::FromRow)]
    struct QuotaRow {
        key_id: Uuid,
        key_name: String,
        monthly_token_limit: i64,
        used_tokens: i64,
    }
    let rows = sqlx::query_as::<_, QuotaRow>(
        "SELECT vk.id AS key_id, vk.name AS key_name, q.monthly_token_limit, \
                COALESCE((SELECT SUM(r.total_tokens) FROM usage_requests r \
                          WHERE r.key_id = vk.id AND r.tenant_id = vk.tenant_id \
                            AND r.status = 'success' \
                            AND r.created_at >= date_trunc('month', now())), 0)::bigint AS used_tokens \
         FROM virtual_key_quotas q \
         JOIN virtual_keys vk ON vk.id = q.key_id \
         WHERE vk.tenant_id = $1 AND vk.status = 'active' AND vk.approval_status = 'approved'",
    )
    .bind(tenant_id)
    .fetch_all(pool)
    .await;
    let Ok(rows) = rows else {
        return;
    };
    let month = Utc::now().format("%Y-%m");
    for row in rows {
        if row.monthly_token_limit <= 0 {
            continue;
        }
        let percent = row.used_tokens.saturating_mul(100) / row.monthly_token_limit;
        if percent < 80 {
            continue;
        }
        let title = if percent >= 100 {
            "API Key 月度配额已用完"
        } else {
            "API Key 月度配额即将用完"
        };
        let body = format!(
            "API Key「{}」本月已使用 {} tokens，达到月度软配额 {} tokens 的 {}%。",
            row.key_name, row.used_tokens, row.monthly_token_limit, percent
        );
        let dedupe_key = format!("key_quota:{}:{}:80", row.key_id, month);
        create_if_absent(
            pool,
            "portal",
            recipient_id,
            "key_quota_warning",
            title,
            &body,
            Some("/keys"),
            &dedupe_key,
        )
        .await;
    }
}
