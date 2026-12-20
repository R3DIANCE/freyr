import { useEffect, useState } from "react";
import { REPO_SLUG } from "../config";

export type ActiveUsers = {
  updated: string;
  lastHour: number | null;
  peak24h: number | null;
  /** Up to 24 hourly values, oldest first, for the sparkline. */
  hourly: number[];
};

/**
 * "People using Freyr in the last hour", from stats.json on the `stats` branch
 * (written hourly by .github/workflows/stats.yml from the anonymous ping).
 * raw.githubusercontent.com allows cross-origin reads and caches for minutes.
 */
export function useActiveUsers(): ActiveUsers | null {
  const [data, setData] = useState<ActiveUsers | null>(null);

  useEffect(() => {
    if (!REPO_SLUG) return;
    const ctrl = new AbortController();
    fetch(`https://raw.githubusercontent.com/${REPO_SLUG}/stats/stats.json`, { signal: ctrl.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((s: { updated?: string; active_last_hour?: number | null; peak_24h?: number | null; hourly?: { active: number }[] }) => {
        if (typeof s.updated !== "string") return;
        setData({
          updated: s.updated,
          lastHour: typeof s.active_last_hour === "number" ? s.active_last_hour : null,
          peak24h: typeof s.peak_24h === "number" ? s.peak_24h : null,
          hourly: (s.hourly ?? []).slice(-24).map((h) => (Number.isFinite(h.active) ? h.active : 0)),
        });
      })
      .catch(() => {
        /* no stats yet */
      });
    return () => ctrl.abort();
  }, []);

  return data;
}
