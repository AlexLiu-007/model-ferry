use crate::modules::auth::repository::{insert_audit_on, AuditEntry};
use crate::modules::billing_schedules::dto::{
    BillingScheduleListResponse, CreateBillingScheduleRequest, UpdateBillingScheduleRequest,
};
use crate::modules::billing_schedules::error::BillingScheduleError;
use crate::modules::billing_schedules::repository::{self, BillingSchedule, BillingScheduleUpdate};
use crate::modules::billing_schedules::validation;
use crate::modules::common::{is_foreign_key_violation, is_unique_violation};
use crate::state::AppState;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::net::IpAddr;
use uuid::Uuid;

pub struct BillingSchedulesService {
    pool: PgPool,
}

fn rule_summary(rules: &Value) -> Value {
    let rule_count = rules.as_array().map_or(0, Vec::len);
    let keys: Vec<&str> = rules
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|rule| rule.get("key").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    json!({ "rule_count": rule_count, "rule_keys": keys })
}

impl BillingSchedulesService {
    pub fn new(state: &AppState) -> Self {
        Self {
            pool: state.db.writer().clone(),
        }
    }

    pub async fn list(&self) -> Result<BillingScheduleListResponse, BillingScheduleError> {
        let mut connection = self
            .pool
            .acquire()
            .await
            .map_err(BillingScheduleError::internal)?;
        let items = repository::list_schedules(&mut connection)
            .await
            .map_err(BillingScheduleError::internal)?;
        Ok(BillingScheduleListResponse { items })
    }

    pub async fn create(
        &self,
        actor_id: Uuid,
        request: CreateBillingScheduleRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<BillingSchedule, BillingScheduleError> {
        let name = request.name.trim().to_owned();
        let timezone = request
            .timezone
            .map(|value| value.trim().to_owned())
            .unwrap_or_else(|| validation::DEFAULT_TIMEZONE.to_owned());
        let holiday_calendar = request
            .holiday_calendar
            .unwrap_or_default()
            .trim()
            .to_owned();
        let description = request.description.unwrap_or_default();
        if !validation::name_is_valid(&name)
            || !validation::timezone_is_valid(&timezone)
            || !validation::holiday_calendar_is_valid(&holiday_calendar)
            || !validation::description_is_valid(&description)
        {
            return Err(BillingScheduleError::InvalidRequest);
        }
        if !validation::rules_are_valid(&request.rules) {
            return Err(BillingScheduleError::InvalidSchedule);
        }
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(BillingScheduleError::internal)?;
        if repository::name_exists(&mut transaction, &name, None)
            .await
            .map_err(BillingScheduleError::internal)?
        {
            return Err(BillingScheduleError::NameExists);
        }
        let schedule_id = match repository::insert_schedule(
            &mut transaction,
            &name,
            &description,
            &timezone,
            &holiday_calendar,
            &request.rules,
            actor_id,
        )
        .await
        {
            Ok(id) => id,
            Err(error) if is_unique_violation(&error) => {
                return Err(BillingScheduleError::NameExists)
            }
            Err(error) => return Err(BillingScheduleError::internal(error)),
        };
        let created = repository::find_schedule(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?
            .ok_or(BillingScheduleError::NotFound)?;
        let summary = rule_summary(&created.rules);
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "billing_schedule.create",
            target_type: "billing_schedule",
            target_id: Some(created.id.to_string()),
            detail: json!({
                "name": &created.name,
                "description": &created.description,
                "timezone": &created.timezone,
                "holiday_calendar": &created.holiday_calendar,
                "rule_count": summary["rule_count"],
                "rule_keys": summary["rule_keys"],
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(BillingScheduleError::internal)?;
        transaction
            .commit()
            .await
            .map_err(BillingScheduleError::internal)?;
        Ok(created)
    }

    pub async fn update(
        &self,
        actor_id: Uuid,
        schedule_id: Uuid,
        request: UpdateBillingScheduleRequest,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<BillingSchedule, BillingScheduleError> {
        if !request.has_fields() {
            return Err(BillingScheduleError::InvalidRequest);
        }
        let name = match request.name.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::name_is_valid(trimmed) {
                    return Err(BillingScheduleError::InvalidRequest);
                }
                Some(trimmed.to_owned())
            }
            None => None,
        };
        let description = match request.description.as_deref() {
            Some(value) => {
                if !validation::description_is_valid(value) {
                    return Err(BillingScheduleError::InvalidRequest);
                }
                Some(value.to_owned())
            }
            None => None,
        };
        let timezone = match request.timezone.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::timezone_is_valid(trimmed) {
                    return Err(BillingScheduleError::InvalidRequest);
                }
                Some(trimmed.to_owned())
            }
            None => None,
        };
        let holiday_calendar = match request.holiday_calendar.as_deref() {
            Some(value) => {
                let trimmed = value.trim();
                if !validation::holiday_calendar_is_valid(trimmed) {
                    return Err(BillingScheduleError::InvalidRequest);
                }
                Some(trimmed.to_owned())
            }
            None => None,
        };
        if let Some(rules) = request.rules.as_ref() {
            if !validation::rules_are_valid(rules) {
                return Err(BillingScheduleError::InvalidSchedule);
            }
        }
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(BillingScheduleError::internal)?;
        if !repository::lock_schedule(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?
        {
            return Err(BillingScheduleError::NotFound);
        }
        if let Some(name) = name.as_deref() {
            if repository::name_exists(&mut transaction, name, Some(schedule_id))
                .await
                .map_err(BillingScheduleError::internal)?
            {
                return Err(BillingScheduleError::NameExists);
            }
        }
        let update = BillingScheduleUpdate {
            name: name.as_deref(),
            description: description.as_deref(),
            timezone: timezone.as_deref(),
            holiday_calendar: holiday_calendar.as_deref(),
            rules: request.rules.as_ref(),
        };
        match repository::update_schedule(&mut transaction, schedule_id, &update, actor_id).await {
            Ok(()) => {}
            Err(error) if is_unique_violation(&error) => {
                return Err(BillingScheduleError::NameExists)
            }
            Err(error) => return Err(BillingScheduleError::internal(error)),
        }
        let updated = repository::find_schedule(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?
            .ok_or(BillingScheduleError::NotFound)?;
        let mut changed_fields = Vec::new();
        if name.is_some() {
            changed_fields.push("name");
        }
        if description.is_some() {
            changed_fields.push("description");
        }
        if timezone.is_some() {
            changed_fields.push("timezone");
        }
        if holiday_calendar.is_some() {
            changed_fields.push("holiday_calendar");
        }
        if request.rules.is_some() {
            changed_fields.push("rules");
        }
        let summary = rule_summary(&updated.rules);
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "billing_schedule.update",
            target_type: "billing_schedule",
            target_id: Some(updated.id.to_string()),
            detail: json!({
                "name": &updated.name,
                "timezone": &updated.timezone,
                "holiday_calendar": &updated.holiday_calendar,
                "changed_fields": changed_fields,
                "rule_count": summary["rule_count"],
                "rule_keys": summary["rule_keys"],
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(BillingScheduleError::internal)?;
        transaction
            .commit()
            .await
            .map_err(BillingScheduleError::internal)?;
        Ok(updated)
    }

    pub async fn delete(
        &self,
        actor_id: Uuid,
        schedule_id: Uuid,
        request_id: &str,
        client_ip: Option<IpAddr>,
    ) -> Result<(), BillingScheduleError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(BillingScheduleError::internal)?;
        if !repository::lock_schedule(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?
        {
            return Err(BillingScheduleError::NotFound);
        }
        let existing = repository::find_schedule(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?
            .ok_or(BillingScheduleError::NotFound)?;
        let references = repository::count_references(&mut transaction, schedule_id)
            .await
            .map_err(BillingScheduleError::internal)?;
        if references > 0 {
            return Err(BillingScheduleError::InUse(references));
        }
        match repository::delete_schedule(&mut transaction, schedule_id).await {
            Ok(_) => {}
            Err(error) if is_foreign_key_violation(&error) => {
                return Err(BillingScheduleError::InUse(1))
            }
            Err(error) => return Err(BillingScheduleError::internal(error)),
        }
        let audit = AuditEntry {
            actor_type: "admin",
            actor_id: Some(actor_id),
            action: "billing_schedule.delete",
            target_type: "billing_schedule",
            target_id: Some(existing.id.to_string()),
            detail: json!({
                "name": &existing.name,
                "timezone": &existing.timezone,
            }),
            request_id: Some(request_id),
            ip_address: client_ip,
        };
        insert_audit_on(&mut transaction, &audit)
            .await
            .map_err(BillingScheduleError::internal)?;
        transaction
            .commit()
            .await
            .map_err(BillingScheduleError::internal)?;
        Ok(())
    }
}
