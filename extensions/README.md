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

To add an extension: implement it under `crates/app/src/extensions/`, add it
to `BUILTIN` in `extensions/mod.rs`, and list it here.
