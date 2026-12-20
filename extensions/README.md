# Freyr extensions

`registry.json` is the live catalog shown in Freyr's **Extensions** marketplace
(sidebar → blocks icon, or Ctrl/Cmd+Shift+X). Every extension is free.

Extensions are native code that ships inside Freyr, so installing one is
instant and nothing downloaded is ever executed. Listing an extension here
announces it right away:

- included in the user's build → **Install**
- `min_version` newer than the user's build → **Update to get it** (the signed
  auto-updater delivers it)

Fields: `id` (lowercase letters, digits, `-`), `name`, `tagline`,
`description`, `author`, `category`, `icon` (a Freyr icon name such as
`eye-off`, `bell`, `tag`), `min_version`.

Optional: `added` (`YYYY-MM-DD`, for **Newest** and the *New* badge during the
first 30 days) and `issue`, the number of a GitHub issue labelled `extension`
that acts as the extension's page.

## Likes and popularity

People like an extension by reacting to its issue with 👍 or ❤️ (the app's
**Like on GitHub** button opens it) and give feedback in its comments. Every
hour [`stats.yml`](../.github/workflows/stats.yml) reads those counts and adds
them to `stats.json` on the `stats` branch:

- **likes**: 👍 + ❤️
- **reactions**: all reactions except 👎 and 😕
- **comments**

The marketplace sorts by **Popular** (reactions + 2 × comments), **Newest**,
**Most liked** or **A–Z**, and filters by category and search text. Freyr
never signs in to GitHub; it only reads the published counts.

To add an extension: implement it under `crates/app/src/extensions/`, add it
to `BUILTIN` in `extensions/mod.rs`, and list it here.
