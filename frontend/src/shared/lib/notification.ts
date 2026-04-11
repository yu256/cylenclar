export type NotificationMinutesOption = {
  value: number | null;
  label: string;
};

export const notificationMinutesPresets: NotificationMinutesOption[] = [
  { value: null, label: "通知しない" },
  { value: 0, label: "予定時刻" },
  { value: 10, label: "10分前" },
  { value: 30, label: "30分前" },
  { value: 60, label: "1時間前" },
  { value: 180, label: "3時間前" },
  { value: 720, label: "12時間前" },
  { value: 1440, label: "1日前" },
  { value: 4320, label: "3日前" },
  { value: 10080, label: "1週間前" },
];

export function isPresetValue(minutes: number | null): boolean {
  return notificationMinutesPresets.some((option) => option.value === minutes);
}

export function formatNotificationMinutesLabel(minutes: number | null | undefined) {
  if (minutes == null) return "通知しない";
  if (minutes === 0) return "予定時刻";
  const found = notificationMinutesPresets.find((option) => option.value === minutes);
  if (found) return found.label;
  return `${minutes}分前`;
}
