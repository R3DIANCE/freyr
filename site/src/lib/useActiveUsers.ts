import { REPO_SLUG } from "../config";
import { createPoll } from "./poll";

export type ActiveUsers = {
  updated: string;
  lastHour: number | null;
  peak24h: number | null;
  /** Up to 24 hourly values, oldest first, for the sparkline. */
  hourly: number[];
};

type StatsFile = {
  updated?: string;
  active_last_hour?: number | null;
  peak_24h?: number | null;
  hourly?: { active: number }[];
};

/**
 * "People using Freyr in the last hour", from stats.json on the `stats` branch
 * (written hourly by .github/workflows/stats.yml from the anonymous ping).
 * raw.githubusercontent.com isn't rate limited like the API; it caches for
 * about 5 minutes, so polling more often than that gains nothing.
 */
export const useActiveUsers = createPoll<ActiveUsers>({
  key: "freyr-active-v2",
  url: () =>
    REPO_SLUG
      ? `https://raw.githubusercontent.com/${REPO_SLUG}/stats/stats.json?t=${Math.floor(Date.now() / 300_000)}`
      : null,
  parse: (json) => {
    const s = json as StatsFile;
    if (typeof s?.updated !== "string") return null;
    return {
      updated: s.updated,
      lastHour: typeof s.active_last_hour === "number" ? s.active_last_hour : null,
      peak24h: typeof s.peak_24h === "number" ? s.peak_24h : null,
      hourly: (s.hourly ?? []).slice(-24).map((h) => (Number.isFinite(h.active) ? h.active : 0)),
    };
  },
  everyMs: 5 * 60 * 1000,
  api: false,
});
