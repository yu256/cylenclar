import { formatTimezoneShortLabel } from "./timezone";

const relativeFormatter = new Intl.RelativeTimeFormat("ja-JP", {
  numeric: "auto",
});

const monthFormatter = new Intl.DateTimeFormat("ja-JP", {
  year: "numeric",
  month: "long",
});

const dayFormatter = new Intl.DateTimeFormat("ja-JP", {
  month: "short",
  day: "numeric",
  weekday: "short",
});

const dayFormatterWithYear = new Intl.DateTimeFormat("ja-JP", {
  year: "numeric",
  month: "short",
  day: "numeric",
  weekday: "short",
});

function selectDayFormatter(date: Date) {
  return date.getFullYear() !== new Date().getFullYear() ? dayFormatterWithYear : dayFormatter;
}

const dateFormatter = new Intl.DateTimeFormat("ja-JP", {
  month: "short",
  day: "numeric",
});

const timeFormatter = new Intl.DateTimeFormat("ja-JP", {
  hour: "2-digit",
  minute: "2-digit",
});

const timestampFormatter = new Intl.DateTimeFormat("ja-JP", {
  year: "numeric",
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

function pad(value: number) {
  return String(value).padStart(2, "0");
}

export function parseLocalDateTime(value: string) {
  if (!value) {
    return null;
  }

  const [datePart, timePart = "00:00:00"] = value.split("T");
  const [year, month, day] = datePart.split("-").map(Number);
  const [hours, minutes, seconds = 0] = timePart.split(":").map(Number);

  if ([year, month, day, hours, minutes, seconds].some(Number.isNaN)) {
    return null;
  }

  return new Date(year, month - 1, day, hours, minutes, seconds);
}

export function toApiLocalDateTime(value: string) {
  return value.length === 16 ? `${value}:00` : value;
}

export function optionalApiLocalDateTime(value: string) {
  const trimmed = value.trim();
  return trimmed ? toApiLocalDateTime(trimmed) : undefined;
}

export function toInputDateTimeValue(value: string | null | undefined) {
  return value ? value.slice(0, 16) : "";
}

export function toInputDateValue(value: string | null | undefined) {
  return value ? value.slice(0, 10) : "";
}

export function optionalApiLocalDate(value: string) {
  const trimmed = value.trim();
  return trimmed ? trimmed.slice(0, 10) : undefined;
}

export function formatLocalDate(value: string, timezoneId?: string) {
  const parsed = parseLocalDateTime(`${value.slice(0, 10)}T00:00:00`);
  if (!parsed) {
    return value;
  }
  return `${selectDayFormatter(parsed).format(parsed)}${
    timezoneId ? `（${formatTimezoneShortLabel(timezoneId)}）` : ""
  }`;
}

export function toDateKey(date: Date) {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

export function isoDateKey(value: string) {
  return value.slice(0, 10);
}

export function parseMonthKey(value: string | null) {
  if (!value || !/^\d{4}-\d{2}$/.test(value)) {
    return null;
  }

  const [year, month] = value.split("-").map(Number);
  return new Date(year, month - 1, 1);
}

export function toMonthKey(value: Date) {
  return `${value.getFullYear()}-${pad(value.getMonth() + 1)}`;
}

export function addMonths(month: Date, offset: number) {
  return new Date(month.getFullYear(), month.getMonth() + offset, 1);
}

export function startOfCurrentMonth() {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), 1);
}

export function buildMonthGrid(month: Date) {
  const firstDay = new Date(month.getFullYear(), month.getMonth(), 1);
  const start = new Date(firstDay);
  start.setDate(firstDay.getDate() - firstDay.getDay());

  const weeks: Date[][] = [];
  const cursor = new Date(start);

  for (let weekIndex = 0; weekIndex < 6; weekIndex += 1) {
    const week: Date[] = [];
    for (let dayIndex = 0; dayIndex < 7; dayIndex += 1) {
      week.push(new Date(cursor));
      cursor.setDate(cursor.getDate() + 1);
    }
    weeks.push(week);
  }

  return weeks;
}

export function monthRange(month: Date) {
  const first = new Date(month.getFullYear(), month.getMonth(), 1, 0, 0, 0);
  first.setDate(first.getDate() - 1);
  const last = new Date(month.getFullYear(), month.getMonth() + 1, 0, 23, 59, 59);
  last.setDate(last.getDate() + 1);

  return {
    from: `${toDateKey(first)}T00:00:00`,
    to: `${toDateKey(last)}T23:59:59`,
  };
}

export function formatMonthLabel(month: Date) {
  return monthFormatter.format(month);
}

export function formatDayLabel(dateKey: string) {
  // The caller has already grouped items by calendar day in the viewer's timezone.
  const date = new Date(dateKey + "T12:00:00");
  return selectDayFormatter(date).format(date);
}

export function formatShortDate(value: string) {
  const parsed = parseLocalDateTime(value);
  return parsed ? dateFormatter.format(parsed) : value;
}

export function formatShortTime(value: string) {
  const parsed = parseLocalDateTime(value);
  return parsed ? timeFormatter.format(parsed) : value.slice(11, 16);
}

export function formatLocalDateTime(value: string, timezoneId?: string) {
  const parsed = parseLocalDateTime(value);
  if (!parsed) {
    return value;
  }

  return `${selectDayFormatter(parsed).format(parsed)} ${timeFormatter.format(parsed)}${
    timezoneId ? `（${formatTimezoneShortLabel(timezoneId)}）` : ""
  }`;
}

export function formatRelativeDayLabel(dateKey: string) {
  const target = parseLocalDateTime(`${dateKey}T00:00:00`);
  if (!target) {
    return dateKey;
  }

  const today = new Date();
  const todayAtMidnight = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const diffMs = target.getTime() - todayAtMidnight.getTime();
  const diffDays = Math.round(diffMs / 86_400_000);

  return relativeFormatter.format(diffDays, "day");
}

export function daysUntil(value: string) {
  const target = parseLocalDateTime(value);
  if (!target) {
    return null;
  }

  const now = new Date();
  return Math.ceil((target.getTime() - now.getTime()) / 86_400_000);
}

export function formatAmount(
  amount: string | null | undefined,
  currency: string | null | undefined,
) {
  if (!amount) {
    return null;
  }

  if (!currency) {
    const parsed = Number(amount);
    return Number.isFinite(parsed) ? new Intl.NumberFormat("ja-JP").format(parsed) : amount;
  }

  const parsed = Number(amount);
  if (!Number.isFinite(parsed)) {
    return `${amount} ${currency}`;
  }

  try {
    return new Intl.NumberFormat("ja-JP", {
      style: "currency",
      currency,
      currencyDisplay: currency === "JPY" ? "symbol" : "narrowSymbol",
    }).format(parsed);
  } catch {
    return `${amount} ${currency}`;
  }
}

export function formatIsoTimestamp(value: string) {
  const parsed = new Date(value);
  return Number.isNaN(parsed.getTime()) ? value : timestampFormatter.format(parsed);
}

export function utcToDateKeyInTimezone(utcAt: string, timezone: string) {
  const date = new Date(utcAt);
  const formatter = new Intl.DateTimeFormat("en-CA", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    timeZone: timezone,
  });
  return formatter.format(date);
}

export function formatViewerLocalTime(utcAt: string, viewerTz: string) {
  const date = new Date(utcAt);
  return new Intl.DateTimeFormat("ja-JP", {
    hour: "2-digit",
    minute: "2-digit",
    timeZone: viewerTz,
  }).format(date);
}

export function formatDualTimezoneLabel(
  utcAt: string,
  timezoneId: string,
  viewerTz: string,
  withDate = false,
) {
  const local = (zone: string) =>
    (withDate ? utcToDateKeyInTimezone(utcAt, zone) + " " : "") +
    formatViewerLocalTime(utcAt, zone);
  const eventTime = local(timezoneId);
  const eventTzLabel = formatTimezoneShortLabel(timezoneId);

  if (timezoneId === viewerTz) {
    return `${eventTime}（${eventTzLabel}）`;
  }

  const viewerTime = local(viewerTz);
  const viewerTzLabel = formatTimezoneShortLabel(viewerTz);
  return `${eventTime} ${eventTzLabel} → ${viewerTime} ${viewerTzLabel}`;
}
