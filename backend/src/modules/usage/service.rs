use crate::modules::common::DomainError;
use crate::modules::portal_auth::dto::AuthenticatedPortalUser;
use crate::modules::portal_auth::error::PortalError;
use crate::modules::portal_auth::service::ROLE_OWNER;
use crate::modules::usage::dto::{
    AdminUsageReportQuery, AdminUsageRequestsQuery, PortalUsageOverview, PortalUsageReportQuery,
    PortalUsageReportResponse, PortalUsageRequestDetail, PortalUsageRequestListResponse,
    PortalUsageRequestsQuery, UsageModelListResponse, UsageOverview, UsageOverviewQuery,
    UsageReportResponse, UsageRequestDetail, UsageRequestListResponse,
};
use crate::modules::usage::dto::{PortalUsageReportItem, UsageReportItem};
use crate::modules::usage::export;
use crate::modules::usage::repository::{self, RequestFilter};
use crate::modules::usage::validation::{self, DefaultRange, GroupBySurface, TimeRange};
use crate::state::AppState;
use chrono::{Duration, Utc};
use sqlx::PgPool;
use uuid::Uuid;

const MAX_REQUEST_ID_CHARS: usize = 256;

/// 查询作用域：admin 为可选租户过滤；portal 固定租户 + 可选成员可见性过滤（`None` = owner）。
#[derive(Clone, Copy)]
enum Scope {
    Admin {
        tenant_id: Option<Uuid>,
    },
    Portal {
        tenant_id: Uuid,
        viewer: Option<Uuid>,
    },
}

impl Scope {
    fn parts(self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Self::Admin { tenant_id } => (tenant_id, None),
            Self::Portal { tenant_id, viewer } => (Some(tenant_id), viewer),
        }
    }
}

struct ListParams {
    keyword: Option<String>,
    model: Option<String>,
    status: Option<String>,
    key_prefix: Option<String>,
    from: Option<String>,
    to: Option<String>,
    page: i64,
    page_size: i64,
}

struct ReportParams {
    from: Option<String>,
    to: Option<String>,
    model: Option<String>,
    group_by: Option<String>,
    surface: GroupBySurface,
    page: i64,
    page_size: i64,
}

pub struct UsageService {
    pool: PgPool,
}

impl UsageService {
    /// 全部查询走 reader 池（`DB_REPLICA_URL` 未配置时回退 primary 并告警）。
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.reader().clone(),
        }
    }

    pub async fn admin_model_options(&self) -> Result<UsageModelListResponse, DomainError> {
        let items = repository::distinct_models(&self.pool, None, None)
            .await
            .map_err(DomainError::internal)?;
        Ok(UsageModelListResponse { items })
    }

    pub async fn portal_model_options(
        &self,
        actor: &AuthenticatedPortalUser,
    ) -> Result<UsageModelListResponse, PortalError> {
        let (tenant_id, viewer) = portal_scope(actor).parts();
        let items = repository::distinct_models(&self.pool, tenant_id, viewer)
            .await
            .map_err(DomainError::internal)?;
        Ok(UsageModelListResponse { items })
    }

    pub async fn admin_list_requests(
        &self,
        query: AdminUsageRequestsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<UsageRequestListResponse, DomainError> {
        let tenant_id = optional_uuid(query.tenant_id)?;
        let params = ListParams {
            keyword: query.keyword,
            model: query.model,
            status: query.status,
            key_prefix: query.key_prefix,
            from: query.from,
            to: query.to,
            page,
            page_size,
        };
        self.list_requests_inner(Scope::Admin { tenant_id }, params)
            .await
    }

    pub async fn portal_list_requests(
        &self,
        actor: &AuthenticatedPortalUser,
        query: PortalUsageRequestsQuery,
        page: i64,
        page_size: i64,
    ) -> Result<PortalUsageRequestListResponse, PortalError> {
        let params = ListParams {
            keyword: query.keyword,
            model: query.model,
            status: query.status,
            key_prefix: query.key_prefix,
            from: query.from,
            to: query.to,
            page,
            page_size,
        };
        Ok(self
            .list_requests_inner(portal_scope(actor), params)
            .await?
            .into())
    }

    async fn list_requests_inner(
        &self,
        scope: Scope,
        params: ListParams,
    ) -> Result<UsageRequestListResponse, DomainError> {
        let offset = validation::pagination_offset(params.page, params.page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let range = parse_request_range(params.from, params.to)?;
        let keyword_pattern = validation::normalize_keyword(params.keyword);
        let model = optional_text(params.model);
        let status = optional_status(params.status)?;
        let key_prefix = optional_text(params.key_prefix);
        let (tenant_id, viewer) = scope.parts();
        let filter = RequestFilter {
            tenant_id,
            viewer,
            keyword_pattern: keyword_pattern.as_deref(),
            model: model.as_deref(),
            status: status.as_deref(),
            key_prefix: key_prefix.as_deref(),
            from: range.from,
            to: range.to,
        };
        let total = repository::count_requests(&self.pool, &filter)
            .await
            .map_err(DomainError::internal)?;
        let items = repository::list_requests(&self.pool, &filter, params.page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        Ok(UsageRequestListResponse {
            items,
            total,
            page: params.page,
            page_size: params.page_size,
        })
    }

    pub async fn admin_request_detail(
        &self,
        request_id: &str,
    ) -> Result<UsageRequestDetail, DomainError> {
        self.request_detail_inner(None, None, request_id, true)
            .await
    }

    pub async fn portal_request_detail(
        &self,
        actor: &AuthenticatedPortalUser,
        request_id: &str,
    ) -> Result<PortalUsageRequestDetail, PortalError> {
        let (tenant_id, viewer) = portal_scope(actor).parts();
        Ok(self
            .request_detail_inner(tenant_id, viewer, request_id, false)
            .await?
            .into())
    }

    async fn request_detail_inner(
        &self,
        tenant_id: Option<Uuid>,
        viewer: Option<Uuid>,
        request_id: &str,
        include_attempts: bool,
    ) -> Result<UsageRequestDetail, DomainError> {
        let request_id = request_id.trim();
        if request_id.is_empty() || request_id.chars().count() > MAX_REQUEST_ID_CHARS {
            return Err(DomainError::InvalidRequest);
        }
        let row = repository::find_request(&self.pool, request_id, tenant_id, viewer)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let attempts = if include_attempts {
            repository::list_attempts(&self.pool, request_id)
                .await
                .map_err(DomainError::internal)?
        } else {
            Vec::new()
        };
        let items = repository::list_request_items(&self.pool, request_id)
            .await
            .map_err(DomainError::internal)?;
        let (ledger, audit) = if include_attempts {
            let ledger = repository::list_request_ledger(&self.pool, request_id)
                .await
                .map_err(DomainError::internal)?;
            let audit = repository::list_request_audit(&self.pool, request_id)
                .await
                .map_err(DomainError::internal)?;
            (ledger, audit)
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(row.into_detail(attempts, items, ledger, audit))
    }

    pub async fn admin_overview(
        &self,
        query: UsageOverviewQuery,
    ) -> Result<UsageOverview, DomainError> {
        self.overview_inner(Scope::Admin { tenant_id: None }, query)
            .await
    }

    pub async fn portal_overview(
        &self,
        actor: &AuthenticatedPortalUser,
        query: UsageOverviewQuery,
    ) -> Result<PortalUsageOverview, PortalError> {
        Ok(self
            .overview_inner(portal_scope(actor), query)
            .await?
            .into())
    }

    async fn overview_inner(
        &self,
        scope: Scope,
        query: UsageOverviewQuery,
    ) -> Result<UsageOverview, DomainError> {
        let range = validation::parse_time_range(
            query.from.as_deref(),
            query.to.as_deref(),
            DefaultRange::TodayShanghai,
            Utc::now(),
        )
        .ok_or(DomainError::InvalidRequest)?;
        let (tenant_id, viewer) = scope.parts();
        let filter = RequestFilter {
            tenant_id,
            viewer,
            keyword_pattern: None,
            model: None,
            status: None,
            key_prefix: None,
            from: range.from,
            to: range.to,
        };
        let totals = repository::overview_totals(&self.pool, &filter)
            .await
            .map_err(DomainError::internal)?;
        let days = repository::overview_days(&self.pool, &filter)
            .await
            .map_err(DomainError::internal)?;
        let hourly_range = matches!((range.from, range.to), (Some(from), Some(to)) if to - from <= Duration::days(7));
        let hours = if hourly_range {
            repository::overview_hours(&self.pool, &filter)
                .await
                .map_err(DomainError::internal)?
        } else {
            Vec::new()
        };
        let channels = repository::overview_channels(&self.pool, &filter)
            .await
            .map_err(DomainError::internal)?;
        Ok(UsageOverview {
            requests: totals.requests,
            success_count: totals.success_count,
            error_count: totals.error_count,
            canceled_count: totals.canceled_count,
            success_rate: validation::success_rate(totals.success_count, totals.requests),
            prompt_tokens: totals.prompt_tokens,
            completion_tokens: totals.completion_tokens,
            cache_write_tokens: totals.cache_write_tokens,
            cached_input_tokens: totals.cached_input_tokens,
            cache_hit_rate: validation::cache_hit_rate(
                totals.cached_input_tokens,
                totals.cache_input_tokens,
            ),
            total_tokens: totals.total_tokens,
            cost_micro: totals.cost_micro,
            upstream_cost_micro: totals.upstream_cost_micro,
            profit_micro: validation::profit_micro(totals.cost_micro, totals.upstream_cost_micro),
            avg_ttft_ms: totals.avg_ttft_ms,
            avg_duration_ms: totals.avg_duration_ms,
            days,
            hours,
            channels,
        })
    }

    pub async fn admin_report(
        &self,
        query: AdminUsageReportQuery,
        page: i64,
        page_size: i64,
    ) -> Result<UsageReportResponse, DomainError> {
        let tenant_id = optional_uuid(query.tenant_id)?;
        let params = ReportParams {
            from: query.from,
            to: query.to,
            model: query.model,
            group_by: query.group_by,
            surface: GroupBySurface::Admin,
            page,
            page_size,
        };
        self.report_inner(Scope::Admin { tenant_id }, params).await
    }

    pub async fn portal_report(
        &self,
        actor: &AuthenticatedPortalUser,
        query: PortalUsageReportQuery,
        page: i64,
        page_size: i64,
    ) -> Result<PortalUsageReportResponse, PortalError> {
        let params = ReportParams {
            from: query.from,
            to: query.to,
            model: query.model,
            group_by: query.group_by,
            surface: GroupBySurface::Portal,
            page,
            page_size,
        };
        Ok(self.report_inner(portal_scope(actor), params).await?.into())
    }

    pub async fn admin_report_export(
        &self,
        query: AdminUsageReportQuery,
    ) -> Result<String, DomainError> {
        let tenant_id = optional_uuid(query.tenant_id)?;
        let (group_by, rows) = self
            .report_export_rows(
                Scope::Admin { tenant_id },
                query.from,
                query.to,
                query.model,
                query.group_by,
                GroupBySurface::Admin,
            )
            .await?;
        Ok(export::admin_report_csv(&rows, group_by))
    }

    pub async fn portal_report_export(
        &self,
        actor: &AuthenticatedPortalUser,
        query: PortalUsageReportQuery,
    ) -> Result<String, PortalError> {
        let (group_by, rows) = self
            .report_export_rows(
                portal_scope(actor),
                query.from,
                query.to,
                query.model,
                query.group_by,
                GroupBySurface::Portal,
            )
            .await?;
        let items: Vec<PortalUsageReportItem> = rows.into_iter().map(Into::into).collect();
        Ok(export::portal_report_csv(&items, group_by))
    }

    async fn report_export_rows(
        &self,
        scope: Scope,
        from: Option<String>,
        to: Option<String>,
        model: Option<String>,
        group_by: Option<String>,
        surface: GroupBySurface,
    ) -> Result<
        (
            crate::modules::usage::validation::GroupBy,
            Vec<UsageReportItem>,
        ),
        DomainError,
    > {
        let group_by = validation::parse_group_by(group_by.as_deref(), surface)
            .ok_or(DomainError::InvalidRequest)?;
        let range = validation::parse_time_range(
            from.as_deref(),
            to.as_deref(),
            DefaultRange::Days(validation::DEFAULT_REPORT_DAYS),
            Utc::now(),
        )
        .ok_or(DomainError::InvalidRequest)?;
        let (tenant_id, viewer) = scope.parts();
        let model = optional_text(model);
        let filter = RequestFilter {
            tenant_id,
            viewer,
            keyword_pattern: None,
            model: model.as_deref(),
            status: None,
            key_prefix: None,
            from: range.from,
            to: range.to,
        };
        let rows = repository::report_rows(&self.pool, &filter, group_by, i64::MAX, 0)
            .await
            .map_err(DomainError::internal)?;
        Ok((group_by, rows.into_iter().map(Into::into).collect()))
    }

    async fn report_inner(
        &self,
        scope: Scope,
        params: ReportParams,
    ) -> Result<UsageReportResponse, DomainError> {
        let group_by = validation::parse_group_by(params.group_by.as_deref(), params.surface)
            .ok_or(DomainError::InvalidRequest)?;
        let offset = validation::pagination_offset(params.page, params.page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let range = validation::parse_time_range(
            params.from.as_deref(),
            params.to.as_deref(),
            DefaultRange::Days(validation::DEFAULT_REPORT_DAYS),
            Utc::now(),
        )
        .ok_or(DomainError::InvalidRequest)?;
        let (tenant_id, viewer) = scope.parts();
        let model = optional_text(params.model);
        let filter = RequestFilter {
            tenant_id,
            viewer,
            keyword_pattern: None,
            model: model.as_deref(),
            status: None,
            key_prefix: None,
            from: range.from,
            to: range.to,
        };
        let total = repository::count_report(&self.pool, &filter, group_by)
            .await
            .map_err(DomainError::internal)?;
        let rows = repository::report_rows(&self.pool, &filter, group_by, params.page_size, offset)
            .await
            .map_err(DomainError::internal)?;
        Ok(UsageReportResponse {
            items: rows.into_iter().map(Into::into).collect(),
            total,
            page: params.page,
            page_size: params.page_size,
        })
    }
}

fn portal_scope(actor: &AuthenticatedPortalUser) -> Scope {
    let viewer = (actor.role != ROLE_OWNER).then_some(actor.user_id);
    Scope::Portal {
        tenant_id: actor.tenant_id,
        viewer,
    }
}

fn parse_request_range(from: Option<String>, to: Option<String>) -> Result<TimeRange, DomainError> {
    validation::parse_time_range(
        from.as_deref(),
        to.as_deref(),
        DefaultRange::None,
        Utc::now(),
    )
    .ok_or(DomainError::InvalidRequest)
}

fn optional_uuid(raw: Option<String>) -> Result<Option<Uuid>, DomainError> {
    match raw.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => Uuid::parse_str(value)
            .map(Some)
            .map_err(|_| DomainError::InvalidRequest),
    }
}

fn optional_text(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn optional_status(raw: Option<String>) -> Result<Option<String>, DomainError> {
    match optional_text(raw) {
        None => Ok(None),
        Some(value) if validation::status_is_valid(&value) => Ok(Some(value)),
        Some(_) => Err(DomainError::InvalidRequest),
    }
}
