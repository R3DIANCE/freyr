# Freyr

[![CI](https://github.com/R3DIANCE/freyr/actions/workflows/ci.yml/badge.svg)](https://github.com/R3DIANCE/freyr/actions/workflows/ci.yml)
[Website](https://r3diance.github.io/freyr/) · [Download](https://github.com/R3DIANCE/freyr/releases/latest)

A native, multi-account mail client built with [GPUI](https://crates.io/crates/gpui),
styled after Delta (IBM Plex Sans, Delta's light/dark palettes, Lucide icons).
It updates itself with signed releases, has a marketplace of free extensions, and does
**no tracking**.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="site/src/assets/app-light.webp">
  <img alt="Freyr showing a message with a link, an attached photo and a right-to-left paragraph (sample data)" src="site/src/assets/app-dark.webp" width="100%">
</picture>

<sub>Screenshot of the current version with sample data. The website uses the same images; regenerate both with <code>bun scripts/screenshots.ts</code> (Windows).</sub>

## Install

Download the archive for your platform from
[Releases](https://github.com/R3DIANCE/freyr/releases/latest), unpack it and run `freyr`
(`freyr.exe` on Windows). No installer and no admin rights are needed; from then on Freyr
keeps itself up to date. Launching it again while it runs brings the open window forward.

The binaries are not code-signed with an OS certificate yet, so Windows SmartScreen or
macOS Gatekeeper may ask you to confirm the first launch (macOS: right-click → Open).

## Telemetry

Freyr has no analytics, no crash reporting, no tracking, no profiles and no Freyr account.
It connects to exactly these places:

| Where | Why |
|---|---|
| **Your mail providers** | Sign-in (Google, Microsoft), sync, send and search your own mail |
| **GitHub** | Update checks, release notes, the extension catalog, signed update downloads, and the anonymous user count below |
| **Server lookup** (only when you add an "Other mail server" account without typing its servers) | Your domain's own autoconfig file, Thunderbird's provider database (autoconfig.thunderbird.net) and DNS. DNS uses your system's resolver, or Cloudflare's encrypted DNS when that can't be reached. Only the domain is looked up; your password is never sent here |

**The only telemetry is an anonymous user count.** At most once per clock hour, a running
copy downloads a 1-byte file (`heartbeat`) from the hidden `stats` pre-release. It sends
no identifiers, settings or mail data; GitHub just counts the download, and GitHub sees
your IP address, as it does for the update check. An hourly workflow
([`stats.yml`](.github/workflows/stats.yml)) turns the public counter into
`stats.json` on the [`stats`](https://github.com/R3DIANCE/freyr/tree/stats) branch, which
the [website](https://r3diance.github.io/freyr/#privacy) shows as "people using Freyr in the
last hour", next to total downloads.

- Turn it off in **Settings → Privacy → Count me in the public user count**.
- It's only compiled into release builds: `cargo run`, debug, demo and test builds never
  send it, so working on Freyr doesn't inflate the count. Your own release builds count
  like any other copy.
- The number is an estimate, not proof. Because the counter is a public file, anyone could
  inflate it by downloading the file repeatedly, and no client-side check can stop that in
  open-source software. The workflow therefore caps each hour: never more than the number of
  installs (archive downloads), and at most twice the previous hour plus 20. The uncapped
  value is kept in `stats.json` as `raw`.
- Code: [`crates/app/src/stats.rs`](crates/app/src/stats.rs).

## Providers

| Provider | Sign-in | Sync |
|---|---|---|
| Gmail | Google sign-in **or** an app password | Gmail API + History API / IMAP |
| Outlook.com, Hotmail, Microsoft 365 | Microsoft sign-in | Microsoft Graph delta queries |
| iCloud, Yahoo, AOL, Fastmail, Zoho, GMX, mail.com, Yandex | App password | IMAP + SMTP, presets built in |
| Proton Mail | Proton Mail Bridge | IMAP + SMTP on localhost |
| Any other server | Password | IMAP + SMTP, servers found automatically (or entered by hand) |

Official releases have Freyr's Google and Microsoft clients built in, so both sign-ins are
one click in the browser. For any other address you type only the address and password:
Freyr looks up the servers, and custom domains hosted on Google Workspace or Microsoft 365
go to the matching sign-in. Setup can be skipped on first launch and done later from the
account menu.

## Features

- Multiple accounts from any mix of providers, switchable from the sidebar (`Ctrl+Tab`)
- **Automatic setup:** Google and Microsoft sign in through the browser with nothing to
  configure; any other address needs only the address and password, and the IMAP/SMTP
  servers are found through the domain's autoconfig, Thunderbird's provider database and
  DNS SRV records ([io-pim-discovery](https://github.com/pimalaya/io-pim-discovery))
- Inbox, Starred, Sent, Drafts, All Mail, Spam, Trash and your labels or folders
- Server-side search (press Enter) plus instant local filtering
- Incremental sync every 60 s through each provider's native mechanism (Gmail History,
  Graph delta, IMAP CONDSTORE); a full resync when the cursor expires
- Metadata fetched in parallel; message bodies downloaded only when opened, with a small cache
- Star, read/unread, archive, move to inbox, report spam, trash/restore, all applied
  immediately and rolled back if the server refuses
- Reading pane with selectable text (drag, double/triple-click, Shift+click, `Ctrl+C`,
  `Ctrl+A`), clickable links, attached and inline images, remote images blocked until you
  click *Show images*, and right-aligned Hebrew/Arabic paragraphs
- Resizable sidebar and message list: drag their edges, double-click to reset
- Compose, reply, reply all, forward; drafts are saved to the server when you close the editor
- System tray (Windows, macOS) with an unread badge: close to tray, click to show or hide,
  menu for compose, check mail, settings and quit; optional start at login
- Desktop notifications for new mail (sender and subject, or a count only) and a choice
  of system sounds
- Settings (`Ctrl+,`) in tabs (General, Notifications, Privacy, Extensions, Updates, About)
  with a quick search across every setting (it's focused when Settings opens; `Esc`
  clears it, then closes), and a scrollbar whenever the content doesn't fit
- **In-app updates:** new releases install in the background, signature-checked, with no
  installer; the new version takes over silently while Freyr is in the tray (or via *Restart now*)
- **What's new** panel with live release notes, next to the version in the sidebar
- **Extensions marketplace** (`Ctrl+Shift+X`), free add-ons, catalog in [`extensions/`](extensions/):
  - **Privacy Blur**: mail stays covered until you press and hold for a configurable time
    (1.25 s by default); covers itself again when Freyr loses focus
- One instance at a time: launching Freyr again brings the running window to the front
- Keyboard first: `j/k` move, `s` star, `u` read, `e` archive, `#` trash, `r` reply,
  `a` reply all, `f` forward, `c` compose, `/` search, `t` theme, `o` open in the web client;
  `Ctrl+,` settings, `Ctrl+Shift+X` extensions (`Cmd` on macOS)
- Text fields edit like the rest of your system: `Ctrl+Backspace` / `Ctrl+Delete` delete a
  word (`Option` on macOS, plus `Cmd+Backspace` for the whole line), `Ctrl+Z` / `Ctrl+Shift+Z`
  (or `Ctrl+Y`) undo and redo, `Ctrl+←/→` jump by
  word, `Shift+Enter` starts a new line, `Ctrl+Enter` sends. Every shortcut is covered by
  tests in [`crates/app/src/hotkeys.rs`](crates/app/src/hotkeys.rs)

## Updates

Freyr checks GitHub Releases shortly after launch and every 6 hours. When a newer version
exists it downloads the binary for your platform in the background, verifies its Ed25519
signature against the public key compiled into the app, and swaps the executable in place.
The running app keeps working; the new version takes over silently the next time Freyr is
hidden in the tray, or immediately with **Restart now** (sidebar, Settings, or *What's new*).

- **Settings → Updates:** turn automatic installs off, check now, install manually.
- **What's new** (sparkles icon next to the version): release notes for every version,
  read live from GitHub; a dot marks an available update.
- Release notes come from [`CHANGELOG.md`](CHANGELOG.md).

## Extensions

The **Extensions** marketplace (blocks icon in the sidebar, or `Ctrl+Shift+X`) lists free
add-ons. Extensions are native code that ships inside Freyr: installing one is instant,
works offline and never runs anything downloaded. The catalog itself is live, read from
[`extensions/registry.json`](extensions/registry.json); an extension that needs a newer
Freyr shows **Update to get it** and arrives with the signed update.

| Extension | What it does |
|---|---|
| **Privacy Blur** | Covers the message list and reading pane until you press and hold on it (1.25 s by default, adjustable from 0.25 s to 10 s). It covers itself again when Freyr loses focus or goes to the tray, or from the eye icon in the sidebar, and keeps subjects out of the title bar and notifications. |

To write one, see [`extensions/README.md`](extensions/README.md).

## Security

- **OAuth 2.0 for installed apps** (Google, Microsoft), with PKCE (S256), a random `state`
  checked in constant time, and a loopback redirect with a random port and a 5-minute timeout.
- **Least privilege:** Gmail uses only `gmail.modify` (no permanent deletion); Microsoft
  uses `Mail.ReadWrite`, `Mail.Send`, `User.Read` and `offline_access`.
- **Secrets stay in the OS keychain** (Windows Credential Manager, macOS Keychain,
  Secret Service): refresh tokens and app passwords are never written to disk by the app.
  Microsoft's rotating refresh tokens are written back to the keychain as they change.
- **TLS everywhere:** rustls with the OS and Mozilla roots, host names always verified.
  STARTTLS upgrades or fails, never falls back to plaintext. Self-signed certificates are
  accepted only for loopback IPs (Proton Bridge).
- **Remote content blocked:** bodies are shown as text (HTML converted), so tracking
  pixels and remote images never load on their own. *Show images* fetches a message's
  remote images over HTTPS only, with a generic user agent and a size limit. Bidi overrides and
  zero-width characters are stripped from everything displayed.
- **Hardened I/O:** bounded timeouts and response sizes, retries with backoff that honour
  `Retry-After`, ids validated before use, IMAP arguments quoted with CR/LF/NUL rejected,
  headers encoded by `mail-builder` so they cannot be injected.
- **Signed updates:** each release binary carries an Ed25519 signature made in CI from a
  key that exists only as an Actions secret; the app verifies it against its built-in
  public key before swapping the executable, and downloads are HTTPS-only and size-capped.
- **Single-instance handshake** over loopback with a random per-run token.
- Password fields are masked and never exposed to the IME or accessibility layer.
- `accounts.json` / `settings.json` hold no secrets, are written atomically, and are
  user-only on Unix.

## Setting up providers

Everything below is also walked through, with links, inside the app.

### Any other address

Choose **Other mail server**, enter your address and password, and press **Connect**.
Freyr looks up the servers in this order: its built-in presets, your domain's own
autoconfig file, Thunderbird's provider database (ISPDB), PACC and DNS SRV records. Only
encrypted servers are used, and a server named only by plain DNS must sit inside your own
domain. If nothing is found within 8 seconds, the server fields open so you can type them.

### App-password providers (quickest)

Turn on two-step verification for your account, create an app password (the app links to
the right page for each provider), then enter your address and that password in Freyr.
Zoho, GMX, mail.com and Yandex also need IMAP switched on in their web settings.

### Gmail with Google sign-in

Official releases have Freyr's Google client built in: choose **Gmail**, pick your account
in the browser window that opens, and allow access. There is nothing to set up.

Builds from source have no client built in, so they need your own:

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and
   **enable the Gmail API**.
2. Configure the **OAuth consent screen**: External, add yourself (and anyone else who
   will use the app) as a **test user**.
3. **Clients → Create client → Desktop app**, then download the JSON.
4. Import it from the setup screen, or copy it into the config folder as `client_secret*.json`.
   Alternatively set `FREYR_CLIENT_ID` / `FREYR_CLIENT_SECRET` at runtime or build time.

While your consent screen is in **Testing**, Google expires refresh tokens after 7 days.

Maintainers: release builds take the client from the repository secrets `FREYR_CLIENT_ID`
and `FREYR_CLIENT_SECRET` (and `FREYR_MS_CLIENT_ID` for Microsoft). Use a **Desktop app**
client on a consent screen that is **In production**, with the Gmail API enabled and the
`gmail.modify` scope.

### Outlook / Microsoft 365

Official releases have Freyr's Microsoft app built in: choose **Outlook**, sign in, and
allow access. Builds from source need their own app registration:

1. In the [Entra admin center](https://entra.microsoft.com/), go to App registrations →
   New registration. Account types: **any organizational directory and personal Microsoft accounts**.
2. Redirect URI: **Public client/native (mobile & desktop)**, `http://localhost/callback`.
3. Authentication: **Allow public client flows: Yes**. Don't create a client secret.
4. API permissions (Microsoft Graph, delegated): `Mail.ReadWrite`, `Mail.Send`, `User.Read`,
   `offline_access`.
5. Paste the **Application (client) ID** into Freyr, or save it as `microsoft_client_id.txt`
   in the config folder, or set `FREYR_MS_CLIENT_ID`.

Config folder: `%APPDATA%\Freyr\` (Windows), `~/Library/Application Support/Freyr/` (macOS),
`~/.config/Freyr/` (Linux).

## Building

```sh
cargo build --release          # fast incremental release build (deps cached)
cargo build --profile dist     # shipping build: thin LTO, stripped, panic=abort
cargo test --workspace
```

On Windows you need the MSVC build tools.

## Releasing

1. Bump `version` in the root `Cargo.toml` and add a section to `CHANGELOG.md`.
2. If the UI changed, run `bun scripts/screenshots.ts` (Windows) to refresh the README and
   website screenshots from the sample-data build.
3. Push a tag `vX.Y.Z` matching that version.

The [release workflow](.github/workflows/release.yml) builds Windows, macOS (Apple silicon
and Intel) and Linux, signs each bare binary with the `UPDATE_SIGNING_KEY` Actions secret
(an Ed25519 PEM key whose public half is `PUBLIC_KEY` in `crates/app/src/update.rs`; the job
refuses to run if they differ), and publishes the archives, the signed binaries for the
updater, `SHA256SUMS.txt` and the changelog section as release notes.

## Layout

```
crates/
  mail-core/       domain model and the MailBackend trait every provider implements
  mail-mime/       MIME parsing and building, shared by all providers
  mail-gmail/      Gmail API: OAuth (PKCE + loopback), REST client, history sync
  mail-microsoft/  Microsoft Graph: OAuth public client, delta sync, folder↔label mapping
  mail-imap/       IMAP + SMTP over rustls, provider presets, CONDSTORE sync
  mail-store/      config files (atomic JSON) and OS keychain secrets
  app/             GPUI app
    src/providers.rs     provider registry: restore and sign-in, behind dyn MailBackend
    src/mail.rs          state + background sync + optimistic actions
    src/workspace.rs     root view, actions and key bindings
    src/update.rs        GitHub Releases client, signature check, in-place swap
    src/updater.rs       update state machine (check, download, ready, relaunch)
    src/instance.rs      single instance: lock file + loopback handshake
    src/extensions/      extension registry, live catalog, Privacy Blur
    src/desktop/         tray, notifications, sounds, login item, window helpers
    src/components/      sidebar, titlebar, message_list, reader, status_bar, composer,
                         text_input, setup (provider picker, forms), welcome (Google guide),
                         settings, changelog (What's new), extensions (marketplace)
extensions/        live extension catalog (registry.json)
site/              landing page (React + React Bits, built with Bun) for GitHub Pages
```

## Licenses

Apache-2.0. IBM Plex Sans: SIL OFL 1.1. Lucide icons: ISC. Provider logos: SVG Logos and
Simple Icons (CC0), theSVG (MIT), selfh.st/icons (CC BY 4.0, Fastmail logo).
Freyr is not affiliated with Google, Microsoft, Apple or any other provider; all product
names and logos are trademarks of their respective owners, used only to identify services.
