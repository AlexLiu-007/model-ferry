use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::common::{is_foreign_key_violation, is_unique_violation, DomainError};
use crate::modules::model_versions::repository as version_repository;
use crate::modules::prices::dto::{
    CreateModelPriceRequest, ListModelPricesQuery, ModelPriceItemInput, ModelPriceListResponse,
    UpdateModelPriceRequest,
};
use crate::modules::prices::repository::{
    self, ModelPriceItemSummary, ModelPriceRow, ModelPriceSummary,
};
use crate::modules::prices::validation::{self, ValidatedPriceItem};
use crate::state::AppState;
use serde_json::{json, Value};
use sqlx::{PgConnection, PgPool};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use uuid::Uuid;

pub struct PricesService {
    pool: PgPool,
}

fn validate_items_shape(
    items: &[ModelPriceItemInput],
    levels: &[String],
) -> Result<Vec<ValidatedPriceItem>, DomainError> {
    let validated = validation::validate_items(items, levels).ok_or(DomainError::InvalidRequest)?;
    validate_price_margin(&validated)?;
    Ok(validated)
}

/// 定价护栏：computed 成本模式下，同一档位的成本价不得高于售价（避免误配负毛利）。
fn validate_price_margin(items: &[ValidatedPriceItem]) -> Result<(), DomainError> {
    for item in items {
        if item.cost_mode != "computed" {
            continue;
        }
        let Some(prices) = item.prices.as_object() else {
            continue;
        };
        let Some(costs) = item.cost_prices.as_object() else {
            continue;
        };
        for (level, price) in prices {
            let Some(price) = price.as_i64() else {
                continue;
            };
            let Some(cost) = costs.get(level).and_then(Value::as_i64) else {
                continue;
            };
            if cost > price {
                return Err(DomainError::InvalidRequestMessage(
                    "成本价不能高于售价：请检查 cost_prices 与 prices",
                ));
            }
        }
    }
    Ok(())
}

async fn ensure_items_exist(
    connection: &mut PgConnection,
    items: &[ValidatedPriceItem],
) -> Result<(), DomainError> {
    let codes: Vec<String> = items.iter().map(|item| item.item_code.clone()).collect();
    let existing: HashSet<String> = repository::existing_item_codes(connection, &codes)
        .await
        .map_err(DomainError::internal)?
        .into_iter()
        .collect();
    if codes.iter().all(|code| existing.contains(code)) {
        Ok(())
    } else {
        Err(DomainError::InvalidRequest)
    }
}

async fn load_summary(
    connection: &mut PgConnection,
    price_id: Uuid,
) -> Result<ModelPriceSummary, DomainError> {
    let row = repository::find_model_price_row(connection, price_id)
        .await
        .map_err(DomainError::internal)?
        .ok_or(DomainError::NotFound)?;
    let items = repository::list_items_for_prices(connection, &[row.id])
        .await
        .map_err(DomainError::internal)?;
    let items = items.into_iter().map(|(_, item)| item).collect();
    Ok(row.into_summary(items))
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
        let alias_id = match query.alias_id.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(raw) => Some(Uuid::parse_str(raw).map_err(|_| DomainError::InvalidRequest)?),
        };
        let version_id = match query.version_id.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(raw) => Some(Uuid::parse_str(raw).map_err(|_| DomainError::InvalidRequest)?),
        };
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        let total = repository::count_model_prices(
            &mut transaction,
            keyword.as_deref(),
            alias_id,
            version_id,
        )
        .await
        .map_err(DomainError::internal)?;
        let rows = repository::list_model_price_rows(
            &mut transaction,
            keyword.as_deref(),
            alias_id,
            version_id,
            page_size,
            offset,
        )
        .await
        .map_err(DomainError::internal)?;
        let price_ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut items_by_price: HashMap<Uuid, Vec<ModelPriceItemSummary>> = HashMap::new();
        for (price_id, item) in repository::list_items_for_prices(&mut transaction, &price_ids)
            .await
            .map_err(DomainError::internal)?
        {
            items_by_price.entry(price_id).or_default().push(item);
        }
        let items = rows
            .into_iter()
            .map(|row| {
                let items = items_by_price.remove(&row.id).unwrap_or_default();
                row.into_summary(items)
            })
            .collect();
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
        load_summary(&mut connection, id).await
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
            return Err(DomainError::InvalidCurrency);
        }
        let tier_scheme = request
            .tier_scheme
            .unwrap_or_else(validation::default_tier_scheme);
        if !validation::tier_scheme_is_valid(&tier_scheme) {
            return Err(DomainError::InvalidRequest);
        }
        if request.schedule.is_some() {
            return Err(DomainError::InvalidRequestMessage(
                "schedule 已迁移为 schedule_id，请在系统设置中维护时段规则",
            ));
        }
        let levels = validation::level_keys(&tier_scheme);
        let items = validate_items_shape(&request.items, &levels)?;
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::alias_exists(&mut transaction, request.alias_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::InvalidRequest);
        }
        let version_id = match version_repository::resolve_version_id(
            &mut transaction,
            request.alias_id,
            request.version_id,
        )
        .await
        .map_err(DomainError::internal)?
        {
            Some(version_id) => version_id,
            None if request.version_id.is_some() => return Err(DomainError::NotFound),
            None => return Err(DomainError::ModelVersionRequired),
        };
        ensure_items_exist(&mut transaction, &items).await?;
        if repository::price_exists_for_version(&mut transaction, version_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::Conflict);
        }
        if let Some(schedule_id) = request.schedule_id {
            if !repository::schedule_exists(&mut transaction, schedule_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::ScheduleNotFound);
            }
        }
        let price_id = match repository::insert_model_price(
            &mut transaction,
            request.alias_id,
            version_id,
            &currency,
            &tier_scheme,
            request.schedule_id,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => return Err(DomainError::Conflict),
            Err(error) if is_foreign_key_violation(&error) => {
                return Err(DomainError::ScheduleNotFound)
            }
            Err(error) => return Err(DomainError::internal(error)),
        };
        for item in &items {
            repository::insert_item(&mut transaction, price_id, item)
                .await
                .map_err(DomainError::internal)?;
        }
        let created = load_summary(&mut transaction, price_id).await?;
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "model_price_created",
            target_type: "model_price",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "alias_id": created.alias_id,
                "alias_name": &created.alias_name,
                "version_id": created.version_id,
                "version": &created.version,
                "is_active_version": created.is_active_version,
                "currency": &created.currency,
                "item_count": created.items.len(),
                "levels": levels,
                "schedule_id": created.schedule_id,
                "schedule_name": &created.schedule_name,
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
                return Err(DomainError::InvalidCurrency);
            }
        }
        if let Some(tier_scheme) = &request.tier_scheme {
            if !validation::tier_scheme_is_valid(tier_scheme) {
                return Err(DomainError::InvalidRequest);
            }
        }
        if request.schedule.is_some() {
            return Err(DomainError::InvalidRequestMessage(
                "schedule 已迁移为 schedule_id，请在系统设置中维护时段规则",
            ));
        }
        let mut transaction = self.pool.begin().await.map_err(DomainError::internal)?;
        if !repository::lock_model_price(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
        {
            return Err(DomainError::NotFound);
        }
        let current = repository::find_model_price_row(&mut transaction, price_id)
            .await
            .map_err(DomainError::internal)?
            .ok_or(DomainError::NotFound)?;
        if let Some(version_id) = request.version_id {
            if version_id != current.version_id {
                return Err(DomainError::InvalidRequest);
            }
        }
        if let Some(Some(schedule_id)) = request.schedule_id {
            if !repository::schedule_exists(&mut transaction, schedule_id)
                .await
                .map_err(DomainError::internal)?
            {
                return Err(DomainError::ScheduleNotFound);
            }
        }
        let effective_tier_scheme: &Value =
            request.tier_scheme.as_ref().unwrap_or(&current.tier_scheme);
        let levels = validation::level_keys(effective_tier_scheme);
        let items = match request.items.as_ref() {
            Some(items) => {
                let validated = validate_items_shape(items, &levels)?;
                ensure_items_exist(&mut transaction, &validated).await?;
                Some(validated)
            }
            None => {
                if request.tier_scheme.is_some() {
                    let existing_items =
                        repository::list_items_for_prices(&mut transaction, &[price_id])
                            .await
                            .map_err(DomainError::internal)?;
                    if !existing_items.iter().all(|(_, item)| {
                        validation::existing_item_maps_valid(
                            &item.prices,
                            &item.cost_prices,
                            &levels,
                        )
                    }) {
                        return Err(DomainError::InvalidRequest);
                    }
                }
                None
            }
        };
        repository::update_model_price(
            &mut transaction,
            price_id,
            request.currency.as_deref(),
            request.tier_scheme.as_ref(),
            request.schedule_id,
        )
        .await
        .map_err(|error| {
            if is_foreign_key_violation(&error) {
                DomainError::ScheduleNotFound
            } else {
                DomainError::internal(error)
            }
        })?;
        if let Some(items) = &items {
            repository::delete_items_for_price(&mut transaction, price_id)
                .await
                .map_err(DomainError::internal)?;
            for item in items {
                repository::insert_item(&mut transaction, price_id, item)
                    .await
                    .map_err(DomainError::internal)?;
            }
        }
        let updated = load_summary(&mut transaction, price_id).await?;
        let mut changed_fields = Vec::new();
        if request.currency.is_some() {
            changed_fields.push("currency");
        }
        if request.tier_scheme.is_some() {
            changed_fields.push("tier_scheme");
        }
        if request.schedule_id.is_some() {
            changed_fields.push("schedule_id");
        }
        if request.items.is_some() {
            changed_fields.push("items");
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
                "version_id": updated.version_id,
                "version": &updated.version,
                "is_active_version": updated.is_active_version,
                "currency": &updated.currency,
                "item_count": updated.items.len(),
                "changed_fields": changed_fields,
                "schedule_id": updated.schedule_id,
                "schedule_name": &updated.schedule_name,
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
        let current: ModelPriceRow = repository::find_model_price_row(&mut transaction, price_id)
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
                "version_id": current.version_id,
                "version": &current.version,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn item(price: i64, cost: i64) -> ValidatedPriceItem {
        ValidatedPriceItem {
            item_code: "text_input".to_owned(),
            per_units: 1_000_000,
            prices: json!({"default": price}),
            cost_prices: json!({"default": cost}),
            cost_mode: "computed".to_owned(),
            cost_mapping: json!({}),
            status: "active".to_owned(),
        }
    }

    #[test]
    fn guardrail_rejects_cost_above_price() {
        assert!(validate_price_margin(&[item(500_000, 500_000)]).is_ok());
        let error = validate_price_margin(&[item(500_000, 3_000_000)]).expect_err("must reject");
        assert!(
            matches!(error, DomainError::InvalidRequestMessage(message) if message.contains("成本价"))
        );
    }
}
