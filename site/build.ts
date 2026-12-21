/**
 * Production build: bundles index.html with Bun's HTML bundler, then copies
 * public/ into dist/ (Bun does not do that by itself).
 *
 *   bun run build.ts
 */
import { cp, rm } from "node:fs/promises";
import { join } from "node:path";
import tailwind from "bun-plugin-tailwind";
import { createElement, type ComponentType } from "react";
import { renderToString } from "react-dom/server";
import { PrivacyPolicy } from "./src/legal/PrivacyPolicy.tsx";
import { TermsOfService } from "./src/legal/TermsOfService.tsx";
import { BASE_PATH, REPO_SLUG, REPO_URL, SITE_URL } from "./src/config.ts";

const outdir = "./dist";
// Lets CI or a fork override the base path without editing config.ts.
const publicPath = process.env.BASE_PATH ?? BASE_PATH;

/** `[workspace.package] version` from the repo's Cargo.toml, so the badge never drifts. */
async function readAppVersion(): Promise<string | null> {
  const file = Bun.file(join(import.meta.dir, "..", "Cargo.toml"));
  if (!(await file.exists())) {
    console.warn("warning: ../Cargo.toml not found; building without a version badge");
    return null;
  }
  const cargo = Bun.TOML.parse(await file.text()) as {
    workspace?: { package?: { version?: unknown } };
    package?: { version?: unknown };
  };
  const version = cargo.workspace?.package?.version ?? cargo.package?.version;
  if (typeof version !== "string") {
    console.warn("warning: no [workspace.package] version in Cargo.toml; building without a version badge");
    return null;
  }
  return version;
}
const appVersion = await readAppVersion();

/** Star count baked into the page; the browser refreshes it once per session. */
async function fetchStars(): Promise<number | null> {
  if (!REPO_SLUG) {
    console.warn("note: REPO_URL still has the OWNER placeholder; stars card shows \"Star on GitHub\"");
    return null;
  }
  try {
    const headers: Record<string, string> = { Accept: "application/vnd.github+json", "User-Agent": "freyr-site-build" };
    // In GitHub Actions, GITHUB_TOKEN lifts the 60 req/hour anonymous limit.
    if (process.env.GITHUB_TOKEN) headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
    const res = await fetch(`https://api.github.com/repos/${REPO_SLUG}`, { headers, signal: AbortSignal.timeout(8000) });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = (await res.json()) as { stargazers_count?: unknown };
    return typeof data.stargazers_count === "number" ? data.stargazers_count : null;
  } catch (err) {
    console.warn(`warning: could not fetch GitHub stars for ${REPO_SLUG}: ${(err as Error).message}`);
    return null;
  }
}
const stars = await fetchStars();

await rm(outdir, { recursive: true, force: true });

const result = await Bun.build({
  // The landing page plus the standalone legal pages (served at privacy/ and terms/).
  entrypoints: ["./index.html", "./privacy/index.html", "./terms/index.html"],
  outdir,
  target: "browser",
  minify: true,
  sourcemap: "none",
  publicPath,
  plugins: [tailwind],
  // Emit fonts as separate hashed files instead of inlining them as base64.
  loader: { ".woff2": "copy", ".woff": "copy" },
  define: {
    "process.env.NODE_ENV": JSON.stringify("production"),
    __APP_VERSION__: JSON.stringify(appVersion ?? ""),
    __GITHUB_STARS__: String(stars ?? -1),
  },
});

if (!result.success) {
  for (const log of result.logs) console.error(log);
  process.exit(1);
}

// Legal pages are prerendered, so they read without JavaScript (and by crawlers
// such as Google's OAuth verification review); the client then hydrates them.
const PRERENDER: Record<string, ComponentType> = {
  "privacy/index.html": PrivacyPolicy,
  "terms/index.html": TermsOfService,
};

for (const page of ["index.html", ...Object.keys(PRERENDER)]) {
  const htmlFile = Bun.file(`${outdir}/${page}`);
  if (!(await htmlFile.exists())) {
    console.error(`error: ${page} missing from the build output`);
    process.exit(1);
  }
  // Open Graph and canonical tags need absolute URLs.
  let html = (await htmlFile.text())
    .replaceAll("%SITE_URL%", SITE_URL)
    .replaceAll("%REPO_URL%", REPO_URL);
  const component = PRERENDER[page];
  if (component) {
    const markup = renderToString(createElement(component));
    if (!html.includes('<div id="root"></div>')) {
      console.error(`error: no empty #root in ${page}`);
      process.exit(1);
    }
    html = html.replace('<div id="root"></div>', () => `<div id="root">${markup}</div>`);
  }
  await Bun.write(htmlFile, html);
}

// Static files served as-is: .nojekyll, 404.html, og-image.png.
await cp("./public", outdir, { recursive: true });

// Size report (gzip shown for text assets).
const kb = (n: number) => `${(n / 1024).toFixed(1)} kB`.padStart(10);
let total = 0;
let totalGz = 0;
const rows = await Promise.all(
  result.outputs.map(async (o) => {
    const bytes = new Uint8Array(await o.arrayBuffer());
    const text = /\.(js|css|html|svg)$/.test(o.path);
    const gz = text ? Bun.gzipSync(bytes).length : bytes.length;
    return { name: o.path.replace(/^.*[\\/]dist[\\/]/, ""), size: bytes.length, gz, text };
  }),
);
rows.sort((a, b) => b.size - a.size);
for (const r of rows) {
  total += r.size;
  totalGz += r.gz;
  console.log(`${kb(r.size)}${r.text ? `  gzip ${kb(r.gz)}` : " ".repeat(17)}  ${r.name}`);
}
console.log(`${kb(total)}  gzip ${kb(totalGz)}  total (${rows.length} files)`);
console.log(`\nBuilt v${appVersion ?? "?"} into ${outdir} with publicPath ${publicPath}; copied public/.`);
