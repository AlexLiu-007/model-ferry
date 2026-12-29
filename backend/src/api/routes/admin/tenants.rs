use crate::api::middleware::client_ip::ClientIp;
use crate::api::middleware::request_id::RequestId;
use crate::api::routes::admin::{RequireTenantDelete, RequireTenantManage, RequireTenantRead};
use crate::api::routes::parse_i64;
use crate::modules::auth::permissions::Permission;
use crate::modules::common::DomainError;
use crate::modules::tenants::dto::{ListTenantsQuery, UpdateTenantRequest};
use crate::modules::tenants::service::TenantsService;
use crate::state::AppState;
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{Extension, Json, Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list))
        .route("/tree", get(tree))
        .route("/{id}", get(find).patch(update).delete(delete_tenant))
        .route("/{id}/disabled-users", get(disabled_users))
}

async fn tree(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireTenantRead(admin): RequireTenantRead,
    query: Result<Query<ListTenantsQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = TenantsService::new(&state);
    match service
        .list_tree(page, page_size, query.keyword, query.status)
        .await
    {
        Ok(mut response) => {
            if !admin.can(Permission::WalletRead) {
                for item in &mut response.items {
                    item.tenant.balance = 0;
                }
            }
            Json(response).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireTenantRead(admin): RequireTenantRead,
    query: Result<Query<ListTenantsQuery>, QueryRejection>,
) -> Response {
    let invalid = || DomainError::InvalidRequest.into_response(&request_id.0);
    let Ok(Query(query)) = query else {
        return invalid();
    };
    let Some(page) = parse_i64(query.page.as_deref(), 1) else {
        return invalid();
    };
    let Some(page_size) = parse_i64(query.page_size.as_deref(), 20) else {
        return invalid();
    };
    let service = TenantsService::new(&state);
    match service
        .list(page, page_size, query.keyword, query.status)
        .await
    {
        Ok(mut response) => {
            if !admin.can(Permission::WalletRead) {
                for item in &mut response.items {
                    item.balance = 0;
                }
            }
            Json(response).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn find(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    RequireTenantRead(admin): RequireTenantRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantsService::new(&state);
    match service.find(tenant_id).await {
        Ok(mut found) => {
            if !admin.can(Permission::WalletRead) {
                found.balance = 0;
            }
            Json(found).into_response()
        }
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn disabled_users(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    _admin: RequireTenantRead,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantsService::new(&state);
    match service.disabled_users(tenant_id).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn update(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantManage(admin): RequireTenantManage,
    path: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<UpdateTenantRequest>, JsonRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let Ok(Json(request)) = payload else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantsService::new(&state);
    match service
        .update(
            admin.0.user.id,
            tenant_id,
            request,
            &request_id.0,
            client_ip.0,
        )
        .await
    {
        Ok(updated) => Json(updated).into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}

async fn delete_tenant(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    Extension(client_ip): Extension<ClientIp>,
    RequireTenantDelete(admin): RequireTenantDelete,
    path: Result<Path<Uuid>, PathRejection>,
) -> Response {
    let Ok(Path(tenant_id)) = path else {
        return DomainError::InvalidRequest.into_response(&request_id.0);
    };
    let service = TenantsService::new(&state);
    match service
        .delete(admin.0.user.id, tenant_id, &request_id.0, client_ip.0)
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => error.into_response(&request_id.0),
    }
}
