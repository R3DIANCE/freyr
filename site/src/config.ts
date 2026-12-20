/**
 * Site-wide configuration. This is the only file to edit before deploying.
 * It is imported by both the React app and vite.config.ts, so keep it free of
 * browser- or Node-specific APIs.
 */

// The repository that hosts Freyr.
// Every download link, GitHub button and Open Graph URL is derived from it.
export const REPO_URL = "https://github.com/R3DIANCE/freyr";

/**
 * GitHub Pages base path. A project page served at
 * https://OWNER.github.io/freyr/ needs "/freyr/" (the repository name).
 * Use "/" for a user/organisation page (OWNER.github.io) or a custom domain.
 * Must start and end with a slash.
 */
export const BASE_PATH = "/freyr/";

/**
 * Public URL of the deployed site, used for canonical and Open Graph tags.
 * Derived from REPO_URL + BASE_PATH; override it if you use a custom domain,
 * e.g. "https://mail.example.org/".
 */
export const SITE_URL = (() => {
  const owner = REPO_URL.replace(/\/+$/, "").split("/").at(-2) ?? "OWNER";
  return `https://${owner.toLowerCase()}.github.io${BASE_PATH}`;
})();

/** The app is pre-release, so Download points at the Releases page. */
export const RELEASES_URL = `${REPO_URL}/releases`;
export const LICENSE_URL = `${REPO_URL}/blob/main/LICENSE`;
export const CLONE_URL = `${REPO_URL}.git`;
export const LATEST_RELEASE_URL = `${REPO_URL}/releases/latest`;

/**
 * App version, read by build.ts from the workspace Cargo.toml
 * (`[workspace.package] version`) and injected at build time. Never edit it
 * here. It is null in `bun run dev`, where the badge falls back to a dot.
 */
export const APP_VERSION: string | null =
  typeof __APP_VERSION__ === "string" && __APP_VERSION__ ? __APP_VERSION__ : null;

/** "owner/repo" parsed from REPO_URL, or null while OWNER is still a placeholder. */
export const REPO_SLUG: string | null = (() => {
  const m = REPO_URL.match(/github\.com\/([^/]+)\/([^/#?]+?)(?:\.git)?\/?$/i);
  if (!m || m[1] === "OWNER") return null;
  return `${m[1]}/${m[2]}`;
})();

/**
 * Star count fetched by build.ts at build time (null if unavailable). The
 * StarsCard refreshes it at runtime, cached in sessionStorage.
 */
export const BUILD_STARS: number | null =
  typeof __GITHUB_STARS__ === "number" && __GITHUB_STARS__ >= 0 ? __GITHUB_STARS__ : null;
