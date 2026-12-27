//! API 文档端点（FastAPI 风格）：`GET /docs`（Swagger UI）、`GET /openapi.json`、`GET /`（302 → `/docs`）。
//! 不鉴权、不访问快照；即使快照未加载也始终可用。

use crate::api::openapi::openapi_document;
use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;

const DOCS_HTML: &str = r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>ModelFerry Gateway Docs</title>
  <link rel="icon" href="data:," />
  <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css" />
  <style>
    html { box-sizing: border-box; overflow-y: scroll; }
    *, *:before, *:after { box-sizing: inherit; }
    body { margin: 0; background: #fafafa; }
    .swagger-ui .topbar { display: none; }
    .swagger-ui .info { margin: 32px 0 20px; }
    .swagger-ui .info .title { font-size: 30px; }
    .swagger-ui .scheme-container { background: #fff; box-shadow: none; border-bottom: 1px solid #e5e7eb; }
    .mf-docs-footer { padding: 16px 24px 24px; color: #6b7280; font-size: 12px; text-align: center; }
    .mf-docs-footer a { color: #2563eb; text-decoration: none; }
  </style>
</head>
<body>
  <div id="swagger-ui"></div>
  <div class="mf-docs-footer">
    ModelFerry Gateway API · <a href="/openapi.json">/openapi.json</a> · OpenAPI 3.1.0
  </div>
  <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js" crossorigin></script>
  <script>
    window.onload = function () {
      window.ui = SwaggerUIBundle({
        url: '/openapi.json',
        dom_id: '#swagger-ui',
        deepLinking: true,
        persistAuthorization: true,
        docExpansion: 'list',
        defaultModelsExpandDepth: 1,
        displayRequestDuration: true,
        tryItOutEnabled: true,
        layout: 'BaseLayout'
      });
    };
  </script>
</body>
</html>
"#;

pub(crate) async fn docs_page() -> Response {
    let mut response = Response::new(Body::from(DOCS_HTML));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    response
}

pub(crate) async fn openapi_json() -> Response {
    let body = openapi_document().to_string();
    let mut response = Response::new(Body::from(body));
    *response.status_mut() = StatusCode::OK;
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    response
}

pub(crate) async fn redirect_root() -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::FOUND;
    response
        .headers_mut()
        .insert(header::LOCATION, HeaderValue::from_static("/docs"));
    response
}
