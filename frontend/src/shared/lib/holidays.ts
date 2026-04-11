import holidaysData from "@/shared/data/holidays.generated.json";
import { timezoneToCountry } from "./timezone";

const data = holidaysData as Record<string, Record<string, string>>;

export function getHoliday(dateKey: string, timezone: string): string | null {
  const country = timezoneToCountry(timezone);
  if (!country) return null;
  return data[country]?.[dateKey] ?? null;
}
