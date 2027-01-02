use super::*;
use cylenclar_application::ApplicationError as App;
use serde::Deserialize;

pub(super) const SELECT:&str="SELECT c.id,c.owner_id,c.title,c.notes,c.state,c.pricing_schedule,c.created_at,c.updated_at,c.recurring_notice_enabled,
t.id terms_id,t.write_id,t.contract_id,t.owner_id terms_owner,t.version,t.timezone_id,t.schedule_config,
t.service_start_at,t.service_end_at,t.free_trial_end_at,t.cancellation_scheduled_at,t.paused_since,t.cancellation_json
FROM contracts c LEFT JOIN contract_terms t ON t.contract_id=c.id AND t.owner_id=c.owner_id";

#[derive(Deserialize)]
pub(super) struct StoredContractRow {
    id: String,
    owner_id: String,
    title: String,
    notes: Option<String>,
    state: String,
    pricing_schedule: Option<String>,
    created_at: String,
    updated_at: String,
    recurring_notice_enabled: i64,
    terms_id: Option<String>,
    write_id: Option<String>,
    contract_id: Option<String>,
    terms_owner: Option<String>,
    version: Option<i64>,
    timezone_id: Option<String>,
    schedule_config: Option<String>,
    service_start_at: Option<String>,
    service_end_at: Option<String>,
    free_trial_end_at: Option<String>,
    cancellation_scheduled_at: Option<String>,
    paused_since: Option<String>,
    cancellation_json: Option<String>,
}
impl StoredContractRow {
    pub(super) fn decode(self) -> ContractRow {
        let id = self.id.parse().ok();
        self.restore().ok_or(id)
    }
    fn restore(self) -> Option<ContractRecord> {
        if self.contract_id.as_ref() != Some(&self.id)
            || self.terms_owner.as_ref() != Some(&self.owner_id)
        {
            return None;
        }
        let mut rules: Value = serde_json::from_str(&self.schedule_config?).ok()?;
        let obj = rules.as_object_mut()?;
        if obj.keys().any(|k| {
            !matches!(
                k.as_str(),
                "billing" | "renewal" | "deadline" | "trial_deadline"
            )
        }) {
            return None;
        }
        let trial_deadline = obj.remove("trial_deadline").unwrap_or(Value::Null);
        if self.free_trial_end_at.is_none() && !trial_deadline.is_null() {
            return None;
        }
        obj.insert(
            "trial".into(),
            json!(self
                .free_trial_end_at
                .map(|last| json!({"last_day":last,"deadline":trial_deadline}))),
        );
        obj.insert("zone".into(), json!(self.timezone_id?));
        obj.insert("start".into(), json!(self.service_start_at));
        obj.insert("service_end".into(), json!(self.service_end_at));
        obj.insert(
            "pricing".into(),
            match self.pricing_schedule {
                None => Value::Null,
                Some(s) => serde_json::from_str::<Value>(&s)
                    .ok()
                    .filter(Value::is_object)?,
            },
        );
        let terms = wire::terms(&rules, wire::Purpose::Stored, "terms").ok()?;
        let mode = match self.paused_since {
            Some(s) => Mode::Paused {
                since: LocalDate::parse(&s).ok()?,
            },
            None => Mode::Active,
        };
        let cancel_on = self
            .cancellation_scheduled_at
            .map(|s| LocalDate::parse(&s))
            .transpose()
            .ok()?;
        let state = match (self.state.as_str(), mode, self.cancellation_json) {
            ("active", Mode::Active, None) | ("paused", Mode::Paused { .. }, None) => {
                State::Open { mode, cancel_on }
            }
            ("cancelled", _, Some(json)) if cancel_on.is_none() => State::Cancelled {
                previous: mode,
                record: wire::restore_cancellation(&serde_json::from_str(&json).ok()?).ok()?,
            },
            _ => return None,
        };
        ContractRecord::restore(Stored {
            id: self.id.parse().ok()?,
            owner: self.owner_id.parse().ok()?,
            terms_id: self.terms_id?.parse().ok()?,
            version: self.version?.try_into().ok()?,
            write_id: self.write_id.map(|s| s.parse()).transpose().ok()?,
            created: UtcDateTime::parse(&self.created_at).ok()?,
            updated: UtcDateTime::parse(&self.updated_at).ok()?,
            title: Title::parse(Trimmed(self.title), EntityKind::Contract).ok()?,
            notes: self.notes.and_then(|s| SanitizedText::parse(Trimmed(s))),
            terms,
            state,
            recurring_notice_enabled: decode_sqlite_bool(
                "recurring_notice_enabled",
                self.recurring_notice_enabled,
            )
            .ok()?,
        })
        .ok()
    }
}

#[async_trait(?Send)]
impl ContractRecordReader for D1Repository {
    async fn get_contract_record(
        &self,
        owner: UserId,
        id: ContractId,
    ) -> Result<Option<ContractRecord>, App> {
        self.query_first::<StoredContractRow>(
            &format!("{SELECT} WHERE c.owner_id=? AND c.id=?"),
            &[to_js(&owner)?, to_js(&id)?],
        )
        .await?
        .map(|row| row.restore().ok_or(App::Corrupt))
        .transpose()
    }
    async fn list_contract_records(
        &self,
        owner: UserId,
    ) -> Result<Vec<ContractRow>, RepositoryError> {
        Ok(self
            .query_many::<StoredContractRow>(
                &format!("{SELECT} WHERE c.owner_id=? ORDER BY c.title,c.id"),
                &[to_js(&owner)?],
            )
            .await?
            .into_iter()
            .map(StoredContractRow::decode)
            .collect())
    }
}

#[derive(Deserialize)]
struct Saved {
    version: u32,
}
const CREATE:&str="INSERT INTO contracts(id,owner_id,title,notes,state,pricing_schedule,updated_at,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?7)";
const UPDATE:&str="UPDATE contracts SET title=?3,notes=?4,state=?5,pricing_schedule=?6,updated_at=?7
 WHERE id=?1 AND owner_id=?2 AND EXISTS (SELECT 1 FROM contract_terms WHERE contract_id=?1 AND owner_id=?2 AND version=?8)";
const CREATE_TERMS:&str="INSERT INTO contract_terms(contract_id,owner_id,timezone_id,schedule_config,service_start_at,free_trial_end_at,service_end_at,cancellation_scheduled_at,paused_since,cancellation_json,updated_at,refresh_at,id,version,write_id)
 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,1,?14) RETURNING version";
const UPDATE_TERMS:&str="UPDATE contract_terms SET timezone_id=?3,schedule_config=?4,service_start_at=?5,free_trial_end_at=?6,service_end_at=?7,cancellation_scheduled_at=?8,paused_since=?9,cancellation_json=?10,updated_at=?11,refresh_at=?12,write_id=?14,version=version+1
 WHERE contract_id=?1 AND owner_id=?2 AND version=?13 AND EXISTS (SELECT 1 FROM contracts WHERE id=?1 AND owner_id=?2) RETURNING version";
impl D1Repository {
    async fn miss(&self, owner: UserId, id: ContractId) -> Result<(), App> {
        if self.get_contract_record(owner, id).await?.is_some() {
            Err(App::Conflict)
        } else {
            Err(App::not_found("contract"))
        }
    }
}
#[async_trait(?Send)]
impl ContractRecordWriter for D1Repository {
    async fn save_contract_record(&self, r: &ContractRecord) -> Result<(), App> {
        let t = r.terms();
        let state = r.state();
        let paused = match state.mode() {
            Mode::Paused { since } => Some(since),
            _ => None,
        };
        let status = if state.cancellation().is_some() {
            "cancelled"
        } else if paused.is_some() {
            "paused"
        } else {
            "active"
        };
        let rules = wire::schedule_json(t);
        let pricing = t
            .plan
            .pricing()
            .map(serde_json::to_string)
            .transpose()
            .map_err(|_| App::Corrupt)?;
        let cancel = state
            .cancellation()
            .map(|c| wire::cancellation(c).to_string());
        let create = r.version() == 1;
        let mut parent = vec![
            to_js(&r.id())?,
            to_js(&r.owner())?,
            to_js(r.title())?,
            to_js(&r.notes())?,
            to_js(&status)?,
            to_js(&pricing)?,
            to_js(&r.updated())?,
        ];
        let expected = r.version() - 1;
        if !create {
            parent.push(to_js(&expected)?);
        }
        let child = [
            to_js(&r.id())?,
            to_js(&r.owner())?,
            to_js(&t.zone)?,
            to_js(&rules.to_string())?,
            to_js(&t.start)?,
            to_js(&t.trial.map(|trial| trial.last_day))?,
            to_js(&t.service_end)?,
            to_js(&state.planned())?,
            to_js(&paused)?,
            to_js(&cancel)?,
            to_js(&r.updated())?,
            to_js(&r.updated().as_utc().timestamp())?,
            if create {
                to_js(&r.terms_id())?
            } else {
                to_js(&expected)?
            },
            to_js(&r.write_id())?,
        ];
        let batch = vec![
            self.prepare_statement(if create { CREATE } else { UPDATE }, &parent)?,
            self.prepare_statement(if create { CREATE_TERMS } else { UPDATE_TERMS }, &child)?,
        ];
        let results = self.database.batch(batch).await.map_err(|e| {
            if create && e.to_string().contains("UNIQUE") {
                App::Conflict
            } else {
                App::OutcomeUnknown
            }
        })?;
        let saved = results
            .last()
            .ok_or(App::OutcomeUnknown)?
            .results::<Saved>()
            .map_err(|_| App::OutcomeUnknown)?;
        match saved.first() {
            Some(v) if v.version == r.version() => Ok(()),
            None if !create => self.miss(r.owner(), r.id()).await,
            _ => Err(App::OutcomeUnknown),
        }
    }
    async fn delete_contract(
        &self,
        owner: UserId,
        id: ContractId,
        version: u32,
    ) -> Result<(), App> {
        let args = [to_js(&id)?, to_js(&owner)?, to_js(&version)?];
        let guard="EXISTS(SELECT 1 FROM contract_terms WHERE contract_id=?1 AND owner_id=?2 AND version=?3) AND EXISTS(SELECT 1 FROM contracts WHERE id=?1 AND owner_id=?2)";
        let cancel=self.prepare_statement(&format!("UPDATE notification_targets SET status='cancelled',claim_until_utc_at=NULL WHERE contract_id=?1 AND owner_id=?2 AND status!='sent' AND {guard}"),&args)?;
        let delete=self.prepare_statement(&format!("DELETE FROM contracts WHERE id=?1 AND owner_id=?2 AND {guard} RETURNING 1 AS version"),&args)?;
        let results = self
            .database
            .batch(vec![cancel, delete])
            .await
            .map_err(|_| App::OutcomeUnknown)?;
        if results
            .last()
            .ok_or(App::OutcomeUnknown)?
            .results::<Saved>()
            .map_err(|_| App::OutcomeUnknown)?
            .is_empty()
        {
            return self.miss(owner, id).await;
        }
        Ok(())
    }
    async fn recurring_notice(
        &self,
        owner: UserId,
        id: ContractId,
        enabled: bool,
        now: UtcDateTime,
    ) -> Result<bool, App> {
        #[derive(Deserialize)]
        struct Setting {
            recurring_notice_enabled: i64,
        }
        let row=self.query_first::<Setting>("UPDATE contracts SET recurring_enabled_since=CASE WHEN recurring_notice_enabled=0 AND ?1=1 THEN ?2 ELSE recurring_enabled_since END,recurring_notice_enabled=?1 WHERE owner_id=?3 AND id=?4 RETURNING recurring_notice_enabled",&[to_js(&u8::from(enabled))?,to_js(&now.as_utc().timestamp())?,to_js(&owner)?,to_js(&id)?]).await?.ok_or_else(||App::not_found("contract"))?;
        Ok(row.recurring_notice_enabled == 1)
    }
}
