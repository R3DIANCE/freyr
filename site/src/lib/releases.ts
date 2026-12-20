import { REPO_SLUG } from "../config";
import { createPoll } from "./poll";

export type LatestRelease = {
  tag: string;
  version: string;
  /** Asset name -> { url, size in bytes }. */
  assets: Record<string, { url: string; size: number }>;
};

export type Releases = { latest: LatestRelease | null; downloads: number };

type ApiRelease = {
  tag_name?: string;
  draft?: boolean;
  prerelease?: boolean;
  assets?: { name: string; browser_download_url: string; size: number; download_count: number }[];
};

/**
 * One request feeds both the download button (latest release) and the
 * download count. Downloads are the release archives only: the bare binaries
 * the in-app updater fetches are left out, so updates don't count as new users.
 * The hidden `stats` pre-release (the usage counter) is skipped.
 */
export const useReleases = createPoll<Releases>({
  key: "freyr-releases-v2",
  url: () => (REPO_SLUG ? `https://api.github.com/repos/${REPO_SLUG}/releases?per_page=100` : null),
  parse: (json) => {
    if (!Array.isArray(json) || !REPO_SLUG) return null;
    const slug = REPO_SLUG;
    const published = (json as ApiRelease[]).filter((r) => !r.draft && !r.prerelease && typeof r.tag_name === "string");
    const downloads = published
      .flatMap((r) => r.assets ?? [])
      .filter((a) => /\.(zip|tar\.gz)$/.test(a.name))
      .reduce((sum, a) => sum + (a.download_count || 0), 0);
    const top = published[0];
    let latest: LatestRelease | null = null;
    if (top?.tag_name) {
      const assets: LatestRelease["assets"] = {};
      for (const a of top.assets ?? []) {
        // Only GitHub's own download host.
        if (a.browser_download_url.startsWith(`https://github.com/${slug}/releases/download/`)) {
          assets[a.name] = { url: a.browser_download_url, size: a.size };
        }
      }
      latest = { tag: top.tag_name, version: top.tag_name.replace(/^v/, ""), assets };
    }
    return { latest, downloads };
  },
  everyMs: 5 * 60 * 1000,
  api: true,
});
