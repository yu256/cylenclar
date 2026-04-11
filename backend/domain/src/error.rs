use crate::contract::OccurrenceActionState;
use crate::event::EventActionState;
use crate::notification::NotificationStatus;
use crate::temporal::{RecurrenceAnchorKind, RecurrenceUnit};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentifierKind {
    UserId,
    EventId,
    ContractId,
    ContractTermsId,
    ContractOccurrenceId,
    PushSubscriptionId,
    NotificationTargetId,
    NotificationDispatchId,
}

impl fmt::Display for IdentifierKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    OrdinaryEvent,
    Contract,
}

impl fmt::Display for EntityKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OrdinaryEvent => f.write_str("ordinary_event"),
            Self::Contract => f.write_str("contract"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeField {
    LocalAt,
    ScheduledLocalAt,
    TermsVersion,
    CancellationDeadlineHoursBefore,
    BillingCycleCount,
    NotificationMinutesBefore,
}

impl fmt::Display for RangeField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LocalAt => f.write_str("local_at"),
            Self::ScheduledLocalAt => f.write_str("scheduled_local_at"),
            Self::TermsVersion => f.write_str("terms_version"),
            Self::CancellationDeadlineHoursBefore => {
                f.write_str("cancellation_deadline_hours_before")
            }
            Self::BillingCycleCount => f.write_str("billing_cycle_count"),
            Self::NotificationMinutesBefore => f.write_str("notification_minutes_before"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionState {
    Event(EventActionState),
    Occurrence(OccurrenceActionState),
    Notification(NotificationStatus),
}

impl ActionState {
    fn entity(&self) -> &'static str {
        match self {
            Self::Event(_) => "ordinary_event",
            Self::Occurrence(_) => "contract_occurrence",
            Self::Notification(_) => "notification_target",
        }
    }
}

impl fmt::Display for ActionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Event(s) => fmt::Debug::fmt(s, f),
            Self::Occurrence(s) => fmt::Debug::fmt(s, f),
            Self::Notification(s) => fmt::Debug::fmt(s, f),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DomainError {
    InvalidIdentifier {
        kind: IdentifierKind,
        value: String,
    },
    InvalidTimezone {
        value: String,
    },
    InvalidLocalDate {
        value: String,
    },
    InvalidLocalDateTime {
        value: String,
    },
    EmptyTitle {
        entity: EntityKind,
    },
    InvalidAmount {
        value: String,
    },
    InvalidCurrency {
        value: String,
    },
    InvalidRecurrenceInterval {
        every: u32,
    },
    InvalidRecurrenceAnchor {
        unit: RecurrenceUnit,
        anchor_kind: RecurrenceAnchorKind,
        anchor_at: String,
    },
    InvalidRange {
        field: RangeField,
    },
    InvalidActionTransition {
        from: ActionState,
        to: ActionState,
    },
    InvalidMonth {
        value: u8,
    },
    MissingRenewalRuleForRenewal,
    MissingFreeTrialEndAtForTrialEnd,
    EmptyPricingSchedule,
    LastPhaseMustBeOngoing,
    OngoingPhaseMustBeLast,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier { kind, value } => {
                write!(f, "{kind} is invalid: {value}")
            }
            Self::InvalidTimezone { value } => write!(f, "timezone is invalid: {value}"),
            Self::InvalidLocalDate { value } => write!(f, "local date is invalid: {value}"),
            Self::InvalidLocalDateTime { value } => write!(f, "local datetime is invalid: {value}"),
            Self::EmptyTitle { entity } => write!(f, "{entity} title must not be empty"),
            Self::InvalidAmount { value } => write!(f, "amount is invalid: {value}"),
            Self::InvalidCurrency { value } => {
                write!(f, "currency must be a 3-letter uppercase code: {value}")
            }
            Self::InvalidRecurrenceInterval { every } => {
                write!(f, "recurrence interval must be positive: {every}")
            }
            Self::InvalidRecurrenceAnchor {
                unit,
                anchor_kind,
                anchor_at,
            } => write!(
                f,
                "recurrence anchor is invalid for {unit:?}: {anchor_kind:?} at {anchor_at}"
            ),
            Self::InvalidRange { field } => write!(f, "{field} range is invalid"),
            Self::InvalidActionTransition { from, to } => {
                write!(f, "{} cannot transition from {from} to {to}", from.entity())
            }
            Self::InvalidMonth { value } => write!(f, "month must be 1-12: {value}"),
            Self::MissingRenewalRuleForRenewal => {
                f.write_str("renewal anchor requires a renewal_rule")
            }
            Self::MissingFreeTrialEndAtForTrialEnd => {
                f.write_str("trial_end anchor requires free_trial_end_at")
            }
            Self::EmptyPricingSchedule => {
                f.write_str("pricing schedule must have at least one phase")
            }
            Self::LastPhaseMustBeOngoing => f.write_str("the last pricing phase must be ongoing"),
            Self::OngoingPhaseMustBeLast => {
                f.write_str("only the last pricing phase may be ongoing")
            }
        }
    }
}

impl std::error::Error for DomainError {}
