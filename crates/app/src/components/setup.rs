//! Account setup: the provider picker, the Microsoft app-registration guide, the
//! IMAP/SMTP form with provider presets, and the shared "sign in in your browser"
//! card. Google's illustrated guide lives in `welcome.rs`.

use gpui::{
    div, img, prelude::*, px, rgb, AnyElement, ClickEvent, Context, Entity, FontWeight, ObjectFit, SharedString,
    Window,
};
use mail_core::{Endpoint, ProviderKind, Security, ServerSettings};
use mail_imap::presets::{self, Preset};

use crate::{
    components::{
        text_input::TextInput,
        ui::{button, icon_button},
    },
    icons::{self, icon},
    mail::{Mail, SignIn, StatusKind},
    theme,
    workspace::Workspace,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SetupPage {
    Pick,
    Google,
    Microsoft,
    Imap,
}

pub struct SetupState {
    pub page: SetupPage,
    /// Shown over a workspace that already has accounts ("Add account").
    pub open: bool,
    pub preset: &'static Preset,
    pub email: Entity<TextInput>,
    pub password: Entity<TextInput>,
    pub username: Entity<TextInput>,
    pub imap_host: Entity<TextInput>,
    pub imap_port: Entity<TextInput>,
    pub smtp_host: Entity<TextInput>,
    pub smtp_port: Entity<TextInput>,
    pub imap_security: Security,
    pub smtp_security: Security,
    pub ms_client_id: Entity<TextInput>,
    pub advanced: bool,
    pub connecting: bool,
    /// Looking up the servers for "Other mail server" (part of `connecting`).
    pub discovering: bool,
    pub error: Option<String>,
}

impl SetupState {
    pub fn new(cx: &mut Context<Workspace>) -> Self {
        let input = |cx: &mut Context<Workspace>, hint: &'static str| cx.new(|cx| TextInput::new(hint, false, cx));
        let preset = presets::by_id(presets::CUSTOM_ID).unwrap_or(&presets::all()[0]);
        Self {
            page: SetupPage::Pick,
            open: false,
            preset,
            email: input(cx, "you@example.com"),
            password: cx.new(|cx| TextInput::new("App password", false, cx).masked()),
            username: input(cx, "Same as email"),
            imap_host: input(cx, "imap.example.com"),
            imap_port: input(cx, "993"),
            smtp_host: input(cx, "smtp.example.com"),
            smtp_port: input(cx, "587"),
            imap_security: Security::Tls,
            smtp_security: Security::StartTls,
            ms_client_id: input(cx, "00000000-0000-0000-0000-000000000000"),
            advanced: false,
            connecting: false,
            discovering: false,
            error: None,
        }
    }

    /// Fills the server fields from a preset.
    pub fn use_preset(&mut self, preset: &'static Preset, cx: &mut Context<Workspace>) {
        self.preset = preset;
        // Hidden even for "Other mail server": Connect finds the servers.
        self.advanced = false;
        self.error = None;
        let set = |e: &Entity<TextInput>, v: String, cx: &mut Context<Workspace>| e.update(cx, |i, cx| i.set_text(v, cx));
        let port = |p: u16| if p == 0 { String::new() } else { p.to_string() };
        set(&self.imap_host, preset.imap.host.to_string(), cx);
        set(&self.imap_port, port(preset.imap.port), cx);
        set(&self.smtp_host, preset.smtp.host.to_string(), cx);
        set(&self.smtp_port, port(preset.smtp.port), cx);
        self.imap_security = preset.imap.security;
        self.smtp_security = preset.smtp.security;
    }

    /// Reads the form into server settings; errors are phrased for the form.
    pub fn settings(&self, cx: &Context<Workspace>) -> Result<(ServerSettings, String, String), String> {
        let text = |e: &Entity<TextInput>| e.read(cx).text().trim().to_string();
        let email = text(&self.email);
        if !mail_core::is_valid_address(&email) {
            return Err("Enter your full email address".into());
        }
        if let Some(msg) = presets::oauth_only(&email) {
            return Err(msg.to_string());
        }
        let password = self.password.read(cx).text().to_string();
        if password.is_empty() {
            return Err("Enter your app password".into());
        }
        let port = |e: &Entity<TextInput>, what: &str| {
            text(e).parse::<u16>().map_err(|_| format!("{what} port must be a number"))
        };
        let username = Some(text(&self.username)).filter(|u| !u.is_empty()).unwrap_or_else(|| email.clone());
        let settings = ServerSettings {
            imap: Endpoint {
                host: text(&self.imap_host),
                port: port(&self.imap_port, "IMAP")?,
                security: self.imap_security,
            },
            smtp: Endpoint {
                host: text(&self.smtp_host),
                port: port(&self.smtp_port, "SMTP")?,
                security: self.smtp_security,
            },
            username,
        };
        mail_imap::validate_settings(&settings).map_err(|e| e.to_string())?;
        Ok((settings, email, password))
    }

    /// "Other mail server" with no servers typed in: Connect looks them up first.
    pub fn needs_discovery(&self, cx: &Context<Workspace>) -> bool {
        let empty = |e: &Entity<TextInput>| e.read(cx).text().trim().is_empty();
        self.preset.is_custom() && empty(&self.imap_host) && empty(&self.smtp_host)
    }

    /// Fills the server fields with discovered settings.
    pub fn use_servers(&mut self, s: &ServerSettings, email: &str, cx: &mut Context<Workspace>) {
        let set = |e: &Entity<TextInput>, v: String, cx: &mut Context<Workspace>| e.update(cx, |i, cx| i.set_text(v, cx));
        set(&self.imap_host, s.imap.host.clone(), cx);
        set(&self.imap_port, s.imap.port.to_string(), cx);
        set(&self.smtp_host, s.smtp.host.clone(), cx);
        set(&self.smtp_port, s.smtp.port.to_string(), cx);
        set(&self.username, if s.username == email { String::new() } else { s.username.clone() }, cx);
        self.imap_security = s.imap.security;
        self.smtp_security = s.smtp.security;
    }

    pub fn reset(&mut self, cx: &mut Context<Workspace>) {
        self.page = SetupPage::Pick;
        self.open = false;
        self.connecting = false;
        self.discovering = false;
        self.error = None;
        self.password.update(cx, |p, cx| p.set_text("", cx));
    }
}

// ------------------------------------------------------------------ pieces

pub fn card() -> gpui::Div {
    div()
        .w(px(860.))
        .max_w_full()
        .p_6()
        .rounded_lg()
        .bg(rgb(theme::elevated()))
        .border_1()
        .border_color(rgb(theme::border()))
        .flex()
        .flex_col()
        .gap_5()
}

/// A provider's logo on a light rounded tile (logos are drawn for light
/// backgrounds); the generic server icon when there is none.
fn logo(id: &str, size: f32) -> gpui::Div {
    let tile = div().size(px(size)).flex_none().rounded_md().flex().items_center().justify_center();
    match icons::provider_logo(id) {
        Some(path) => tile.bg(rgb(0xffffff)).border_1().border_color(rgb(theme::border())).child(
            img(path)
                .size(px(size * 0.68))
                .object_fit(ObjectFit::Contain),
        ),
        None => tile.bg(rgb(theme::selected())).child(icon(icons::SERVER, size * 0.5, theme::muted())),
    }
}


pub fn back_link(id: &'static str, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(rgb(theme::muted()))
        .hover(|d| d.text_color(rgb(theme::text())))
        .child(icon(icons::BACK, 13., theme::muted()))
        .child("All providers")
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.setup.page = SetupPage::Pick;
            this.setup.error = None;
            cx.notify();
        }))
}

fn field(label: &'static str, input: &Entity<TextInput>, window: &Window, cx: &Context<Workspace>) -> gpui::Div {
    let focused = input.read(cx).is_focused(window);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w(px(0.))
        .child(div().text_size(px(11.)).text_color(rgb(theme::muted())).child(label))
        .child(
            div()
                .h(px(30.))
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .bg(rgb(theme::card()))
                .border_1()
                .border_color(rgb(if focused { theme::accent() } else { theme::border_strong() }))
                .child(input.clone()),
        )
}

fn security_toggle(
    id: &'static str,
    value: Security,
    set: fn(&mut SetupState, Security),
    cx: &Context<Workspace>,
) -> impl IntoElement {
    let option = |ix: usize, label: &'static str, sec: Security| {
        let on = value == sec;
        div()
            .id((id, ix))
            .px_2()
            .h(px(30.))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(12.))
            .when(on, |d| d.bg(rgb(theme::selected())).text_color(rgb(theme::text())))
            .when(!on, |d| d.text_color(rgb(theme::muted())).hover(|d| d.bg(rgb(theme::hover()))))
            .child(label)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                set(&mut this.setup, sec);
                cx.notify();
            }))
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(11.)).text_color(rgb(theme::muted())).child("Security"))
        .child(
            div()
                .flex()
                .rounded_sm()
                .overflow_hidden()
                .border_1()
                .border_color(rgb(theme::border_strong()))
                .child(option(0, "SSL/TLS", Security::Tls))
                .child(option(1, "STARTTLS", Security::StartTls)),
        )
}

fn notes(lines: &[&'static str]) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(rgb(theme::card()))
        .border_1()
        .border_color(rgb(theme::border()))
        .text_size(px(12.))
        .text_color(rgb(theme::muted()))
        .children(lines.iter().map(|l| div().child(format!("• {l}"))))
}

fn error_line(text: Option<String>) -> Option<impl IntoElement> {
    text.map(|e| div().text_size(px(12.)).text_color(rgb(theme::danger())).child(e))
}

// ------------------------------------------------------------------ picker

struct Tile {
    id: &'static str,
    name: &'static str,
    caption: &'static str,
}

pub fn picker(ws: &Workspace, cx: &Context<Workspace>) -> AnyElement {
    let mut tiles = vec![
        Tile { id: "google", name: "Gmail", caption: "Sign in with Google" },
        Tile { id: "microsoft", name: "Outlook", caption: "Sign in with Microsoft" },
    ];
    for p in presets::all() {
        if p.id == "gmail" {
            continue;
        }
        tiles.push(Tile {
            id: p.id,
            name: if p.is_custom() { "Other mail server" } else { p.name },
            caption: if p.is_custom() { "Email + password" } else { "App password" },
        });
    }

    let grid = div().flex().flex_wrap().gap_2().children(tiles.into_iter().enumerate().map(|(ix, t)| {
        let id = t.id;
        div()
            .id(("provider", ix))
            .w(px(196.))
            .h(px(60.))
            .px_3()
            .flex()
            .items_center()
            .gap_3()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(theme::card()))
            .border_1()
            .border_color(rgb(theme::border()))
            .hover(|d| d.border_color(rgb(theme::accent())).bg(rgb(theme::hover())))
            .child(logo(id, 34.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w(px(0.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(t.name))
                    .child(div().text_size(px(11.)).text_color(rgb(theme::dim())).truncate().child(t.caption)),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.choose_provider(id, window, cx)))
    }));

    let first = !ws.setup.open;
    card()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(if first {
                    "Welcome to Freyr"
                } else {
                    "Add an account"
                }))
                .child(div().text_color(rgb(theme::muted())).child(
                    "Choose your mail provider. Freyr talks directly to it: there is no Freyr server in between, and passwords and tokens stay in your system keychain.",
                )),
        )
        .child(grid)
        .child(
            div()
                .flex()
                .items_center()
                .pt_2()
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(div().flex_1().text_size(px(12.)).text_color(rgb(theme::dim())).child(if first {
                    "You can add accounts any time from the account menu."
                } else {
                    ""
                }))
                .child(if first {
                    button("setup-skip", "Skip for now", false)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.skip_setup(cx)))
                } else {
                    button("setup-close", "Cancel", false).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.setup.reset(cx);
                        cx.notify();
                    }))
                }),
        )
        .into_any_element()
}

// ------------------------------------------------------------------ OAuth

/// The "sign in in your browser" card for Google and Microsoft.
pub fn sign_in(kind: ProviderKind, mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
    let waiting = matches!(mail.sign_in, SignIn::Waiting(_));
    let (title, body, list, button_label): (&str, &str, &[&'static str], &str) = match kind {
        ProviderKind::Microsoft => (
            "Sign in with Microsoft",
            "You'll sign in on Microsoft's own page in your browser. Works with Outlook.com, Hotmail, Live and Microsoft 365 work or school accounts.",
            &[
                "Work or school accounts may need an administrator to approve the app.",
                "The first sync lists every folder once, so large mailboxes take a moment.",
            ],
            "Sign in with Microsoft",
        ),
        _ if mail.providers.google.as_ref().is_some_and(|c| c.is_bundled()) => (
            "Sign in with Google",
            "Pick your Google account in the browser window that just opened and allow access. Freyr can read, label and send mail but can't permanently delete anything.",
            &[
                "Your password goes to Google only. Freyr gets a token, kept in your system keychain.",
                "No browser window, or closed it by mistake? Choose Reopen browser.",
            ],
            "Open Google sign-in",
        ),
        _ => (
            "Sign in with Google",
            "You'll sign in on Google's own page in your browser. The app can read, label and send mail but can't permanently delete anything.",
            &[
                "Google will warn that the app isn't verified. It's your own client: choose Continue.",
                "Only accounts added as test users can sign in.",
                "In Testing mode Google asks you to sign in again every 7 days.",
            ],
            "Sign in with Google",
        ),
    };
    card()
        .w(px(580.))
        .child(back_link("signin-back", cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(logo(if kind == ProviderKind::Microsoft { "microsoft" } else { "google" }, 38.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(title)),
        )
        .child(div().text_color(rgb(theme::muted())).line_height(px(20.)).child(body))
        .child(notes(list))
        .child(if waiting {
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(icon(icons::REFRESH, 16., theme::accent()))
                .child(div().flex_1().text_color(rgb(theme::muted())).child("Waiting for you to finish in the browser…"))
                // Starts a fresh attempt (the old one is cancelled), in case
                // the browser didn't open or its tab was closed.
                .child(button("reopen-sign-in", "Reopen browser", false).on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| this.mail.update(cx, |m, cx| m.begin_sign_in(kind, None, cx)),
                )))
                .child(button("cancel-sign-in", "Cancel", false).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.mail.update(cx, |m, cx| m.cancel_sign_in(cx)),
                )))
        } else {
            div().flex().gap_2().child(icon_button("oauth-sign-in", icons::GLOBE, button_label, true).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.mail.update(cx, |m, cx| m.begin_sign_in(kind, None, cx))
                }),
            ))
        })
        .when(mail.status.kind == StatusKind::Error, |d| {
            d.child(div().text_color(rgb(theme::danger())).child(mail.status.text.clone()))
        })
        .into_any_element()
}

const MS_STEPS: [(&str, Option<(&str, &str)>); 5] = [
    (
        "Open App registrations and choose New registration. Any name works. For Supported account types pick “Accounts in any organizational directory and personal Microsoft accounts”.",
        Some(("Open Entra admin center", "https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade")),
    ),
    (
        "Under Redirect URI choose “Public client/native (mobile & desktop)” and enter http://localhost/callback, then Register.",
        None,
    ),
    ("In Authentication, set “Allow public client flows” to Yes and save. Don't create a client secret.", None),
    (
        "In API permissions, add Microsoft Graph delegated permissions: Mail.ReadWrite, Mail.Send, User.Read and offline_access.",
        None,
    ),
    ("On the Overview page, copy the Application (client) ID and paste it below.", None),
];

pub fn microsoft_guide(ws: &Workspace, window: &Window, cx: &Context<Workspace>) -> AnyElement {
    let steps = MS_STEPS.iter().enumerate().map(|(ix, (text, link))| {
        div()
            .flex()
            .gap_3()
            .child(
                div()
                    .size(px(20.))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .bg(rgb(theme::selected()))
                    .text_color(rgb(theme::accent()))
                    .child((ix + 1).to_string()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .flex_1()
                    .min_w(px(0.))
                    .child(div().text_color(rgb(theme::muted())).line_height(px(20.)).child(*text))
                    .when_some(*link, |d, (label, url)| {
                        d.child(div().flex().child(icon_button(("ms-link", ix), icons::FORWARD, label, false).on_click(
                            cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(url)),
                        )))
                    }),
            )
    });

    card()
        .w(px(640.))
        .child(back_link("ms-back", cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(logo("microsoft", 38.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("Connect Outlook"))
                        .child(div().text_color(rgb(theme::muted())).child(
                            "Register Freyr with Microsoft once (about 3 minutes). It's free with any Microsoft account.",
                        )),
                ),
        )
        .child(div().flex().flex_col().gap_4().children(steps))
        .child(
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(field("Application (client) ID", &ws.setup.ms_client_id, window, cx))
                .child(button("ms-save", "Continue", true).h(px(30.)).on_click(cx.listener(
                    |this, _: &ClickEvent, _, cx| this.save_microsoft_client_id(cx),
                ))),
        )
        .children(error_line(ws.setup.error.clone()))
        .into_any_element()
}

// ------------------------------------------------------------------ IMAP

pub fn imap_form(ws: &Workspace, window: &Window, cx: &Context<Workspace>) -> AnyElement {
    let s = &ws.setup;
    let p = s.preset;
    let email = s.email.read(cx).text().trim().to_string();
    let warning = presets::oauth_only(&email);
    let name = if p.is_custom() { "Other mail server" } else { p.name };

    let header = div()
        .flex()
        .items_center()
        .gap_3()
        .child(logo(p.id, 38.))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.))
                .child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child(SharedString::from(name)))
                .child(div().text_color(rgb(theme::muted())).line_height(px(20.)).child(SharedString::from(p.help))),
        );

    let app_password = p.app_password_url.map(|url| {
        div().flex().child(icon_button("app-password", icons::KEY, "Create an app password", false).on_click(
            cx.listener(move |_, _: &ClickEvent, _, cx| cx.open_url(url)),
        ))
    });

    let server = div()
        .flex()
        .flex_col()
        .gap_3()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(rgb(theme::border()))
        .child(
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(field("Incoming (IMAP) server", &s.imap_host, window, cx))
                .child(div().w(px(72.)).flex_none().child(field("Port", &s.imap_port, window, cx)))
                .child(security_toggle("imap-sec", s.imap_security, |s, v| s.imap_security = v, cx)),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap_2()
                .child(field("Outgoing (SMTP) server", &s.smtp_host, window, cx))
                .child(div().w(px(72.)).flex_none().child(field("Port", &s.smtp_port, window, cx)))
                .child(security_toggle("smtp-sec", s.smtp_security, |s, v| s.smtp_security = v, cx)),
        )
        .child(field("Username", &s.username, window, cx));

    let toggle = div()
        .id("toggle-advanced")
        .flex()
        .cursor_pointer()
        .text_size(px(12.))
        .text_color(rgb(theme::accent()))
        .child(if s.advanced { "Hide server settings" } else { "Server settings" })
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.setup.advanced = !this.setup.advanced;
            cx.notify();
        }));

    let actions = div()
        .flex()
        .items_center()
        .gap_3()
        .child(if s.connecting {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(icons::REFRESH, 14., theme::accent()))
                .child(div().text_color(rgb(theme::muted())).child(if s.discovering {
                    "Finding your mail servers…"
                } else {
                    "Checking your sign-in…"
                }))
                .into_any_element()
        } else {
            button("imap-connect", "Connect", true)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.connect_imap(cx)))
                .into_any_element()
        })
        .child(div().flex_1())
        .child(toggle);

    card()
        .w(px(620.))
        .child(back_link("imap-back", cx))
        .child(header)
        .children(app_password)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(field("Email address", &s.email, window, cx))
                .child(field(if p.is_custom() { "Password" } else { "App password" }, &s.password, window, cx)),
        )
        .when_some(warning, |d, w| {
            d.child(div().text_size(px(12.)).text_color(rgb(theme::warning())).child(SharedString::from(w)))
        })
        .when(s.advanced, |d| d.child(server))
        .child(actions)
        .children(error_line(s.error.clone()))
        .into_any_element()
}
