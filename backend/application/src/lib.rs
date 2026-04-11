mod clock;
mod dto;
mod error;
mod labels;
mod ports;
mod support;

pub mod action_states;
pub mod auto_complete;
pub mod calendar;
pub mod contracts;
pub mod events;
pub mod notifications;
pub mod pending_items;
pub mod upcoming;

#[cfg(test)]
mod tests;

pub use clock::{Clock, SystemClock};
pub use cylenclar_domain::{
    ContractAutoSchedule, ContractBillingAnchorKind, ContractBillingCadence,
};
pub use dto::{
    BatchActionStateInput, BatchActionStateResult, BatchEventActionItem, BatchOccurrenceActionItem,
    CalendarItemView, CalendarVisualKind, ContractInput, ContractOccurrenceDetailView,
    ContractOverviewView, ContractTermsInput, ContractTermsView, DispatchReport, EventInput,
    NotificationActionData, NotificationJob, NotificationMessage, NotificationPreferencesInput,
    NotificationSettingsView, PendingItemStatusFilter, PendingItemView, PushSubscriptionInput,
    SessionView, UpcomingItemView, ViewActionState,
};
pub use error::{ApplicationError, RepositoryError};
pub use ports::{
    AutoCompleteReader, ContractOccurrenceReader, ContractOccurrenceWriter, ContractRecordReader,
    ContractRecordWriter, EventReader, EventWriter, NotificationDispatchWriter,
    NotificationPreferencesReader, NotificationPreferencesWriter, NotificationTargetReader,
    NotificationTargetWriter, PushSender, PushSubscriptionReader, PushSubscriptionWriter,
};
