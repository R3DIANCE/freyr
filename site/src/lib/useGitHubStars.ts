import { BUILD_STARS, REPO_SLUG } from "../config";
import { createPoll } from "./poll";

const usePolledStars = createPoll<number>({
  key: "freyr-stars-v2",
  url: () => (REPO_SLUG ? `https://api.github.com/repos/${REPO_SLUG}` : null),
  parse: (d) => {
    const n = (d as { stargazers_count?: unknown }).stargazers_count;
    return typeof n === "number" ? n : null;
  },
  everyMs: 5 * 60 * 1000,
  api: true,
});

/**
 * Star count for REPO_SLUG, refreshed every few minutes while the page is open.
 * Starts from the build-time value; null when unknown (placeholder repo URL).
 */
export function useGitHubStars(): number | null {
  const live = usePolledStars();
  return live ?? (REPO_SLUG ? BUILD_STARS : null);
}
