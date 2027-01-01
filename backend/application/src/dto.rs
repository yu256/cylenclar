use cylenclar_domain::{
    EventActionState, EventId, EventKind, LocalDateTime, NotificationPreferences,
    NotificationTargetId, PushSubscription, SourceType, TimezoneId, UserId,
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
}

impl From<cylenclar_domain::EventActionState> for ViewActionState {
    fn from(state: cylenclar_domain::EventActionState) -> Self {
        match state {
            cylenclar_domain::EventActionState::Pending => Self::Pending,
            cylenclar_domain::EventActionState::Completed => Self::Completed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingItemStatusFilter {
    Pending,
    All,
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
    pub completed_state: ViewActionState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchReport {
    pub target_id: NotificationTargetId,
    pub sent: usize,
    pub failed: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BatchActionStateInput {
    #[serde(default)]
    pub events: Vec<BatchEventActionItem>,
}

#[derive(Debug, Deserialize)]
pub struct BatchEventActionItem {
    pub event_id: EventId,
    pub action_state: EventActionState,
}

#[derive(Debug, Serialize)]
pub struct BatchActionStateResult {
    pub source_type: SourceType,
    pub source_id: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
