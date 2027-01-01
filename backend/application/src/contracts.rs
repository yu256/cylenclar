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
fn remaining(c: &Value) -> Result<(RegularEnd, Option<Settlement>), App> {
    let settlement = c
        .get("settlement")
        .ok_or_else(|| field("command.settlement", "missing"))?;
    if !settlement.is_null() && settlement.get("amount").is_none() {
        return Err(field("command.settlement.amount", "missing"));
    }
    Ok((
        regular(&c["regular"])?,
        parse(settlement, "command.settlement")?,
    ))
}

pub fn candidate(
    owner: UserId,
    id: ContractId,
    existing: Option<&ContractRecord>,
    request: &Value,
    now: UtcDateTime,
    preview: bool,
) -> Result<ContractRecord, App> {
    let c = &request["command"];
    let kind = c["kind"]
        .as_str()
        .ok_or_else(|| field("command.kind", "missing"))?;
    let Some(old) = existing else {
        if kind != "create" {
            return Err(App::Conflict);
        }
        let t = terms(&c["terms"], Purpose::New, "command.terms")?;
        let name = if preview && c["title"].as_str().is_none_or(|s| s.trim().is_empty()) {
            json!("プレビュー")
        } else {
            c["title"].clone()
        };
        return ContractRecord::create(
            id,
            owner,
            title(&name, "command.title")?,
            notes(&c["notes"])?,
            t,
            now,
        )
        .map_err(|e| invalid("command.terms", e));
    };
    if old.owner() != owner || old.id() != id {
        return Err(App::not_found("contract"));
    }
    if parse::<u32>(&request["expected_version"], "expected_version")? != old.version() {
        return Err(App::Conflict);
    }
    if matches!(
        kind,
        "pause" | "undo_pause" | "resume" | "cancel" | "clear_cancellation" | "change_schedule"
    ) && parse::<LocalDate>(&c["local_today"], "command.local_today")?
        != old.terms().local_date(now)
    {
        return Err(App::Conflict);
    }
    let change = match kind {
        "edit" => {
            let changes = c["changes"]
                .as_object()
                .ok_or_else(|| field("command.changes", "required"))?;
            let mut data = json!(TermsInput::from(old.terms()));
            let mut name = old.title().clone();
            let mut memo = old.notes().cloned();
            for (key, value) in changes {
                match key.as_str() {
                    "title" => name = title(value, "command.changes.title")?,
                    "notes" => memo = notes(value)?,
                    "regular" | "settlement" => {}
                    _ if data.get(key).is_some() => data[key] = value.clone(),
                    _ => return Err(field(format!("command.changes.{key}"), "unknown_field")),
                }
            }
            let remaining = if changes.contains_key("regular") || changes.contains_key("settlement")
            {
                Some(remaining(&c["changes"])?)
            } else {
                None
            };
            Change::Edit {
                title: name,
                notes: memo,
                terms: terms(&data, Purpose::Edit, "command.changes")?,
                remaining,
            }
        }
        "plan" => Change::Plan(Some(parse(&c["on"], "command.on")?)),
        "clear_plan" => Change::Plan(None),
        "pause" => Change::Pause {
            keep_today: parse(&c["keep_today"], "command.keep_today")?,
        },
        "undo_pause" => Change::UndoPause,
        "resume" => Change::Resume {
            billing: parse::<BillingInput>(&c["billing"], "command.billing")?
                .build(Purpose::New, "command.billing")?,
            pricing: parse(&c["confirmed_pricing"], "command.confirmed_pricing")?,
            renewal: parse::<Option<RenewalInput>>(&c["renewal"], "command.renewal")?
                .map(|v| v.build("command.renewal"))
                .transpose()?,
        },
        "change_schedule" => {
            let p: Period = parse(&c["cadence"], "command.cadence")?;
            Change::Schedule {
                replaces_on: parse(&c["replaces_on"], "command.replaces_on")?,
                new: p.schedule(parse(&c["new_on"], "command.new_on")?, "command.cadence")?,
                pricing: parse(&c["confirmed_pricing"], "command.confirmed_pricing")?,
            }
        }
        "cancel" | "correct_remaining" => {
            let last = parse(&c["last_service_day"], "command.last_service_day")?;
            let (regular, settlement) = remaining(c)?;
            if kind == "cancel" {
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
        "clear_cancellation" => Change::Clear {
            remove_settlement: preview
                || parse::<Option<bool>>(&c["remove_settlement"], "command.remove_settlement")?
                    .unwrap_or(false),
        },
        _ => return Err(field("command.kind", "invalid_command")),
    };
    old.change(change, now).map_err(|e| {
        invalid(
            if kind == "edit" {
                "command.changes"
            } else {
                "command"
            },
            e,
        )
    })
}

pub fn related(record: &ContractRecord, charge: Charge) -> Result<Value, Invalid> {
    let t = record.terms();
    if record.state().cancellation().is_some() {
        return Ok(Value::Null);
    }
    if charge.source == Source::First && t.trial.is_some_and(|trial| trial.last_day < charge.on) {
        if let Some(at) = t.trial_deadline()? {
            return Ok(json!({"basis":"trial","at":at}));
        }
    }
    if charge.source == Source::Recurring && t.plan.renewal() == Renewal::WithBilling {
        if let Some(rule) = t.renewal_deadline() {
            if let Some(d) = rule.related(charge.on, t.zone)? {
                return Ok(json!({"basis":"renewal","at":d.at}));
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
    let renewal = f.next_renewal(today)?;
    let mut deadlines = Vec::new();
    let mut renewal_limit = None;
    if state.cancellation().is_none() {
        deadlines.extend(t.absolute()?);
        deadlines.extend(t.trial_deadline()?);
        if let Some(rule) = t.renewal_deadline() {
            deadlines.extend(f.next_deadline(rule, t.zone, now)?.map(|d| d.at));
            if let Some(day) = renewal {
                renewal_limit = rule.related(day, t.zone)?.map(|d| d.at);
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
    Ok(
        json!({"id":record.id(),"title":record.title(),"notes":record.notes(),"plan_notice":state.planned().map(|day|crate::notices::plan_notice(record,day).map(|p|p.0)).transpose()?,"state":mode,"version":record.version(),"as_of":now,"local_today":today,"zone":t.zone,"next_charge":next,"next_price_change":f.next_price_change(today)?,"next_renewal":renewal,"renewal_deadline":renewal_limit,"next_deadline":deadlines.into_iter().filter(|at|*at>now).min(),"service_end":record.service_end(),"cancel_on":state.planned(),"paused_since":paused,"remaining":f.remaining(today)?}),
    )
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
        {
            row["replaces_on"] = json!(c.on);
        }
        rows.push(row);
    }
    let removed = record.state().cancellation().map(cancellation);
    Ok(
        json!({"id":record.id(),"version":record.version(),"title":record.title(),"notes":record.notes(),"terms":TermsInput::from(t),"summary":summary(record,now)?,"charges":rows,"reference_charges":charges.provisional.into_iter().take(3).collect::<Vec<_>>(),"cancellation":removed,"recurring_notice_enabled":record.recurring_notice_enabled()}),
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
    let next = candidate(owner, id, previous.as_ref(), &body, now, preview)?;
    let mut result = detail(&next, now).map_err(|e| invalid("command", e))?;
    let notices = crate::notices::candidates(&next, now).map_err(|e| invalid("command", e))?;
    if preview {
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
