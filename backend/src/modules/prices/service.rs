use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_unique_violation, DomainError};
use crate::modules::prices::dto::{
    CreateModelPriceRequest, ListModelPricesQuery, ModelPriceListResponse, UpdateModelPriceRequest,
};
use crate::modules::prices::repository::{
    self, ModelPriceSummary, ModelPriceUpdate, NewModelPrice,
};
use crate::modules::prices::validation;
use crate::state::AppState;
use serde_json::json;
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub struct PricesService {
    pool: PgPool,
}

impl PricesService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(
        &self,
        query: ListModelPricesQuery,
        page: i64,
        page_size: i64,
    ) -> Result<ModelPriceListResponse, DomainError> {
        if page < 1 || !(1..=100).contains(&page_size) {
            return Err(DomainError::InvalidRequest);
        }
        let offset = (page - 1)
            .checked_mul(page_size)
            .ok_or(DomainError::InvalidRequest)?;
        let keyword = query
            .keyword
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_model_prices(&mut transaction, keyword.as_deref())
            .await
            .map_err(DomainError::internal)?;
        let items =
            repository::list_model_prices(&mut transaction, keyword.as_deref(), page_size, offset)
                .await
                .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(ModelPriceListResponse {
            items,
            total,
            page,
            page_size,
        })
    }

    pub async fn find(&self, id: Uuid) -> Result<ModelPriceSummary, DomainError> {
        let mut connection = self.pool.acquire().await.map_err(DomainError::internal)?;
        repository::find_model_price(&mut connection, id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateModelPriceRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelPriceSummary, DomainError> {
        let currency = validation::currency_or_default(request.currency.as_deref()).to_owned();
        if !validation::currency_is_valid(&currency) {
            return Err(DomainError::InvalidRequest);
        }
        let sale_input_per_million = validation::price_or_default(request.sale_input_per_million);
        let sale_output_per_million = validation::price_or_default(request.sale_output_per_million);
        let sale_cached_input_per_million =
            validation::price_or_default(request.sale_cached_input_per_million);
        let sale_cache_write_per_million =
            validation::price_or_default(request.sale_cache_write_per_million);
        let sale_reasoning_per_million =
            validation::price_or_default(request.sale_reasoning_per_million);
        let cost_input_per_million = validation::price_or_default(request.cost_input_per_million);
        let cost_output_per_million = validation::price_or_default(request.cost_output_per_million);
        let cost_cached_input_per_million =
            validation::price_or_default(request.cost_cached_input_per_million);
        let cost_cache_write_per_million =
            validation::price_or_default(request.cost_cache_write_per_million);
        let cost_reasoning_per_million =
            validation::price_or_default(request.cost_reasoning_per_million);
        let per_request = validation::price_or_default(request.per_request);
        let prices = [
            sale_input_per_million,
            sale_output_per_million,
            sale_cached_input_per_million,
            sale_cache_write_per_million,
            sale_reasoning_per_million,
            cost_input_per_million,
            cost_output_per_million,
            cost_cached_input_per_million,
            cost_cache_write_per_million,
            cost_reasoning_per_million,
            per_request,
        ];
        if !prices
            .iter()
            .all(|value| validation::price_is_valid(*value))
        {
            return Err(DomainError::InvalidRequest);
        }
        let tiers = request.tiers.unwrap_or_else(|| json!([]));
        if !validation::tiers_is_valid(&tiers) {
            return Err(DomainError::InvalidRequest);
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut transaction, request.alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        if repository::price_exists_for_alias(&mut transaction, request.alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        let price_id = match repository::insert_model_price(
            &mut transaction,
            &NewModelPrice {
                alias_id: request.alias_id,
                currency: &currency,
                sale_input_per_million,
                sale_output_per_million,
                sale_cached_input_per_million,
                sale_cache_write_per_million,
                sale_reasoning_per_million,
                cost_input_per_million,
                cost_output_per_million,
                cost_cached_input_per_million,
                cost_cache_write_per_million,
                cost_reasoning_per_million,
                per_request,
                tiers: &tiers,
            },
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::internal(error)),
        };
        let created = repository::find_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_price_created",
            target_type: "model_price",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "alias_id": created.alias_id,
                "alias_name": &created.alias_name,
                "currency": &created.currency,
                "sale_input_per_million": created.sale_input_per_million,
                "sale_output_per_million": created.sale_output_per_million,
                "per_request": created.per_request,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(created)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        price_id: Uuid,
        request: UpdateModelPriceRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<ModelPriceSummary, DomainError> {
        if !request.has_fields() {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(currency) = &request.currency {
            if !validation::currency_is_valid(currency) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let requested_prices = [
            request.sale_input_per_million,
            request.sale_output_per_million,
            request.sale_cached_input_per_million,
            request.sale_cache_write_per_million,
            request.sale_reasoning_per_million,
            request.cost_input_per_million,
            request.cost_output_per_million,
            request.cost_cached_input_per_million,
            request.cost_cache_write_per_million,
            request.cost_reasoning_per_million,
            request.per_request,
        ];
        if requested_prices
            .iter()
            .flatten()
            .any(|value| !validation::price_is_valid(*value))
        {
            return Err(DomainError::InvalidRequest);
        }
        if let Some(tiers) = &request.tiers {
            if !validation::tiers_is_valid(tiers) {
                return Err(DomainError::InvalidRequest);
            }
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        repository::update_model_price(
            &mut transaction,
            price_id,
            &ModelPriceUpdate {
                currency: request.currency.as_deref(),
                sale_input_per_million: request.sale_input_per_million,
                sale_output_per_million: request.sale_output_per_million,
                sale_cached_input_per_million: request.sale_cached_input_per_million,
                sale_cache_write_per_million: request.sale_cache_write_per_million,
                sale_reasoning_per_million: request.sale_reasoning_per_million,
                cost_input_per_million: request.cost_input_per_million,
                cost_output_per_million: request.cost_output_per_million,
                cost_cached_input_per_million: request.cost_cached_input_per_million,
                cost_cache_write_per_million: request.cost_cache_write_per_million,
                cost_reasoning_per_million: request.cost_reasoning_per_million,
                per_request: request.per_request,
                tiers: request.tiers.as_ref(),
            },
        )
        .await
        .map_err(DomainError::internal)?;
        let updated = repository::find_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        let mut changed_fields = Vec::new();
        if request.currency.is_some() {
            changed_fields.push("currency");
        }
        if request.sale_input_per_million.is_some() {
            changed_fields.push("sale_input_per_million");
        }
        if request.sale_output_per_million.is_some() {
            changed_fields.push("sale_output_per_million");
        }
        if request.sale_cached_input_per_million.is_some() {
            changed_fields.push("sale_cached_input_per_million");
        }
        if request.sale_cache_write_per_million.is_some() {
            changed_fields.push("sale_cache_write_per_million");
        }
        if request.sale_reasoning_per_million.is_some() {
            changed_fields.push("sale_reasoning_per_million");
        }
        if request.cost_input_per_million.is_some() {
            changed_fields.push("cost_input_per_million");
        }
        if request.cost_output_per_million.is_some() {
            changed_fields.push("cost_output_per_million");
        }
        if request.cost_cached_input_per_million.is_some() {
            changed_fields.push("cost_cached_input_per_million");
        }
        if request.cost_cache_write_per_million.is_some() {
            changed_fields.push("cost_cache_write_per_million");
        }
        if request.cost_reasoning_per_million.is_some() {
            changed_fields.push("cost_reasoning_per_million");
        }
        if request.per_request.is_some() {
            changed_fields.push("per_request");
        }
        if request.tiers.is_some() {
            changed_fields.push("tiers");
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_price_updated",
            target_type: "model_price",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "alias_id": updated.alias_id,
                "alias_name": &updated.alias_name,
                "currency": &updated.currency,
                "changed_fields": changed_fields,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(updated)
    }

    pub async fn delete(
        &self,
        actor_id: Uuid,
        price_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), DomainError> {
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        repository::delete_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_price_deleted",
            target_type: "model_price",
            target_id: Some(current.id.to_string()),
            detail: json!({
                "alias_id": current.alias_id,
                "alias_name": &current.alias_name,
                "currency": &current.currency,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(DomainError::internal)?;
        transaction.commit().await.map_err(DomainError::internal)?;
        Ok(())
    }
}
