import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { EventRecord } from "../api/events-api";
import { createEventFormState } from "./event-form";

function baseEventRecord(): EventRecord {
  return {
    id: "evt_1",
    title: "ミーティング",
    description: "週次定例",
    event_kind: "meeting",
    local_at: "2026-03-20T14:00:00",
    timezone_id: "Asia/Tokyo",
    notification_minutes_before: 30,
    action_state: "pending",
    created_at: "2026-03-01T00:00:00Z",
    updated_at: "2026-03-01T00:00:00Z",
  };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-03-17T15:30:00"));
});

afterEach(() => {
  vi.useRealTimers();
});

describe("createEventFormState — from existing record", () => {
  it("populates all fields from existing event record", () => {
    const actual = createEventFormState(baseEventRecord(), null);

    expect(actual).toEqual({
      title: "ミーティング",
      description: "週次定例",
      event_kind: "meeting",
      local_at: "2026-03-20T14:00",
      timezone_id: "Asia/Tokyo",
      notification_minutes_before: "30",
    });
  });

  it("maps null description to empty string", () => {
    const record = { ...baseEventRecord(), description: null };
    const actual = createEventFormState(record, null);

    expect(actual.description).toBe("");
  });

  it("falls back to default notification when record value is null", () => {
    const record = { ...baseEventRecord(), notification_minutes_before: null };
    const actual = createEventFormState(record, null);

    expect(actual.notification_minutes_before).toBe("1440");
  });
});

describe("createEventFormState — new event defaults", () => {
  it("uses sensible defaults for all fields", () => {
    const actual = createEventFormState(null, null);

    expect(actual).toEqual({
      title: "",
      description: "",
      event_kind: "general",
      local_at: "2026-03-17T09:00",
      timezone_id: expect.any(String),
      notification_minutes_before: "1440",
    });
  });
});

describe("createEventFormState — defaultDate", () => {
  it("uses defaultDate as the date portion for new event", () => {
    const actual = createEventFormState(null, "2026-05-20");

    expect(actual.local_at).toBe("2026-05-20T09:00");
  });

  it("ignores defaultDate when editing existing event", () => {
    const actual = createEventFormState(baseEventRecord(), "2026-05-20");

    expect(actual.local_at).toBe("2026-03-20T14:00");
  });

  it("falls back to today when defaultDate is null", () => {
    const actual = createEventFormState(null, null);

    expect(actual.local_at).toBe("2026-03-17T09:00");
  });
});
