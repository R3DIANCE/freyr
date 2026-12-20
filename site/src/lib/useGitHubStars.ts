import { useEffect, useState } from "react";
import { BUILD_STARS, REPO_SLUG } from "../config";

const CACHE_KEY = "freyr-stars";
const TTL_MS = 60 * 60 * 1000; // 1 hour: far below the 60 req/hour anonymous limit

type Cached = { slug: string; stars: number; at: number };

function readCache(slug: string): number | null {
  try {
    const c = JSON.parse(sessionStorage.getItem(CACHE_KEY) ?? "null") as Cached | null;
    if (c && c.slug === slug && Date.now() - c.at < TTL_MS && typeof c.stars === "number") return c.stars;
  } catch {
    /* ignore malformed cache or blocked storage */
  }
  return null;
}

/**
 * Star count for REPO_SLUG. Starts from the build-time value, refreshes once
 * per session from the GitHub API, and returns null when unknown (placeholder
 * repo URL, network error, rate limit).
 */
export function useGitHubStars(): number | null {
  const [stars, setStars] = useState<number | null>(() => (REPO_SLUG ? (readCache(REPO_SLUG) ?? BUILD_STARS) : null));

  useEffect(() => {
    if (!REPO_SLUG || readCache(REPO_SLUG) !== null) return;
    const slug = REPO_SLUG;
    const ctrl = new AbortController();
    fetch(`https://api.github.com/repos/${slug}`, {
      signal: ctrl.signal,
      headers: { Accept: "application/vnd.github+json" },
    })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((data: { stargazers_count?: unknown }) => {
        if (typeof data.stargazers_count !== "number") return;
        setStars(data.stargazers_count);
        try {
          sessionStorage.setItem(CACHE_KEY, JSON.stringify({ slug, stars: data.stargazers_count, at: Date.now() } satisfies Cached));
        } catch {
          /* storage unavailable */
        }
      })
      .catch(() => {
        /* keep the build-time value (or null -> "Star on GitHub") */
      });
    return () => ctrl.abort();
  }, []);

  return stars;
}
