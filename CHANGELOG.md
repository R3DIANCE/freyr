# Changelog

## [Unreleased]

## [0.3.6] - 2026-12-21

- **Google sign-in works again**: official builds use Freyr's new Google client. The previous one was removed, so signing in with Google failed with "The OAuth client was deleted".
- **One-click Google sign-in**: official builds can have Freyr's Google client built in, so choosing Gmail opens Google's sign-in page straight away, with no Google Cloud project to create. Builds from source still use your own client.

## [0.3.5] - 2026-12-21

- **Redesigned Settings**: tabs for General, Notifications, Privacy, Extensions, Updates and About, and a search box that finds any setting as you type (also by related words, like "startup" or "telemetry"), with match counts on each tab. The search is ready to type into when Settings opens; Esc clears it, then closes Settings.
- **Visible scrollbar** in Settings when its content doesn't fit. Drag it, or click the track to jump a page. "Where Freyr connects" now has its own row under Privacy.

## [0.3.4] - 2026-12-21

- **Typing fixes**: Ctrl+Backspace and Ctrl+Delete delete a whole word (Option on macOS, and Cmd+Backspace deletes to the start of the line), and Shift+Enter starts a new line in replies. Shift+Backspace, Ctrl+Insert and Shift+Delete work as on Windows.
- **Undo and redo** in every text field: Ctrl+Z, and Ctrl+Shift+Z or Ctrl+Y (Cmd on macOS). Typing undoes a word at a time.
- **Other mail server needs only your address and password**: Freyr finds the IMAP and SMTP servers itself (your domain's autoconfig, Thunderbird's provider database, DNS SRV records) and asks for them only if nothing is found. Custom domains hosted by Google Workspace or Microsoft 365 are recognised and sent to Google or Microsoft sign-in instead.
- **Faster sign-in**: once Google or Microsoft sign-in is set up, choosing Gmail or Outlook opens the browser straight away, and so do importing a Google client file and saving a Microsoft client ID. **Reopen browser** starts again if the window didn't open, and **Sign in again** skips Google's account chooser.

## [0.3.3] - 2026-12-20

- **Extensions marketplace**: search, category filters, and sorting by Popular, Newest, Most liked or A–Z. Cards show likes, comments, the date added, and *New* and *Popular* badges. **Like on GitHub** opens the extension's issue, where a 👍 or ❤️ counts as a like; counts update hourly.
- **Collapsible sidebar**: the panel button next to Compose (or Ctrl/Cmd+B) collapses the sidebar to an icon rail with an animated transition. Freyr remembers the choice. Opening a message in the browser is still on the o key.
- Bigger icons (18 px), redesigned tooltips with key chips, and one spacing scale so icons and text line up across the sidebar, list, title bar and status bar.

## [0.3.2] - 2026-12-20

- **App icon**: the Freyr logo is now embedded in the Windows app, so it shows in the taskbar, the window and Explorer. The tray icon uses the same design.
- **Anonymous user count**: at most once an hour Freyr downloads a 1-byte file from GitHub so the website can show how many people use it. It sends no identifiers or data, it's Freyr's only telemetry, and you can turn it off in Settings → Privacy.
- About in Settings lists every place Freyr connects to.
- **Resizable panes**: drag the edge of the sidebar or the message list to resize it. Freyr remembers the widths, and double-clicking an edge restores the default.
- **Selectable mail**: select message text with the mouse (double-click selects a word, triple-click a paragraph, Shift+click extends) and copy with Ctrl/Cmd+C. Ctrl/Cmd+A selects the whole message.
- **Links** in messages are detected and clickable (web addresses, www. links and email addresses).
- **Images**: attached and inline images show in the message. Remote images stay blocked until you click **Show images**, because loading them tells the sender you opened the message.
- **Right-to-left text**: Hebrew and Arabic paragraphs are right-aligned, and their punctuation sits on the correct side.
- Simpler account switcher menu.

## [0.3.1] - 2026-12-20

### Extensions marketplace
- New **Extensions** panel (blocks icon in the sidebar, or Ctrl/Cmd+Shift+X) with free add-ons you install with one click.
- The catalog updates live from GitHub. An extension that needs a newer Freyr shows **Update to get it**.

### Privacy Blur (first extension)
- Covers the message list and reading pane until you **press and hold** on it. The hold time defaults to 1.25 s and can be changed.
- Covers itself again when Freyr loses focus or goes to the tray, or when you click the eye in the sidebar.
- Hides the subject from the title bar and keeps senders and subjects out of notifications.

### In-app updates
- Freyr checks for new releases and installs them in the background, with no installer and no admin rights.
- Every update is checked against an Ed25519 signature before it replaces the app.
- The new version takes over by itself the next time Freyr sits in the tray, or right away with **Restart now**.
- New **Updates** section in Settings: install automatically, check now, see download progress.

### What's new panel
- Release notes from GitHub, next to the version number in the sidebar. A dot appears when an update is available.

### Single instance
- Launching Freyr while it is already running brings the open window to the front instead of starting a second copy.

## [0.3.0] - 2026-12-20

- First public release: native multi-account mail client built with GPUI.
- Gmail (OAuth or app password), Outlook / Microsoft 365, iCloud, Yahoo, Fastmail, Zoho, GMX, Yandex, Proton Bridge and any IMAP/SMTP server.
- Tray icon with unread badge, close to tray, open at login.
- Desktop notifications and sounds, light and dark themes.
