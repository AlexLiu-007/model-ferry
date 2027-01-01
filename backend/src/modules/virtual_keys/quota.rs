//! API Key 月度 Token 软配额与使用进度（供门户配置/查看 80% 预警）。

use crate::api::error::ApiError;
use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::portal::auth::PortalAuth;
use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::portal_auth::error::PortalError;
use crate::modules::virtual_keys::validation;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection};
use axum::extract::{Extension, Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

pub const AUDIT_QUOTA_UPDATED: &str = "virtual_key_quota_updated";
pub const ALERT_PERCENT: i64 = 80;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetKeyQuotaRequest {
    #[serde(default)]
    pub monthly_token_limit: Option<i64>,
}

#[derive(Serialize)]
pub struct KeyQuotaResponse {
    pub key_id: Uuid,
    pub monthly_token_limit: Option<i64>,
    pub monthly_tokens_used: i64,
    pub usage_percent: Option<i64>,
    pub alert: bool,
}

#[derive(FromRow)]
struct KeyAccessRow {
    created_by: Uuid,
    assigned_user_id: Option<Uuid>,
}

async fn key_access(
    pool: &PgPool,
    tenant_id: Uuid,
    key_id: Uuid,
) -> Result<Option<KeyAccessRow>, sqlx::Error> {
    sqlx::query_as::<_, KeyAccessRow>(
        "SELECT created_by, assigned_user_id FROM virtual_keys WHERE id = $1 AND tenant_id = $2",
    )
    .bind(key_id)
    .bind(tenant_id)
    .fetch_optional(pool)
    .await
}

pub async fn monthly_tokens_used(
    pool: &PgPool,
    tenant_id: Uuid,
    key_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(total_tokens), 0)::bigint FROM usage_requests \
         WHERE tenant_id = $1 AND key_id = $2 AND status = 'success' \
           AND created_at >= date_trunc('month', now())",
    )
    .bind(tenant_id)
    .bind(key_id)
    .fetch_one(pool)
    .await
}

async fn load_limit(pool: &PgPool, key_id: Uuid) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT monthly_token_limit FROM virtual_key_quotas WHERE key_id = $1")
        .bind(key_id)
        .fetch_optional(pool)
        .await
}

fn build_response(key_id: Uuid, limit: Option<i64>, used: i64) -> KeyQuotaResponse {
    let usage_percent = limit.map(|limit| {
        if limit > 0 {
            used.saturating_mul(100) / limit
        } else {
            0
        }
    });
    let alert = limit.is_some_and(|limit| {
        limit > 0 && used.saturating_mul(100) >= limit.saturating_mul(ALERT_PERCENT)
    });
    KeyQuotaResponse {
        key_id,
        monthly_token_limit: limit,
        monthly_tokens_used: used,
        usage_percent,
        alert,
    }
}

async fn response_for(
    pool: &PgPool,
    tenant_id: Uuid,
    key_id: Uuid,
    limit: Option<i64>,
) -> Result<KeyQuotaResponse, sqlx::Error> {
    let used = monthly_tokens_used(pool, tenant_id, key_id).await?;
    Ok(build_response(key_id, limit, used))
}

pub async fn get_quota(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let pool = state.db.writer();
    let access = match key_access(pool, auth.0.tenant_id, key_id).await {
        Ok(Some(access)) => access,
        Ok(None) => return PortalError::NotFound.into_response(&request_id.0),
        Err(error) => {
            tracing::error!(error = %error, "load key quota access failed");
            return PortalError::internal(error).into_response(&request_id.0);
        }
    };
    if !validation::visible_to(
        &auth.0.role,
        auth.0.user_id,
        access.created_by,
        access.assigned_user_id,
    ) {
        return PortalError::NotFound.into_response(&request_id.0);
    }
    let limit = match load_limit(pool, key_id).await {
        Ok(limit) => limit,
        Err(error) => {
            tracing::error!(error = %error, "load key quota failed");
            return PortalError::internal(error).into_response(&request_id.0);
        }
    };
    match response_for(pool, auth.0.tenant_id, key_id, limit).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => {
            tracing::error!(error = %error, "compute key quota usage failed");
            PortalError::internal(error).into_response(&request_id.0)
        }
    }
}

pub async fn set_quota(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    auth: PortalAuth,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<SetKeyQuotaRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(key_id)) = path else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return PortalError::InvalidRequest.into_response(&request_id.0);
    };
    if let Some(limit) = request.monthly_token_limit {
        if !validation::monthly_token_limit_is_valid(limit) {
            return PortalError::InvalidRequest.into_response(&request_id.0);
        }
    }
    let pool = state.db.writer();
    let access = match key_access(pool, auth.0.tenant_id, key_id).await {
        Ok(Some(access)) => access,
        Ok(None) => return PortalError::NotFound.into_response(&request_id.0),
        Err(error) => {
            tracing::error!(error = %error, "load key quota access failed");
            return PortalError::internal(error).into_response(&request_id.0);
        }
    };
    if !validation::can_manage(&auth.0.role, auth.0.user_id, access.created_by) {
        return PortalError::Forbidden.into_response(&request_id.0);
    }
    let mut transaction = match pool.begin().await {
        Ok(transaction) => transaction,
        Err(error) => {
            tracing::error!(error = %error, "begin key quota transaction failed");
            return PortalError::internal(error).into_response(&request_id.0);
        }
    };
    let result = match request.monthly_token_limit {
        Some(limit) => {
            sqlx::query(
                "INSERT INTO virtual_key_quotas (key_id, monthly_token_limit, updated_at) \
                 VALUES ($1, $2, now()) \
                 ON CONFLICT (key_id) DO UPDATE SET monthly_token_limit = $2, updated_at = now()",
            )
            .bind(key_id)
            .bind(limit)
            .execute(&mut *transaction)
            .await
        }
        None => {
            sqlx::query("DELETE FROM virtual_key_quotas WHERE key_id = $1")
                .bind(key_id)
                .execute(&mut *transaction)
                .await
        }
    };
    if let Err(error) = result {
        tracing::error!(error = %error, "update key quota failed");
        return PortalError::internal(error).into_response(&request_id.0);
    }
    let audit = AuditEntry {
        actor_type: "portal_user",
        actor_id: Some(auth.0.user_id),
        action: AUDIT_QUOTA_UPDATED,
        target_type: "virtual_key",
        target_id: Some(key_id.to_string()),
        detail: json!({
            "tenant_id": auth.0.tenant_id,
            "monthly_token_limit": request.monthly_token_limit,
            "updated_at": Utc::now(),
        }),
        request_id: Some(&request_id.0),
        ip_address: client_ip.0,
    };
    if let Err(error) = insert_audit_on(&mut transaction, &audit).await {
        tracing::error!(error = %error, "insert key quota audit failed");
        return PortalError::internal(error).into_response(&request_id.0);
    }
    if let Err(error) = transaction.commit().await {
        tracing::error!(error = %error, "commit key quota transaction failed");
        return PortalError::internal(error).into_response(&request_id.0);
    }
    match response_for(pool, auth.0.tenant_id, key_id, request.monthly_token_limit).await {
        Ok(response) => (StatusCode::OK, Json(response)).into_response(),
        Err(error) => {
            tracing::error!(error = %error, "compute key quota usage failed");
            ApiError::internal_error().into_response(&request_id.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_percent_and_alert_threshold() {
        let response = build_response(Uuid::nil(), Some(1000), 799);
        assert_eq!(response.usage_percent, Some(79));
        assert!(!response.alert);

        let response = build_response(Uuid::nil(), Some(1000), 800);
        assert_eq!(response.usage_percent, Some(80));
        assert!(response.alert);

        let response = build_response(Uuid::nil(), None, 500);
        assert_eq!(response.usage_percent, None);
        assert!(!response.alert);
    }
}
