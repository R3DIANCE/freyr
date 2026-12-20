import { APP_VERSION } from "../config";
import { useReleases, type LatestRelease } from "./releases";

export type { LatestRelease };

/**
 * The latest published release, kept live from the GitHub API. Until it loads,
 * or if it can't, the build-time version is used and the download links are
 * built from GitHub's predictable asset URLs.
 */
export function useLatestRelease(): LatestRelease | null {
  return useReleases()?.latest ?? null;
}

/** Best-known version: the live latest release, else the version this site was built with. */
export function knownVersion(release: LatestRelease | null): string | null {
  return release?.version ?? APP_VERSION;
}
