use crate::api::error::ApiError;
use crate::api::middleware::request_id::RequestId;
use axum::extract::Extension;
use axum::response::Response;

pub async fn not_found(Extension(request_id): Extension<RequestId>) -> Response {
    ApiError::not_found().into_response(&request_id.0)
}

pub async fn method_not_allowed(Extension(request_id): Extension<RequestId>) -> Response {
    ApiError::method_not_allowed().into_response(&request_id.0)
}
