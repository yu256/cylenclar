import Holidays from "date-holidays";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const countries = ["JP", "KR", "SG", "GB", "FR", "US"];
const startYear = 2020;
const endYear = 2050;

const __dirname = dirname(fileURLToPath(import.meta.url));
const outPath = resolve(__dirname, "../src/shared/data/holidays.generated.json");

/** @type {Record<string, Record<string, string>>} */
const result = {};

for (const country of countries) {
  const hd = new Holidays(country);
  const countryHolidays = {};
  const [zone] = hd.getTimezones();

  for (let year = startYear; year <= endYear; year++) {
    const holidays = hd.getHolidays(year);
    for (const h of holidays) {
      if (h.type !== "public") continue;
      const end = h.end.toTemporalInstant().toZonedDateTimeISO(zone).toPlainDate();
      let day = Temporal.PlainDate.from(h.date.slice(0, 10));
      // Some holidays end before midnight on their named date, so that date always counts.
      do {
        countryHolidays[day.toString()] = h.name;
        day = day.add({ days: 1 });
      } while (Temporal.PlainDate.compare(day, end) < 0);
    }
  }

  result[country] = countryHolidays;
}

mkdirSync(dirname(outPath), { recursive: true });
writeFileSync(outPath, JSON.stringify(result, null, 2) + "\n");

const totalEntries = Object.values(result).reduce((sum, c) => sum + Object.keys(c).length, 0);
console.log(
  `Generated ${totalEntries} holiday entries for ${countries.length} countries → ${outPath}`,
);
