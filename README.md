# Freyr

[![CI](https://github.com/R3DIANCE/freyr/actions/workflows/ci.yml/badge.svg)](https://github.com/R3DIANCE/freyr/actions/workflows/ci.yml)
[Website](https://r3diance.github.io/freyr/) · [Download](https://github.com/R3DIANCE/freyr/releases/latest)

A native, multi-account mail client built with [GPUI](https://crates.io/crates/gpui),
styled after Delta (IBM Plex Sans, Delta's light/dark palettes, Lucide icons).

## Providers

| Provider | Sign-in | Sync |
|---|---|---|
| Gmail | Google sign-in (your own OAuth client) **or** an app password | Gmail API + History API / IMAP |
| Outlook.com, Hotmail, Microsoft 365 | Microsoft sign-in (your own Entra app registration) | Microsoft Graph delta queries |
| iCloud, Yahoo, AOL, Fastmail, Zoho, GMX, mail.com, Yandex | App password | IMAP + SMTP, presets built in |
| Proton Mail | Proton Mail Bridge | IMAP + SMTP on localhost |
| Any other server | Password | IMAP + SMTP, manual server settings |

Setup can be skipped on first launch and done later from the account menu.

## Features

- Multiple accounts from any mix of providers, switchable from the sidebar (`Ctrl+Tab`)
- Inbox, Starred, Sent, Drafts, All Mail, Spam, Trash and your labels or folders
- Server-side search (press Enter) plus instant local filtering
- Incremental sync every 60 s through each provider's native mechanism (Gmail History,
  Graph delta, IMAP CONDSTORE); a full resync when the cursor expires
- Metadata fetched in parallel; message bodies downloaded only when opened, with a small cache
- Star, read/unread, archive, move to inbox, report spam, trash/restore, all applied
  immediately and rolled back if the server refuses
- Compose, reply, reply all, forward; drafts are saved to the server when you close the editor
- System tray (Windows, macOS) with an unread badge: close to tray, click to show or hide,
  menu for compose, check mail, settings and quit; optional start at login
- Desktop notifications for new mail (sender and subject, or a count only) and a choice
  of system sounds
- Settings panel (`Ctrl+,`): theme, tray, login item, notifications, sounds, updates
- **In-app updates:** new releases install in the background, signature-checked, with no
  installer; the new version takes over silently while Freyr is in the tray (or via *Restart now*)
- **What's new** panel with live release notes, next to the version in the sidebar
- **Extensions marketplace** (`Ctrl+Shift+X`), free add-ons, catalog in [`extensions/`](extensions/):
  - **Privacy Blur**: mail stays covered until you press and hold for a configurable time
    (1.25 s by default); covers itself again when Freyr loses focus
- One instance at a time: launching Freyr again brings the running window to the front
- Keyboard first: `j/k` move, `s` star, `u` read, `e` archive, `#` trash, `r` reply,
  `a` reply all, `f` forward, `c` compose, `/` search, `t` theme, `o` open in the web client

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
- **No remote content:** bodies are shown as plain text (HTML converted), so tracking
  pixels and remote images never load. Bidi overrides and zero-width characters are
  stripped from everything displayed.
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

### App-password providers (quickest)

Turn on two-step verification for your account, create an app password (the app links to
the right page for each provider), then enter your address and that password in Freyr.
Zoho, GMX, mail.com and Yandex also need IMAP switched on in their web settings.

### Gmail with Google sign-in

Google requires every client to use its own OAuth client:

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and
   **enable the Gmail API**.
2. Configure the **OAuth consent screen**: External, add yourself (and anyone else who
   will use the app) as a **test user**.
3. **Clients → Create client → Desktop app**, then download the JSON.
4. Import it from the setup screen, or copy it into the config folder as `client_secret*.json`.
   Alternatively set `FREYR_CLIENT_ID` / `FREYR_CLIENT_SECRET` at runtime or build time.

While the consent screen is in **Testing**, Google expires refresh tokens after 7 days.

### Outlook / Microsoft 365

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
    src/components/      sidebar, titlebar, message_list, reader, status_bar, composer,
                         text_input, setup (provider picker, forms), welcome (Google guide)
site/              landing page (React + React Bits, built with Bun) for GitHub Pages
```

## Licenses

Apache-2.0. IBM Plex Sans: SIL OFL 1.1. Lucide icons: ISC. Provider logos: SVG Logos and
Simple Icons (CC0), theSVG (MIT), selfh.st/icons (CC BY 4.0, Fastmail logo).
Freyr is not affiliated with Google, Microsoft, Apple or any other provider; all product
names and logos are trademarks of their respective owners, used only to identify services.
