use crate::CalendarVisualKind;
use cylenclar_domain::{EventKind, OccurrenceKind};

pub(crate) fn visual_kind_for_event(event_kind: EventKind) -> CalendarVisualKind {
    match event_kind {
        EventKind::Deadline => CalendarVisualKind::Deadline,
        _ => CalendarVisualKind::OrdinaryEvent,
    }
}

pub(crate) fn visual_kind_for_occurrence(occurrence_kind: OccurrenceKind) -> CalendarVisualKind {
    match occurrence_kind {
        OccurrenceKind::Billing | OccurrenceKind::FirstCharge => CalendarVisualKind::Billing,
        OccurrenceKind::Renewal => CalendarVisualKind::Renewal,
        OccurrenceKind::CancellationDeadline
        | OccurrenceKind::CancellationScheduled
        | OccurrenceKind::ServiceEnd => CalendarVisualKind::Cancellation,
        OccurrenceKind::FreeTrialEnd => CalendarVisualKind::ContractMilestone,
    }
}

pub(crate) fn event_kind_label(event_kind: EventKind) -> &'static str {
    match event_kind {
        EventKind::Meeting => "Meeting",
        EventKind::Appointment => "Appointment",
        EventKind::Reminder => "Reminder",
        EventKind::Deadline => "Deadline",
        EventKind::Anniversary => "Anniversary",
        EventKind::Travel => "Travel",
        EventKind::General => "Event",
    }
}

pub(crate) fn occurrence_kind_label(occurrence_kind: OccurrenceKind) -> &'static str {
    match occurrence_kind {
        OccurrenceKind::FreeTrialEnd => "Free trial end",
        OccurrenceKind::FirstCharge => "First charge",
        OccurrenceKind::Billing => "Billing",
        OccurrenceKind::Renewal => "Renewal",
        OccurrenceKind::CancellationDeadline => "Cancellation deadline",
        OccurrenceKind::CancellationScheduled => "Cancellation scheduled",
        OccurrenceKind::ServiceEnd => "Service end",
    }
}
