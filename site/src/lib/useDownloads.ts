import { useEffect, useState } from "react";
import { REPO_SLUG } from "../config";

const CACHE_KEY = "freyr-downloads";
const TTL_MS = 60 * 60 * 1000;

type Cached = { slug: string; count: number; at: number };

function readCache(slug: string): number | null {
  try {
    const c = JSON.parse(sessionStorage.getItem(CACHE_KEY) ?? "null") as Cached | null;
    if (c && c.slug === slug && Date.now() - c.at < TTL_MS && typeof c.count === "number") return c.count;
  } catch {
    /* ignore */
  }
  return null;
}

/**
 * How many people downloaded Freyr: GitHub's public download counter for the
 * release archives, summed over all releases. It is the only usage number the
 * project has; the app itself reports nothing. The bare binaries fetched by
 * the in-app updater are left out so updates don't count as new users.
 */
export function useDownloads(): number | null {
  const [count, setCount] = useState<number | null>(() => (REPO_SLUG ? readCache(REPO_SLUG) : null));

  useEffect(() => {
    if (!REPO_SLUG || readCache(REPO_SLUG) !== null) return;
    const slug = REPO_SLUG;
    const ctrl = new AbortController();
    fetch(`https://api.github.com/repos/${slug}/releases?per_page=100`, {
      signal: ctrl.signal,
      headers: { Accept: "application/vnd.github+json" },
    })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((releases: { assets?: { name: string; download_count: number }[] }[]) => {
        if (!Array.isArray(releases)) return;
        const total = releases
          .flatMap((r) => r.assets ?? [])
          .filter((a) => /\.(zip|tar\.gz)$/.test(a.name))
          .reduce((sum, a) => sum + (a.download_count || 0), 0);
        setCount(total);
        try {
          sessionStorage.setItem(CACHE_KEY, JSON.stringify({ slug, count: total, at: Date.now() } satisfies Cached));
        } catch {
          /* storage unavailable */
        }
      })
      .catch(() => {
        /* unknown: the card says so */
      });
    return () => ctrl.abort();
  }, []);

  return count;
}
