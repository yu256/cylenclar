use crate::{wire::*, ApplicationError as App, ContractRecordReader, ContractRecordWriter};

use cylenclar_domain::{billing::*, subscription::*, *};
use serde_json::{json, Value};

fn title(v: &Value, path: &str) -> Result<Title, App> {
    Title::parse(Trimmed(parse(v, path)?), EntityKind::Contract)
        .map_err(|_| field(path, "required"))
}
fn notes(v: &Value) -> Result<Option<SanitizedText>, App> {
    Ok(parse::<Option<String>>(v, "command.notes")?.and_then(|s| SanitizedText::parse(Trimmed(s))))
}
fn remaining(
    old: &ContractRecord,
    plan: &Plan,
    regular_input: &Value,
    settlement: &Value,
    today: LocalDate,
) -> Result<(RegularEnd, Option<Settlement>), App> {
    if !settlement.is_null() && settlement.get("amount").is_none() {
        return Err(field("command.settlement.amount", "missing"));
    }
    let settlement: Option<Settlement> = parse(settlement, "command.settlement")?;
    let end = if regular_input["kind"] == "replace_on_settlement" {
        let day = settlement
            .ok_or_else(|| field("command.settlement", "missing"))?
            .on;
        old.before_settlement(plan, day, today)
            .map_err(|e| invalid("command", e))?
    } else {
        regular(regular_input)?
    };
    Ok((end, settlement))
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Create {
        title: Option<String>,
        notes: Option<String>,
        terms: Value,
    },
    Edit {
        changes: serde_json::Map<String, Value>,
    },
    Plan {
        on: LocalDate,
    },
    ClearPlan,
    Pause {
        keep_today: Option<bool>,
    },
    UndoPause,
    Resume {
        billing: BillingInput,
        confirmed_pricing: Option<Value>,
        renewal: Option<RenewalInput>,
    },
    ChangeSchedule {
        replaces_on: LocalDate,
        new_on: LocalDate,
        cadence: Period,
        confirmed_pricing: Option<Value>,
    },
    Cancel {
        regular: Value,
        settlement: Value,
        last_service_day: Option<LocalDate>,
    },
    CorrectRemaining {
        regular: Value,
        settlement: Value,
        last_service_day: Option<LocalDate>,
    },
    ClearCancellation {
        remove_settlement: Option<bool>,
    },
}
pub fn candidate(
    owner: UserId,
    id: ContractId,
    existing: Option<&ContractRecord>,
    request: &Value,
    now: UtcDateTime,
    preview: bool,
) -> Result<ContractRecord, App> {
    let mut raw = request["command"].clone();
    let today = raw.as_object_mut().and_then(|c| c.remove("local_today"));
    if let Some(old) = existing {
        if old.owner() != owner || old.id() != id {
            return Err(App::not_found("contract"));
        }
        if parse::<u32>(&request["expected_version"], "expected_version")? != old.version() {
            return Err(App::Conflict);
        }
    }
    validate_cadences(&raw, "command")?;
    if let Some(changes) = raw.get("changes") {
        validate_cadences(changes, "command.changes")?;
    }
    let cmd: Command = parse(&raw, "command")?;
    let Some(old) = existing else {
        let Command::Create {
            title: name,
            notes: memo,
            terms: input,
        } = cmd
        else {
            return Err(App::Conflict);
        };
        let t = terms(&input, Purpose::New, "command.terms")?;
        let name = match name {
            Some(n) if !n.trim().is_empty() => n,
            _ if preview => "プレビュー".into(),
            _ => return Err(field("command.title", "required")),
        };
        return ContractRecord::create(
            id,
            owner,
            Title::parse(Trimmed(name), EntityKind::Contract)
                .map_err(|_| field("command.title", "required"))?,
            memo.and_then(|s| SanitizedText::parse(Trimmed(s))),
            t,
            now,
        )
        .map_err(|e| invalid("command.terms", e));
    };
    let local = old.terms().local_date(now);
    if matches!(
        cmd,
        Command::Pause { .. }
            | Command::UndoPause
            | Command::Resume { .. }
            | Command::Cancel { .. }
            | Command::ClearCancellation { .. }
            | Command::ChangeSchedule { .. }
    ) && parse::<LocalDate>(&today.unwrap_or_default(), "command.local_today")? != local
    {
        return Err(App::Conflict);
    }
    let prefix = if matches!(cmd, Command::Edit { .. }) {
        "command.changes"
    } else {
        "command"
    };
    let cancel = matches!(cmd, Command::Cancel { .. });
    let change = match cmd {
        Command::Create { .. } => return Err(App::Conflict),
        Command::Edit { changes } => {
            let terms = correct_terms(old.terms(), &changes)?;
            let name = changes
                .get("title")
                .map(|v| title(v, "command.changes.title"))
                .transpose()?
                .unwrap_or_else(|| old.title().clone());
            let memo = changes
                .get("notes")
                .map(notes)
                .transpose()?
                .unwrap_or_else(|| old.notes().cloned());
            let rest = match (changes.get("regular"), changes.get("settlement")) {
                (None, None) => None,
                (Some(r), Some(s)) => Some(remaining(old, &terms.plan, r, s, local)?),
                _ => return Err(field("command.changes.settlement", "missing")),
            };
            Change::Edit {
                title: name,
                notes: memo,
                terms,
                remaining: rest,
            }
        }
        Command::Plan { on } => Change::Plan(Some(on)),
        Command::ClearPlan => Change::Plan(None),
        Command::Pause { keep_today } => Change::Pause { keep_today },
        Command::UndoPause => Change::UndoPause,
        Command::Resume {
            billing,
            confirmed_pricing,
            renewal,
        } => Change::Resume {
            billing: billing.build(Purpose::New, "command.billing")?,
            pricing: confirmed_pricing
                .map(|v| parse(&v, "command.confirmed_pricing"))
                .transpose()?,
            renewal: renewal.map(|r| r.build("command.renewal")).transpose()?,
        },
        Command::ChangeSchedule {
            replaces_on,
            new_on,
            cadence,
            confirmed_pricing,
        } => Change::Schedule {
            replaces_on,
            new: cadence.schedule(new_on, "command.cadence")?,
            pricing: confirmed_pricing
                .map(|v| parse(&v, "command.confirmed_pricing"))
                .transpose()?,
        },
        Command::Cancel {
            last_service_day: last,
            regular,
            settlement,
        }
        | Command::CorrectRemaining {
            last_service_day: last,
            regular,
            settlement,
        } => {
            let (regular, settlement) =
                remaining(old, &old.terms().plan, &regular, &settlement, local)?;
            if cancel {
                Change::Cancel {
                    last,
                    regular,
                    settlement,
                }
            } else {
                Change::Correct {
                    last,
                    regular,
                    settlement,
                }
            }
        }
        Command::ClearCancellation { remove_settlement } => Change::Clear {
            remove_settlement: preview || remove_settlement.unwrap_or(false),
        },
    };
    old.change(change, now).map_err(|e| invalid(prefix, e))
}

pub fn related(record: &ContractRecord, charge: Charge) -> Result<Value, Invalid> {
    let t = record.terms();
    if record.state().cancellation().is_some() {
        return Ok(Value::Null);
    }
    let deadline = |basis: &str, at| {
        let start = crate::notices::deadline_start(LocalDateTime::from_utc(at, &t.zone), t.zone)?;
        Ok(json!({"basis":basis,"at":at,"show_from":start}))
    };
    if charge.source == Source::First && t.trial.is_some_and(|trial| trial.last_day < charge.on) {
        if let Some(at) = t.trial_deadline()? {
            return deadline("trial", at);
        }
    }
    if charge.source == Source::Recurring && t.plan.renewal() == Renewal::WithBilling {
        if let Some(rule) = t.renewal_deadline() {
            if let Some(d) = rule.related(charge.on, t.zone)? {
                return deadline("renewal", d.at);
            }
        }
    }
    Ok(Value::Null)
}

pub fn summary(record: &ContractRecord, now: UtcDateTime) -> Result<Value, Invalid> {
    let t = record.terms();
    let today = t.local_date(now);
    let f = record.forecast()?;
    let state = record.state();
    let next = match f.next_charge(today)? {
        NextCharge::Scheduled(c) => {
            json!({"kind":"scheduled","on":c.on,"price":c.price,"source":c.source,"related_deadline":related(record,c)?})
        }
        NextCharge::Unconfirmed => {
            json!({"kind":"unconfirmed","settlement":f.settlement().filter(|s|s.on>=today)})
        }
        NextCharge::Unspecified => json!({"kind":"unspecified"}),
        NextCharge::Paused => json!({"kind":"paused"}),
        NextCharge::Finished => json!({"kind":"none"}),
    };
    let price_change = match (f.next_price_change(today)?, t.plan.billing()) {
        (Some(c), Billing::Recurring { following, .. }) => Some(json!({
            "on": c.on, "source": c.source, "price": c.price,
            "cadence": Period::from(following.cadence())
        })),
        _ => None,
    };
    let renewal = f.next_renewal(today)?;
    let mut deadlines = Vec::new();
    let mut day_ends = Vec::new();
    let mut renewal_limit = None;
    if state.cancellation().is_none() {
        deadlines.extend(t.absolute()?);
        if let Some(at) = t.trial_deadline()? {
            deadlines.push(at);
            if t.trial_deadline_is_day_end() {
                day_ends.push(at);
            }
        }
        if let Some(rule) = t.renewal_deadline() {
            let upcoming = f.next_deadline(rule, t.zone, now)?.map(|d| d.at);
            deadlines.extend(upcoming);
            if let Some(day) = renewal {
                renewal_limit = rule.related(day, t.zone)?.map(|d| d.at);
            }
            if rule.boundary == Boundary::EndOfDay {
                day_ends.extend(upcoming);
                day_ends.extend(renewal_limit);
            }
        }
    }
    let mode = match state {
        State::Cancelled { .. } => "cancelled",
        State::Open {
            mode: Mode::Paused { .. },
            ..
        } => "paused",
        _ => "active",
    };
    let paused = match state.mode() {
        Mode::Active => None,
        Mode::Paused { since } => Some(since),
    };
    let (plan_notice, plan_deadline) = match state.planned() {
        Some(day) => {
            let (start, limit) = crate::notices::plan_notice(record, day)?;
            if let Some(crate::schedule::Time::EndOfDay { utc_at, .. }) = limit {
                day_ends.push(utc_at);
            }
            (Some(start), limit.and_then(crate::schedule::Time::instant))
        }
        None => (None, None),
    };
    let elapsed = deadlines
        .iter()
        .copied()
        .filter(|at| *at <= now && t.local_date(*at) == today && !day_ends.contains(at))
        .max();
    Ok(json!({
        "id": record.id(),
        "title": record.title(),
        "notes": record.notes(),
        "state": mode,
        "version": record.version(),
        "as_of": now,
        "local_today": today,
        "zone": t.zone,
        "next_charge": next,
        "next_price_change": price_change,
        "next_renewal": renewal,
        "renewal_deadline": renewal_limit,
        "next_deadline": deadlines.into_iter().filter(|at| *at > now).min(),
        "elapsed_deadline": elapsed,
        "day_ends": day_ends,
        "cancel_on": state.planned(),
        "plan_notice": plan_notice,
        "plan_deadline": plan_deadline,
        "service_end": record.service_end(),
        "paused_since": paused,
        "remaining": f.remaining(today)?,
    }))
}

pub fn detail(record: &ContractRecord, now: UtcDateTime) -> Result<Value, Invalid> {
    let t = record.terms();
    let from = t.local_date(now);
    let f = record.forecast()?;
    let charges = f.next_three(from)?;
    let mut rows = Vec::new();
    for (i, c) in charges.confirmed.into_iter().take(3).enumerate() {
        let mut row = json!(c);
        row["related_deadline"] = related(record, c)?;
        if i < 2
            && matches!(
                record.state(),
                State::Open {
                    mode: Mode::Active,
                    ..
                }
            )
            && matches!(t.plan.billing(), Billing::Recurring { .. })
            && t.plan.billing().separate_origin() != Some(c.on)
        {
            row["replaces_on"] = json!(c.on);
        }
        rows.push(row);
    }
    let removed = record.state().cancellation().map(cancellation);
    Ok(
        json!({"write_id":record.write_id(),"suggested_pricing":record.suggested_pricing(from)?,"restored_renewal":record.restored_renewal(from)?,"id":record.id(),"version":record.version(),"title":record.title(),"notes":record.notes(),"terms":TermsInput::for_editor(t),"summary":summary(record,now)?,"charges":rows,"reference_charges":charges.provisional.into_iter().take(3).collect::<Vec<_>>(),"cancellation":removed,"recurring_notice_enabled":record.recurring_notice_enabled()}),
    )
}

pub async fn load<R: ContractRecordReader>(
    repo: &R,
    owner: UserId,
    id: ContractId,
) -> Result<ContractRecord, App> {
    repo.get_contract_record(owner, id)
        .await?
        .ok_or_else(|| App::not_found("contract"))
}
pub async fn execute<
    R: ContractRecordReader + ContractRecordWriter + crate::notices::NoticeStore,
>(
    repo: &R,
    owner: UserId,
    path: Option<ContractId>,
    body: Value,
    now: UtcDateTime,
    preview: bool,
) -> Result<Value, App> {
    let create = body["command"]["kind"] == "create";
    if !preview && create == path.is_some() {
        return Err(field("command.kind", "invalid_command"));
    }
    let id = match path {
        Some(id) => id,
        None if create && preview && body.get("id").is_none() => ContractId::new(),
        None => parse(&body["id"], "id")?,
    };
    let previous = if create {
        None
    } else {
        Some(load(repo, owner, id).await?)
    };
    let next = candidate(owner, id, previous.as_ref(), &body, now, preview)?
        .with_write_id(parse(&body["write_id"], "write_id")?);
    let mut result = detail(&next, now).map_err(|e| invalid("command", e))?;
    let notices = crate::notices::candidates(&next, now).map_err(|e| invalid("command", e))?;
    for row in result["charges"].as_array_mut().ok_or(App::Corrupt)? {
        if notices
            .iter()
            .any(|n| n.start <= now && row["source"] == n.kind && row["on"] == n.on.to_string())
        {
            row["notice_due"] = json!(true);
        }
    }
    if preview {
        if let Some(c) = next.state().cancellation() {
            if let Some(end) = next.service_end() {
                result["last_charges"] = json!(next
                    .terms()
                    .plan
                    .last_charges(c.recorded_on, end)
                    .map_err(|e| invalid("command", e.into()))?);
            }
            result["check_remaining_at"] = json!(crate::notices::remaining_reminder(&next, now)
                .map_err(|e| invalid("command", e))?
                .map(|n| n.start));
        }
        if body["command"]["kind"] == "clear_cancellation" {
            result["removed_settlement"] = json!(previous
                .and_then(|p| p.state().cancellation())
                .and_then(|c| c.settlement));
        }
    } else {
        serde_json::to_vec(&result).map_err(|_| App::Corrupt)?;
        repo.save_contract_record(&next).await?;
        // The committed refresh_at remains due if this separate batch fails.
        let _ = repo.replenish(&next, &notices, now).await;
    }
    Ok(result)
}
pub async fn list<R: ContractRecordReader>(
    repo: &R,
    owner: UserId,
    now: UtcDateTime,
) -> Result<Value, App> {
    let mut items = Vec::new();
    let mut issues = Vec::new();
    for row in repo.list_contract_records(owner).await? {
        match row.and_then(|r| summary(&r, now).map_err(|_| Some(r.id()))) {
            Ok(v) => items.push(v),
            Err(id) => issues.push(json!({"id":id,"code":"invalid_contract"})),
        }
    }
    Ok(json!({"items":items,"issues":issues}))
}
