# Freyr landing page

The static site for Freyr, built with **Bun** (bundler, dev server, package
manager), React, TypeScript and Tailwind CSS v4 (`bun-plugin-tailwind`).
Type is Inter (self-hosted `@fontsource-variable/inter`); code uses the system
monospace stack.
It deploys to GitHub Pages.

## Before you deploy: set the repo URL

Edit **`src/config.ts`**:

- `REPO_URL`: replace `OWNER` with your GitHub user or organisation. The
  Download button (GitHub Releases), the GitHub links, the `git clone` command
  and the Open Graph URLs are all derived from it.
- `BASE_PATH`: the Pages subpath, `"/freyr/"` by default (the repo name).
  Use `"/"` for a custom domain or a `OWNER.github.io` repo. If you use a
  custom domain, also set `SITE_URL`.

You can also override the base path at build time with `BASE_PATH=/x/ bun run build`.

## Build-time data

`build.ts` injects two values, so neither is ever hard-coded:

- **Version badge**: `[workspace.package] version` from the repo-root `Cargo.toml`
  (shown as `v0.2.0` in the hero, linking to `REPO_URL/releases/latest`).
- **GitHub stars**: `stargazers_count` from `api.github.com/repos/<owner>/<repo>`
  (uses `GITHUB_TOKEN` when set, as in CI). The browser refreshes it at most once
  an hour per session (sessionStorage cache). While `REPO_URL` still says `OWNER`,
  or if the request fails, the card shows "Star on GitHub" without a number.

In `bun run dev` neither is injected: the badge shows a dot instead of a version.

## Develop

Requires [Bun](https://bun.sh) 1.5 or newer.

```sh
bun install
bun run dev        # bun ./index.html, with HMR and React Fast Refresh
```

`bunfig.toml` registers the Tailwind plugin for the dev server. The dev server
serves from `/` and does not serve `public/`; those files are copied at build time.

## Build and preview

```sh
bun run build      # tsc type check, then build.ts -> dist/
bun run preview    # serves dist/ at http://localhost:4173/freyr/
```

`build.ts` calls `Bun.build` on `index.html` with the Tailwind plugin, minifies,
sets `publicPath` to `BASE_PATH`, fills in absolute Open Graph URLs, copies
`public/` (`.nojekyll`, `404.html`, `og-image.png`) into `dist/`, and prints a size
report.

## Deploy

`.github/workflows/pages.yml` at the repo root builds `site/` with Bun and
deploys `site/dist` with `actions/upload-pages-artifact` + `actions/deploy-pages`.
It runs on pushes to `main` that touch `site/**`, and on manual dispatch.
One-time setup: **Settings → Pages → Source: GitHub Actions**.

## Layout

```
index.html            entry point: meta and OG tags, CSS link, main.tsx
build.ts, preview.ts  production build and local preview (Bun APIs)
bunfig.toml           Tailwind plugin for the dev server
public/               copied verbatim into dist/
src/config.ts         REPO_URL, BASE_PATH, SITE_URL
src/sections/         page sections
src/components/       React Bits components, Background, StagePreview (3D
                      screenshot), StarsCard, shared bits
src/assets/           screenshots and favicon (hashed by the bundler)
```

## React Bits

`Aurora` (full-page background), `BlurText`, `ShinyText` and `SpotlightCard` in `src/components/` come
from [React Bits](https://reactbits.dev), added with
`bunx shadcn@latest add @react-bits/<Name>-TS-TW` (see `components.json`).
They're licensed under **MIT + Commons Clause** (see
`src/components/LICENSE-react-bits.md`): you can use them as part of a website,
but you may not sell or redistribute the components themselves.

## Screenshots

`src/assets/app-dark.webp` and `app-light.webp` are WebP (q85) copies of
`docs/screenshots/app-{dark,light}.png`: the current app with fictional
example.com sample data. Replace them when the UI changes; keep them 1280×800
or update the `width`/`height` in `src/sections/Hero.tsx`.
`public/og-image.png` (1200×630) is the social preview card, made from the dark shot.
