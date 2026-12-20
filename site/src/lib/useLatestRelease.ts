import { useEffect, useState } from "react";
import { APP_VERSION, REPO_SLUG } from "../config";

const CACHE_KEY = "freyr-latest-release";
const TTL_MS = 30 * 60 * 1000;

export type LatestRelease = {
  tag: string;
  version: string;
  /** Asset name -> { url, size in bytes }. */
  assets: Record<string, { url: string; size: number }>;
};

type Cached = { slug: string; release: LatestRelease; at: number };

function readCache(slug: string): LatestRelease | null {
  try {
    const c = JSON.parse(sessionStorage.getItem(CACHE_KEY) ?? "null") as Cached | null;
    if (c && c.slug === slug && Date.now() - c.at < TTL_MS && c.release?.tag) return c.release;
  } catch {
    /* ignore */
  }
  return null;
}

/**
 * The latest published release, from the GitHub API (cached per session).
 * Until it loads, or if it can't, the build-time version is used and the
 * download links are built from GitHub's predictable asset URLs.
 */
export function useLatestRelease(): LatestRelease | null {
  const [release, setRelease] = useState<LatestRelease | null>(() => (REPO_SLUG ? readCache(REPO_SLUG) : null));

  useEffect(() => {
    if (!REPO_SLUG || readCache(REPO_SLUG)) return;
    const slug = REPO_SLUG;
    const ctrl = new AbortController();
    fetch(`https://api.github.com/repos/${slug}/releases/latest`, {
      signal: ctrl.signal,
      headers: { Accept: "application/vnd.github+json" },
    })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(String(r.status)))))
      .then((data: { tag_name?: unknown; assets?: { name: string; browser_download_url: string; size: number }[] }) => {
        if (typeof data.tag_name !== "string") return;
        const assets: LatestRelease["assets"] = {};
        for (const a of data.assets ?? []) {
          // Only GitHub's own download host.
          if (a.browser_download_url.startsWith(`https://github.com/${slug}/releases/download/`)) {
            assets[a.name] = { url: a.browser_download_url, size: a.size };
          }
        }
        const value = { tag: data.tag_name, version: data.tag_name.replace(/^v/, ""), assets };
        setRelease(value);
        try {
          sessionStorage.setItem(CACHE_KEY, JSON.stringify({ slug, release: value, at: Date.now() } satisfies Cached));
        } catch {
          /* storage unavailable */
        }
      })
      .catch(() => {
        /* fall back to the build-time version */
      });
    return () => ctrl.abort();
  }, []);

  return release;
}

/** Best-known version: the live latest release, else the version this site was built with. */
export function knownVersion(release: LatestRelease | null): string | null {
  return release?.version ?? APP_VERSION;
}
