use crate::ApplicationError;
use cylenclar_domain::{
    Amount, BillingCycleCount, CancellationDeadline, CancellationDeadlineOffset, Contract,
    ContractAutoSchedule, ContractId, ContractOccurrence, ContractOccurrenceId,
    ContractScheduleConfig, ContractState, CurrencyCode, EventActionState, EventId, EventKind,
    LocalDate, LocalDateTime, Month, NotificationPreferences, NotificationTargetId,
    OccurrenceActionState, OccurrenceKind, PhaseDuration, PricingPhase, PricingSchedule,
    PushSubscription, RecurrenceRule, SourceType, TimezoneId, TrialEndOffset, Trimmed, UserId,
    UtcDateTime,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionView {
    pub owner_id: UserId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventInput {
    pub title: String,
    pub description: Option<String>,
    pub event_kind: EventKind,
    pub local_at: LocalDateTime,
    pub timezone_id: TimezoneId,
    pub notification_minutes_before: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PricingPhaseInput {
    pub amount: String,
    pub currency: String,
    pub duration: PhaseDurationInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PhaseDurationInput {
    Limited { cycles: u32 },
    Ongoing,
}

pub fn parse_pricing_schedule(
    phases: Option<Vec<PricingPhaseInput>>,
) -> Result<Option<PricingSchedule>, ApplicationError> {
    let Some(phases) = phases else {
        return Ok(None);
    };
    if phases.is_empty() {
        return Ok(None);
    }
    let parsed = phases
        .into_iter()
        .map(|p| {
            let amount = Amount::parse(Trimmed(p.amount))?;
            let currency = CurrencyCode::parse(Trimmed(p.currency))?.ok_or_else(|| {
                ApplicationError::invalid_input("pricing phase currency is required")
            })?;
            let duration = match p.duration {
                PhaseDurationInput::Limited { cycles } => PhaseDuration::Limited {
                    cycles: BillingCycleCount::new(cycles)?,
                },
                PhaseDurationInput::Ongoing => PhaseDuration::Ongoing,
            };
            Ok(PricingPhase {
                amount,
                currency,
                duration,
            })
        })
        .collect::<Result<Vec<_>, ApplicationError>>()?;
    Ok(Some(PricingSchedule::new(parsed)?))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractInput {
    pub title: String,
    pub notes: Option<String>,
    pub state: ContractState,
    pub pricing_schedule: Option<Vec<PricingPhaseInput>>,
    pub terms: ContractTermsInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTermsInput {
    pub timezone_id: TimezoneId,
    pub service_start_at: LocalDate,
    pub free_trial_end_at: Option<LocalDate>,
    pub first_charge_at: Option<LocalDate>,
    #[serde(default)]
    pub auto_schedule: Option<ContractAutoSchedule>,
    pub billing_rule: Option<RecurrenceRule>,
    pub renewal_rule: Option<RecurrenceRule>,
    pub cancellation_deadline_at: Option<LocalDateTime>,
    pub cancellation_deadline_hours_before: Option<u32>,
    pub cancellation_deadline_target_month: Option<u8>,
    #[serde(default)]
    pub cancellation_deadline_anchor: Option<String>,
    pub cancellation_scheduled_at: Option<LocalDate>,
    pub service_end_at: Option<LocalDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ContractScheduleMode {
    None,
    Auto(ContractAutoSchedule),
    Manual {
        billing_rule: Option<RecurrenceRule>,
        renewal_rule: Option<RecurrenceRule>,
    },
}

type ResolvedContractSchedule = (
    ContractScheduleConfig,
    Option<LocalDate>,
    Option<RecurrenceRule>,
    Option<RecurrenceRule>,
);

impl ContractScheduleMode {
    fn new(
        auto_schedule: Option<ContractAutoSchedule>,
        billing_rule: Option<RecurrenceRule>,
        renewal_rule: Option<RecurrenceRule>,
    ) -> Result<Self, ApplicationError> {
        match (auto_schedule, billing_rule, renewal_rule) {
            (Some(_), Some(_), _) | (Some(_), _, Some(_)) => Err(ApplicationError::invalid_input(
                "auto_schedule cannot be combined with billing_rule or renewal_rule",
            )),
            (Some(schedule), None, None) => Ok(Self::Auto(schedule)),
            (None, None, None) => Ok(Self::None),
            (None, billing_rule, renewal_rule) => Ok(Self::Manual {
                billing_rule,
                renewal_rule,
            }),
        }
    }

    fn resolve(
        self,
        service_start_at: LocalDate,
        free_trial_end_at: Option<LocalDate>,
        first_charge_at: Option<LocalDate>,
    ) -> Result<ResolvedContractSchedule, ApplicationError> {
        match self {
            Self::None => Ok((ContractScheduleConfig::None, first_charge_at, None, None)),
            Self::Auto(schedule) => {
                let derived = schedule.clone().derive(
                    service_start_at,
                    free_trial_end_at,
                    first_charge_at,
                )?;
                Ok((
                    ContractScheduleConfig::Auto {
                        auto_schedule: schedule,
                    },
                    Some(derived.first_charge_at),
                    Some(derived.billing_rule),
                    Some(derived.renewal_rule),
                ))
            }
            Self::Manual {
                billing_rule,
                renewal_rule,
            } => Ok((
                ContractScheduleConfig::Manual,
                first_charge_at,
                billing_rule,
                renewal_rule,
            )),
        }
    }
}

impl ContractTermsInput {
    pub fn into_domain(self) -> Result<cylenclar_domain::ContractTermsInput, ApplicationError> {
        let Self {
            timezone_id,
            service_start_at,
            free_trial_end_at,
            first_charge_at,
            auto_schedule,
            billing_rule,
            renewal_rule,
            cancellation_deadline_at,
            cancellation_deadline_hours_before,
            cancellation_deadline_target_month,
            cancellation_deadline_anchor,
            cancellation_scheduled_at,
            service_end_at,
        } = self;

        let target_month = cancellation_deadline_target_month
            .map(Month::new)
            .transpose()?;

        let anchor = cancellation_deadline_anchor.as_deref();

        let cancellation_deadline = match (
            cancellation_deadline_at,
            cancellation_deadline_hours_before,
            anchor,
        ) {
            (Some(_), Some(_), _) => {
                return Err(ApplicationError::invalid_input(
                    "cancellation_deadline_at and cancellation_deadline_hours_before are mutually exclusive",
                ));
            }
            (Some(_), None, _) if target_month.is_some() => {
                return Err(ApplicationError::invalid_input(
                    "cancellation_deadline_target_month requires renewal mode",
                ));
            }
            (Some(at), None, _) => Some(CancellationDeadline::Absolute(at)),
            (None, Some(hours), Some("trial_end")) => {
                if target_month.is_some() {
                    return Err(ApplicationError::invalid_input(
                        "cancellation_deadline_target_month is not valid for trial_end anchor",
                    ));
                }
                Some(CancellationDeadline::TrialEnd(TrialEndOffset::new(hours)?))
            }
            (None, Some(hours), Some("renewal") | None) => {
                // None → backward compat: existing data treated as renewal
                Some(CancellationDeadline::Renewal(
                    CancellationDeadlineOffset::with_target_month(hours, target_month)?,
                ))
            }
            (None, Some(_), Some(_)) => {
                return Err(ApplicationError::invalid_input(
                    "cancellation_deadline_anchor must be \"trial_end\" or \"renewal\"",
                ));
            }
            (None, None, _) if target_month.is_some() => {
                return Err(ApplicationError::invalid_input(
                    "cancellation_deadline_target_month requires renewal mode",
                ));
            }
            (None, None, _) => None,
        };

        let schedule_mode = ContractScheduleMode::new(auto_schedule, billing_rule, renewal_rule)?;
        let (schedule_config, first_charge_at, billing_rule, renewal_rule) =
            schedule_mode.resolve(service_start_at, free_trial_end_at, first_charge_at)?;

        Ok(cylenclar_domain::ContractTermsInput {
            timezone_id,
            schedule_config,
            service_start_at,
            free_trial_end_at,
            first_charge_at,
            billing_rule,
            renewal_rule,
            cancellation_deadline,
            cancellation_scheduled_at,
            service_end_at,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSubscriptionInput {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPreferencesInput {
    pub ordinary_event_enabled: bool,
    pub contract_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewActionState {
    Pending,
    Completed,
    Paid,
    Renewed,
    CancellationDone,
}

impl From<cylenclar_domain::EventActionState> for ViewActionState {
    fn from(state: cylenclar_domain::EventActionState) -> Self {
        match state {
            cylenclar_domain::EventActionState::Pending => Self::Pending,
            cylenclar_domain::EventActionState::Completed => Self::Completed,
        }
    }
}

impl From<OccurrenceActionState> for ViewActionState {
    fn from(state: OccurrenceActionState) -> Self {
        match state {
            OccurrenceActionState::Pending => Self::Pending,
            OccurrenceActionState::Completed => Self::Completed,
            OccurrenceActionState::Paid => Self::Paid,
            OccurrenceActionState::Renewed => Self::Renewed,
            OccurrenceActionState::CancellationDone => Self::CancellationDone,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingItemStatusFilter {
    Pending,
    All,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingItemView {
    pub title: String,
    pub source_type: SourceType,
    pub source_id: String,
    pub contract_id: Option<ContractId>,
    pub occurrence_kind: Option<OccurrenceKind>,
    pub visual_kind: CalendarVisualKind,
    pub timezone_id: TimezoneId,
    pub utc_at: UtcDateTime,
    pub action_state: ViewActionState,
    pub deep_link: String,
    pub is_overdue: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarVisualKind {
    OrdinaryEvent,
    Deadline,
    Billing,
    Renewal,
    Cancellation,
    ContractMilestone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarItemView {
    pub calendar_item_id: String,
    pub source_type: SourceType,
    pub source_id: String,
    pub contract_id: Option<ContractId>,
    pub title: String,
    pub subtitle: Option<String>,
    pub occurrence_kind: Option<OccurrenceKind>,
    pub visual_kind: CalendarVisualKind,
    pub action_state: ViewActionState,
    pub timezone_id: TimezoneId,
    pub utc_at: UtcDateTime,
    pub deep_link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpcomingItemView {
    pub title: String,
    pub source_type: SourceType,
    pub source_id: String,
    pub contract_id: Option<ContractId>,
    pub occurrence_kind: Option<OccurrenceKind>,
    pub visual_kind: CalendarVisualKind,
    pub timezone_id: TimezoneId,
    pub utc_at: UtcDateTime,
    pub action_state: ViewActionState,
    pub deep_link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractOverviewView {
    pub contract: Contract,
    pub terms: ContractTermsView,
    pub occurrences: Vec<ContractOccurrence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractTermsView {
    pub timezone_id: TimezoneId,
    pub schedule_config: ContractScheduleConfig,
    pub service_start_at: LocalDate,
    pub free_trial_end_at: Option<LocalDate>,
    pub first_charge_at: Option<LocalDate>,
    pub billing_rule: Option<RecurrenceRule>,
    pub renewal_rule: Option<RecurrenceRule>,
    pub cancellation_deadline_at: Option<LocalDateTime>,
    pub cancellation_deadline_hours_before: Option<u32>,
    pub cancellation_deadline_target_month: Option<u8>,
    pub cancellation_deadline_anchor: Option<String>,
    pub cancellation_scheduled_at: Option<LocalDate>,
    pub service_end_at: Option<LocalDate>,
}

impl From<cylenclar_domain::ContractTerms> for ContractTermsView {
    fn from(value: cylenclar_domain::ContractTerms) -> Self {
        let (
            cancellation_deadline_at,
            cancellation_deadline_hours_before,
            cancellation_deadline_target_month,
            cancellation_deadline_anchor,
        ) = match value.cancellation_deadline {
            Some(CancellationDeadline::Absolute(at)) => (Some(at), None, None, None),
            Some(CancellationDeadline::TrialEnd(offset)) => (
                None,
                Some(offset.hours()),
                None,
                Some("trial_end".to_owned()),
            ),
            Some(CancellationDeadline::Renewal(offset)) => (
                None,
                Some(offset.hours()),
                offset.target_month().map(|m| m.number()),
                Some("renewal".to_owned()),
            ),
            None => (None, None, None, None),
        };
        Self {
            timezone_id: value.timezone_id,
            schedule_config: value.schedule_config,
            service_start_at: value.service_start_at,
            free_trial_end_at: value.free_trial_end_at,
            first_charge_at: value.first_charge_at,
            billing_rule: value.billing_rule,
            renewal_rule: value.renewal_rule,
            cancellation_deadline_at,
            cancellation_deadline_hours_before,
            cancellation_deadline_target_month,
            cancellation_deadline_anchor,
            cancellation_scheduled_at: value.cancellation_scheduled_at,
            service_end_at: value.service_end_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractOccurrenceDetailView {
    pub contract: Contract,
    pub occurrence: ContractOccurrence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettingsView {
    pub preferences: NotificationPreferences,
    pub subscriptions: Vec<PushSubscription>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationJob {
    pub target_id: NotificationTargetId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationMessage {
    pub title: String,
    pub body: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_data: Option<NotificationActionData>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationActionData {
    pub source_type: SourceType,
    pub source_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_id: Option<String>,
    pub completed_state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchReport {
    pub target_id: NotificationTargetId,
    pub sent: usize,
    pub failed: usize,
}

#[derive(Debug, Deserialize)]
pub struct BatchActionStateInput {
    #[serde(default)]
    pub events: Vec<BatchEventActionItem>,
    #[serde(default)]
    pub occurrences: Vec<BatchOccurrenceActionItem>,
}

#[derive(Debug, Deserialize)]
pub struct BatchEventActionItem {
    pub event_id: EventId,
    pub action_state: EventActionState,
}

#[derive(Debug, Deserialize)]
pub struct BatchOccurrenceActionItem {
    pub contract_id: ContractId,
    pub occurrence_id: ContractOccurrenceId,
    pub action_state: OccurrenceActionState,
}

#[derive(Debug, Serialize)]
pub struct BatchActionStateResult {
    pub source_type: SourceType,
    pub source_id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use cylenclar_domain::{
        ContractBillingAnchorKind, ContractBillingCadence, RecurrenceAnchorKind, RecurrenceUnit,
    };

    fn sample_terms_input() -> ContractTermsInput {
        ContractTermsInput {
            timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
            service_start_at: LocalDate::parse("2026-01-10").unwrap(),
            free_trial_end_at: None,
            first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
            auto_schedule: None,
            billing_rule: None,
            renewal_rule: None,
            cancellation_deadline_at: None,
            cancellation_deadline_hours_before: None,
            cancellation_deadline_target_month: None,
            cancellation_deadline_anchor: None,
            cancellation_scheduled_at: None,
            service_end_at: None,
        }
    }

    #[test]
    fn into_domain_keeps_manual_schedule_fields() {
        let actual = ContractTermsInput {
            billing_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-01-15").unwrap(),
                )
                .unwrap(),
            ),
            renewal_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Years,
                    LocalDate::parse("2026-01-10").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Ok(cylenclar_domain::ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Manual,
                service_start_at: LocalDate::parse("2026-01-10").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-15").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-15").unwrap(),
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new(
                        1,
                        RecurrenceUnit::Years,
                        LocalDate::parse("2026-01-10").unwrap(),
                    )
                    .unwrap(),
                ),
                cancellation_deadline: None,
                cancellation_scheduled_at: None,
                service_end_at: None,
            })
        );
    }

    #[test]
    fn into_domain_derives_auto_schedule_fields() {
        let actual = ContractTermsInput {
            first_charge_at: None,
            auto_schedule: Some(ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::MonthStart,
            }),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Ok(cylenclar_domain::ContractTermsInput {
                timezone_id: TimezoneId::parse("Asia/Tokyo").unwrap(),
                schedule_config: ContractScheduleConfig::Auto {
                    auto_schedule: ContractAutoSchedule {
                        cadence: ContractBillingCadence::Monthly,
                        anchor_kind: ContractBillingAnchorKind::MonthStart,
                    },
                },
                service_start_at: LocalDate::parse("2026-01-10").unwrap(),
                free_trial_end_at: None,
                first_charge_at: Some(LocalDate::parse("2026-01-10").unwrap()),
                billing_rule: Some(
                    RecurrenceRule::new_with_anchor_kind(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-02-01").unwrap(),
                        RecurrenceAnchorKind::MonthStart,
                    )
                    .unwrap(),
                ),
                renewal_rule: Some(
                    RecurrenceRule::new_with_anchor_kind(
                        1,
                        RecurrenceUnit::Months,
                        LocalDate::parse("2026-01-01").unwrap(),
                        RecurrenceAnchorKind::MonthStart,
                    )
                    .unwrap(),
                ),
                cancellation_deadline: None,
                cancellation_scheduled_at: None,
                service_end_at: None,
            })
        );
    }

    #[test]
    fn into_domain_rejects_conflicting_schedule_modes() {
        let actual = ContractTermsInput {
            auto_schedule: Some(ContractAutoSchedule {
                cadence: ContractBillingCadence::Monthly,
                anchor_kind: ContractBillingAnchorKind::ChargeDay,
            }),
            billing_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-01-15").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::invalid_input(
                "auto_schedule cannot be combined with billing_rule or renewal_rule",
            ))
        );
    }

    #[test]
    fn into_domain_rejects_both_deadline_modes_set() {
        let actual = ContractTermsInput {
            cancellation_deadline_at: Some(LocalDateTime::parse("2026-06-01T09:00:00").unwrap()),
            cancellation_deadline_hours_before: Some(48),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::invalid_input(
                "cancellation_deadline_at and cancellation_deadline_hours_before are mutually exclusive",
            ))
        );
    }

    #[test]
    fn into_domain_passes_renewal_without_renewal_rule_to_domain() {
        // DTO layer does not check this; domain layer enforces it in ContractTerms::new()
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(48),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("DTO conversion should succeed; domain layer validates later");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::Renewal(
                cylenclar_domain::CancellationDeadlineOffset::new(48).unwrap()
            ))
        );
    }

    #[test]
    fn into_domain_accepts_renewal_with_renewal_rule() {
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(48),
            renewal_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Years,
                    LocalDate::parse("2026-01-10").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("renewal with renewal_rule should succeed");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::Renewal(
                cylenclar_domain::CancellationDeadlineOffset::new(48).unwrap()
            ))
        );
    }

    #[test]
    fn into_domain_accepts_target_month_with_renewal_and_renewal_rule() {
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(48),
            cancellation_deadline_target_month: Some(12),
            renewal_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-01-10").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("renewal with target_month should succeed");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::Renewal(
                cylenclar_domain::CancellationDeadlineOffset::with_target_month(
                    48,
                    Some(cylenclar_domain::Month::new(12).unwrap()),
                )
                .unwrap()
            ))
        );
    }

    #[test]
    fn into_domain_rejects_target_month_with_absolute_deadline() {
        let actual = ContractTermsInput {
            cancellation_deadline_at: Some(LocalDateTime::parse("2026-06-01T09:00:00").unwrap()),
            cancellation_deadline_target_month: Some(6),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::invalid_input(
                "cancellation_deadline_target_month requires renewal mode",
            ))
        );
    }

    #[test]
    fn into_domain_rejects_target_month_without_any_deadline() {
        let actual = ContractTermsInput {
            cancellation_deadline_target_month: Some(6),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::invalid_input(
                "cancellation_deadline_target_month requires renewal mode",
            ))
        );
    }

    #[test]
    fn into_domain_rejects_invalid_target_month() {
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(48),
            cancellation_deadline_target_month: Some(13),
            renewal_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Months,
                    LocalDate::parse("2026-01-10").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::Domain(
                cylenclar_domain::DomainError::InvalidMonth { value: 13 },
            ))
        );
    }

    #[test]
    fn into_domain_accepts_trial_end_anchor_with_hours() {
        let actual = ContractTermsInput {
            free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
            cancellation_deadline_hours_before: Some(6),
            cancellation_deadline_anchor: Some("trial_end".to_owned()),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("trial_end with hours should succeed");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::TrialEnd(
                cylenclar_domain::TrialEndOffset::new(6).unwrap()
            ))
        );
    }

    #[test]
    fn into_domain_passes_trial_end_without_free_trial_end_at_to_domain() {
        // DTO layer does not check this; domain layer enforces it in ContractTerms::new()
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(6),
            cancellation_deadline_anchor: Some("trial_end".to_owned()),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("DTO conversion should succeed; domain layer validates later");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::TrialEnd(
                cylenclar_domain::TrialEndOffset::new(6).unwrap()
            ))
        );
    }

    #[test]
    fn into_domain_rejects_trial_end_with_target_month() {
        let actual = ContractTermsInput {
            free_trial_end_at: Some(LocalDate::parse("2026-03-14").unwrap()),
            cancellation_deadline_hours_before: Some(6),
            cancellation_deadline_target_month: Some(3),
            cancellation_deadline_anchor: Some("trial_end".to_owned()),
            ..sample_terms_input()
        }
        .into_domain();

        assert_eq!(
            actual,
            Err(ApplicationError::invalid_input(
                "cancellation_deadline_target_month is not valid for trial_end anchor",
            ))
        );
    }

    #[test]
    fn into_domain_defaults_to_renewal_when_no_anchor() {
        let actual = ContractTermsInput {
            cancellation_deadline_hours_before: Some(48),
            renewal_rule: Some(
                RecurrenceRule::new(
                    1,
                    RecurrenceUnit::Years,
                    LocalDate::parse("2026-01-10").unwrap(),
                )
                .unwrap(),
            ),
            ..sample_terms_input()
        }
        .into_domain();

        let terms = actual.expect("no anchor should default to renewal");
        assert_eq!(
            terms.cancellation_deadline,
            Some(cylenclar_domain::CancellationDeadline::Renewal(
                cylenclar_domain::CancellationDeadlineOffset::new(48).unwrap()
            ))
        );
    }

    // ── parse_pricing_schedule tests ─────────────────────────────────

    #[test]
    fn parse_pricing_schedule_returns_none_for_none() {
        assert_eq!(parse_pricing_schedule(None).unwrap(), None);
    }

    #[test]
    fn parse_pricing_schedule_returns_none_for_empty_vec() {
        assert_eq!(parse_pricing_schedule(Some(vec![])).unwrap(), None);
    }

    #[test]
    fn parse_pricing_schedule_parses_single_ongoing() {
        let result = parse_pricing_schedule(Some(vec![PricingPhaseInput {
            amount: "1200".to_owned(),
            currency: "JPY".to_owned(),
            duration: PhaseDurationInput::Ongoing,
        }]))
        .unwrap();
        let ps = result.unwrap();
        assert_eq!(ps.phases().len(), 1);
        assert_eq!(ps.phases()[0].duration, PhaseDuration::Ongoing);
    }

    #[test]
    fn parse_pricing_schedule_parses_multi_phase() {
        let result = parse_pricing_schedule(Some(vec![
            PricingPhaseInput {
                amount: "500".to_owned(),
                currency: "JPY".to_owned(),
                duration: PhaseDurationInput::Limited { cycles: 3 },
            },
            PricingPhaseInput {
                amount: "1000".to_owned(),
                currency: "JPY".to_owned(),
                duration: PhaseDurationInput::Ongoing,
            },
        ]))
        .unwrap();
        let ps = result.unwrap();
        assert_eq!(ps.phases().len(), 2);
    }

    #[test]
    fn parse_pricing_schedule_rejects_invalid_amount() {
        let result = parse_pricing_schedule(Some(vec![PricingPhaseInput {
            amount: "not-a-number".to_owned(),
            currency: "JPY".to_owned(),
            duration: PhaseDurationInput::Ongoing,
        }]));
        assert!(result.is_err());
    }

    #[test]
    fn parse_pricing_schedule_rejects_empty_currency() {
        let result = parse_pricing_schedule(Some(vec![PricingPhaseInput {
            amount: "1200".to_owned(),
            currency: "".to_owned(),
            duration: PhaseDurationInput::Ongoing,
        }]));
        assert!(result.is_err());
    }

    #[test]
    fn parse_pricing_schedule_rejects_zero_cycles() {
        let result = parse_pricing_schedule(Some(vec![
            PricingPhaseInput {
                amount: "500".to_owned(),
                currency: "JPY".to_owned(),
                duration: PhaseDurationInput::Limited { cycles: 0 },
            },
            PricingPhaseInput {
                amount: "1000".to_owned(),
                currency: "JPY".to_owned(),
                duration: PhaseDurationInput::Ongoing,
            },
        ]));
        assert!(result.is_err());
    }

    #[test]
    fn parse_pricing_schedule_rejects_last_phase_limited() {
        let result = parse_pricing_schedule(Some(vec![PricingPhaseInput {
            amount: "500".to_owned(),
            currency: "JPY".to_owned(),
            duration: PhaseDurationInput::Limited { cycles: 3 },
        }]));
        assert!(result.is_err());
    }
}
