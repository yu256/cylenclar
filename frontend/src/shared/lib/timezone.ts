const commonTimezones = [
  "Asia/Tokyo",
  "UTC",
  "Asia/Seoul",
  "Asia/Singapore",
  "Europe/London",
  "Europe/Paris",
  "America/Los_Angeles",
  "America/Denver",
  "America/Chicago",
  "America/New_York",
];

const timezoneLabels: Record<string, string> = {
  "Asia/Tokyo": "日本時間 (JST)",
  UTC: "協定世界時 (UTC)",
  "Asia/Seoul": "韓国標準時 (KST)",
  "Asia/Singapore": "シンガポール時間 (SGT)",
  "Europe/London": "ロンドン時間 (GMT/BST)",
  "Europe/Paris": "パリ時間 (CET/CEST)",
  "America/Los_Angeles": "ロサンゼルス時間 (PT)",
  "America/Denver": "デンバー時間 (MT)",
  "America/Chicago": "シカゴ時間 (CT)",
  "America/New_York": "ニューヨーク時間 (ET)",
};

const timezoneShortLabels: Record<string, string> = {
  "Asia/Tokyo": "JST",
  UTC: "UTC",
  "Asia/Seoul": "KST",
  "Asia/Singapore": "SGT",
  "Europe/London": "GMT/BST",
  "Europe/Paris": "CET/CEST",
  "America/Los_Angeles": "PT",
  "America/Denver": "MT",
  "America/Chicago": "CT",
  "America/New_York": "ET",
};

export function detectUserTimezone() {
  return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
}

export function listTimezones() {
  const fromIntl =
    typeof Intl.supportedValuesOf === "function"
      ? Intl.supportedValuesOf("timeZone")
      : commonTimezones;
  const priority = [detectUserTimezone(), ...commonTimezones];
  const ordered = new Set<string>(priority);

  for (const timezone of fromIntl) {
    ordered.add(timezone);
  }

  return [...ordered];
}

export function formatTimezoneLabel(timezone: string) {
  return timezoneLabels[timezone] ?? timezone.replaceAll("_", " / ");
}

export function formatTimezoneShortLabel(timezone: string) {
  return timezoneShortLabels[timezone] ?? timezone;
}

const timezoneCountryMap: Record<string, string | null> = {
  "Asia/Tokyo": "JP",
  UTC: null,
  "Asia/Seoul": "KR",
  "Asia/Singapore": "SG",
  "Europe/London": "GB",
  "Europe/Paris": "FR",
  "America/Los_Angeles": "US",
  "America/Denver": "US",
  "America/Chicago": "US",
  "America/New_York": "US",
};

export function timezoneToCountry(timezone: string): string | null {
  return timezoneCountryMap[timezone] ?? null;
}
