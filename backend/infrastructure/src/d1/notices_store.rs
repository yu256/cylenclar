use super::{
    contracts::{StoredContractRow, SELECT},
    *,
};
use serde::Deserialize;

const ELIGIBLE:&str=" FROM notification_targets n
 JOIN contracts c ON c.id=n.contract_id AND c.owner_id=n.owner_id
 JOIN contract_terms t ON t.contract_id=c.id AND t.owner_id=c.owner_id
 LEFT JOIN notification_preferences p ON p.owner_id=n.owner_id
 WHERE COALESCE(p.contract_enabled,1)=1 AND CASE WHEN json_valid(n.subject_json) THEN
 CASE json_extract(n.subject_json,'$.kind') WHEN 'recurring' THEN c.recurring_notice_enabled=1
 AND (p.contract_enabled_since IS NULL OR unixepoch(n.scheduled_utc_at)>=p.contract_enabled_since)
 AND (c.recurring_enabled_since IS NULL OR unixepoch(n.scheduled_utc_at)>=c.recurring_enabled_since)
 ELSE json_extract(n.subject_json,'$.kind') IN ('first','once','settlement','deadline','plan','renewal','service_end','trial_end','check_remaining') END
 ELSE 0 END";

#[derive(Deserialize)]
struct Claimed {
    owner_id: UserId,
    contract_id: ContractId,
    dedupe_key: String,
    attempt_count: u32,
}
#[derive(Deserialize)]
struct Available {
    available_at: i64,
}

#[async_trait(?Send)]
impl NoticeStore for D1Repository {
    async fn refresh_due(&self, now: i64) -> Result<Vec<ContractRow>, RepositoryError> {
        let rows = self
            .query_many::<StoredContractRow>(
                &format!("{SELECT} WHERE t.refresh_at<=? ORDER BY t.refresh_at,c.id"),
                &[to_js(&now)?],
            )
            .await?;
        Ok(rows.into_iter().map(StoredContractRow::decode).collect())
    }
    async fn replenish(
        &self,
        r: &ContractRecord,
        notices: &[Notice],
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        let epoch = now.as_utc().timestamp();
        let keys = notices.iter().map(|n| &n.key).collect::<Vec<_>>();
        let version="EXISTS(SELECT 1 FROM contract_terms WHERE contract_id=?1 AND owner_id=?2 AND version=?3)";
        let mut batch=vec![self.prepare_statement(&format!("UPDATE notification_targets SET status='cancelled',claim_until_utc_at=NULL WHERE contract_id=?1 AND owner_id=?2 AND {version} AND expires_at>?4 AND status IN ('pending','claimed','retry_waiting') AND dedupe_key NOT IN (SELECT value FROM json_each(?5))"),
 &[to_js(&r.id())?,to_js(&r.owner())?,to_js(&r.version())?,to_js(&epoch)?,to_js(&json!(keys).to_string())?])?];
        for n in notices {
            let id = NotificationTargetId::new();
            let zone = r.terms().zone;
            let subject = json!({"kind":n.kind,"on":n.on}).to_string();
            batch.push(self.prepare_statement(&format!("INSERT INTO notification_targets
 (contract_id,owner_id,id,source_id,source_type,notification_kind,scheduled_local_at,timezone_id,scheduled_utc_at,status,attempt_count,dedupe_key,created_at,updated_at,subject_json,expires_at,available_at)
 SELECT ?1,?2,?4,?4,'contract_occurrence','contract_reminder',?5,?6,?7,'pending',0,?8,?9,?9,?10,?11,?12 WHERE {version}
 ON CONFLICT(dedupe_key) DO UPDATE SET
 scheduled_local_at=excluded.scheduled_local_at,timezone_id=excluded.timezone_id,scheduled_utc_at=excluded.scheduled_utc_at,
 subject_json=excluded.subject_json,expires_at=excluded.expires_at,updated_at=excluded.updated_at,
 available_at=CASE WHEN status IN ('claimed','retry_waiting') THEN max(available_at,excluded.available_at) ELSE excluded.available_at END,
 status=CASE WHEN status='cancelled' THEN 'pending' ELSE status END WHERE status!='sent'"),
 &[to_js(&r.id())?,to_js(&r.owner())?,to_js(&r.version())?,to_js(&id)?,to_js(&LocalDateTime::from_utc(n.start,&zone))?,to_js(&zone)?,to_js(&n.start)?,to_js(&n.key)?,to_js(&now)?,to_js(&subject)?,to_js(&n.expires.as_utc().timestamp())?,to_js(&n.start.as_utc().timestamp())?])?);
        }
        batch.push(self.prepare_statement("UPDATE contract_terms SET refresh_at=? WHERE contract_id=? AND owner_id=? AND version=? AND refresh_at<=?",&[to_js(&(epoch+86400))?,to_js(&r.id())?,to_js(&r.owner())?,to_js(&r.version())?,to_js(&epoch)?])?);
        self.database.batch(batch).await.map_err(|error| {
            worker::console_error!("notice refresh failed for {}", r.id());
            repository_error(error)
        })?;
        Ok(())
    }
    async fn ready(&self, now: i64) -> Result<Vec<NotificationJob>, RepositoryError> {
        self.query_many(&format!("SELECT n.id target_id {ELIGIBLE} AND n.status IN ('pending','retry_waiting','claimed') AND n.available_at<=?1 AND n.expires_at>?1 ORDER BY n.available_at,n.id LIMIT 100"),&[to_js(&now)?]).await
    }
    async fn claim(
        &self,
        id: NotificationTargetId,
        now: UtcDateTime,
    ) -> Result<Option<Lease>, RepositoryError> {
        let epoch = now.as_utc().timestamp();
        let Some(previous)=self.query_first::<Available>("SELECT available_at FROM notification_targets WHERE id=?1 AND contract_id IS NOT NULL AND available_at<=?2 AND expires_at>?2 AND status IN ('pending','retry_waiting','claimed')",&[to_js(&id)?,to_js(&epoch)?]).await? else{return Ok(None)};
        let until = UtcDateTime::new(now.as_utc() + std::time::Duration::from_secs(300));
        let row=self.query_first::<Claimed>("UPDATE notification_targets SET status='claimed',attempt_count=attempt_count+1,available_at=?1,claim_until_utc_at=?2,updated_at=?3
 WHERE id=?4 AND contract_id IS NOT NULL AND available_at=?5 AND expires_at>?6 AND status IN ('pending','retry_waiting','claimed')
 RETURNING owner_id,contract_id,dedupe_key,attempt_count",&[to_js(&(epoch+300))?,to_js(&until)?,to_js(&now)?,to_js(&id)?,to_js(&previous.available_at)?,to_js(&epoch)?]).await?;
        Ok(row.map(|r| Lease {
            id,
            owner: r.owner_id,
            contract: r.contract_id,
            key: r.dedupe_key,
            generation: r.attempt_count,
            available: previous.available_at,
        }))
    }
    async fn enabled(
        &self,
        l: &Lease,
        version: u32,
        n: &Notice,
        now: i64,
    ) -> Result<bool, RepositoryError> {
        Ok(self.query_first::<NotificationJob>(&format!("SELECT n.id target_id {ELIGIBLE} AND n.id=? AND n.status='claimed' AND n.attempt_count=? AND t.version=? AND n.expires_at>? AND n.available_at>? AND n.scheduled_utc_at=? AND json_extract(n.subject_json,'$.kind')=?"),
 &[to_js(&l.id)?,to_js(&l.generation)?,to_js(&version)?,to_js(&now)?,to_js(&now)?,to_js(&n.start)?,to_js(&n.kind)?]).await?.is_some())
    }
    async fn finish(
        &self,
        l: &Lease,
        status: NotificationStatus,
        available: i64,
        now: UtcDateTime,
    ) -> Result<(), RepositoryError> {
        self.run_statement("UPDATE notification_targets SET status=?,available_at=?,updated_at=?,claim_until_utc_at=NULL WHERE id=? AND status='claimed' AND attempt_count=?",&[to_js(&status)?,to_js(&available)?,to_js(&now)?,to_js(&l.id)?,to_js(&l.generation)?]).await
    }
}
