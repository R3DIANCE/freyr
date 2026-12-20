//! The account-setup screen: window chrome around the current setup page, and
//! the illustrated step-by-step guide to creating a Google OAuth client.

use gpui::{
    div, img, prelude::*, px, rgb, AnyElement, ClickEvent, Context, FontWeight, ObjectFit, SharedString,
    Window, WindowControlArea,
};

use crate::{
    components::{
        setup::{self, card, SetupPage},
        ui::{self, button, icon_button},
    },
    icons::{self, icon},
    mail::Mail,
    theme,
    workspace::{ToggleTheme, Workspace},
};

struct Step {
    short: &'static str,
    title: &'static str,
    points: &'static [&'static str],
    link: Option<(&'static str, &'static str)>,
}

const STEPS: [Step; 5] = [
    Step {
        short: "Project",
        title: "Create a Google Cloud project",
        points: &[
            "Sign in to Google Cloud with the Google account you'll use for mail.",
            "Name the project anything (for example “My Mail”) and click Create.",
            "It's free: no billing account is needed for the Gmail API.",
        ],
        link: Some(("Create project", "https://console.cloud.google.com/projectcreate")),
    },
    Step {
        short: "Gmail API",
        title: "Enable the Gmail API",
        points: &[
            "Make sure your new project is selected in the bar at the top.",
            "Click Enable. This lets the project talk to Gmail.",
        ],
        link: Some(("Open Gmail API", "https://console.cloud.google.com/apis/library/gmail.googleapis.com")),
    },
    Step {
        short: "Consent",
        title: "Set up the consent screen",
        points: &[
            "Click Get started: enter an app name and your email address.",
            "Choose Audience: External, add a contact email and finish.",
            "Then open Audience → Test users → Add users, and add your own Gmail address (and anyone else who will use the app).",
        ],
        link: Some(("Open Google Auth Platform", "https://console.cloud.google.com/auth/overview")),
    },
    Step {
        short: "Client",
        title: "Create a Desktop client",
        points: &[
            "Choose Application type: Desktop app, give it any name and click Create.",
            "In the dialog that appears, click Download JSON.",
            "The file is named client_secret_….json. Keep it private.",
        ],
        link: Some(("Create OAuth client", "https://console.cloud.google.com/auth/clients/create")),
    },
    Step {
        short: "Import",
        title: "Import the downloaded file",
        points: &[
            "Choose the client_secret_….json you just downloaded. It's checked and copied into the app's settings folder.",
            "Next, you'll sign in on Google's own page. Google will say the app isn't verified: it's your own client, so choose Continue.",
        ],
        link: None,
    },
];

pub fn render(ws: &Workspace, mail: &Mail, window: &Window, cx: &Context<Workspace>) -> AnyElement {
    let content = match ws.setup.page {
        SetupPage::Pick => setup::picker(ws, cx),
        SetupPage::Google if mail.providers.google.is_none() => guide(ws, mail, cx),
        SetupPage::Google => setup::sign_in(mail_core::ProviderKind::Gmail, mail, cx),
        SetupPage::Microsoft if mail.providers.microsoft.is_none() => setup::microsoft_guide(ws, window, cx),
        SetupPage::Microsoft => setup::sign_in(mail_core::ProviderKind::Microsoft, mail, cx),
        SetupPage::Imap => setup::imap_form(ws, window, cx),
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(ui::TITLEBAR_H))
                .flex_none()
                .flex()
                .items_center()
                .pl(px(10.))
                .gap_2()
                .child(icon(icons::MAIL, 15., theme::accent()))
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .flex()
                        .items_center()
                        .window_control_area(WindowControlArea::Drag)
                        .text_color(rgb(theme::muted()))
                        .child("Freyr"),
                )
                .child(
                    ui::ghost_icon("welcome-theme", if theme::is_dark() { icons::SUN } else { icons::MOON })
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.on_toggle_theme(&ToggleTheme, w, cx))),
                )
                .child(ui::separator())
                .child(ui::window_controls(window)),
        )
        .child(
            div()
                .id("welcome-scroll")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(div().min_h_full().flex().items_center().justify_center().p_6().child(content)),
        )
        .into_any_element()
}

fn guide(ws: &Workspace, mail: &Mail, cx: &Context<Workspace>) -> AnyElement {
    let current = ws.welcome_step.min(STEPS.len() - 1);
    let step = &STEPS[current];
    let last = current == STEPS.len() - 1;
    let dir = mail
        .config_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| "(no config folder)".into());

    let progress = div().flex().items_center().gap_1().children(STEPS.iter().enumerate().map(|(ix, s)| {
        let done = ix < current;
        let active = ix == current;
        div()
            .id(("guide-step", ix))
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .h(px(26.))
            .rounded_sm()
            .cursor_pointer()
            .when(active, |d| d.bg(rgb(theme::selected())))
            .hover(|d| d.bg(rgb(theme::hover())))
            .child(
                div()
                    .size(px(18.))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(active, |d| d.bg(rgb(theme::accent())).text_color(rgb(theme::accent_text())))
                    .when(done, |d| d.bg(rgb(theme::selected())).text_color(rgb(theme::success())))
                    .when(!active && !done, |d| {
                        d.border_1().border_color(rgb(theme::border_strong())).text_color(rgb(theme::dim()))
                    })
                    .child(if done { "✓".to_string() } else { (ix + 1).to_string() }),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(if active { theme::text() } else { theme::muted() }))
                    .child(s.short),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.welcome_step = ix;
                cx.notify();
            }))
            .into_any_element()
    }));

    let points = step.points.iter().map(|p| {
        div()
            .flex()
            .gap_2()
            .child(div().pt(px(7.)).child(div().size(px(4.)).rounded_full().bg(rgb(theme::accent()))))
            .child(div().flex_1().min_w(px(0.)).text_color(rgb(theme::muted())).line_height(px(20.)).child(*p))
    });

    let actions = if let Some((label, url)) = step.link {
        div().flex().flex_wrap().gap_2().child(
            icon_button(("guide-link", current), icons::FORWARD, label, true).on_click(cx.listener(
                move |_, _: &ClickEvent, _, cx| cx.open_url(url),
            )),
        )
    } else {
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(icon_button("guide-import", icons::DRAFTS, "Choose downloaded file…", true).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.pick_client_file(cx)),
            ))
            .child(icon_button("guide-folder", icons::ARCHIVE, "Open settings folder", false).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(dir) = this.mail.read(cx).config_dir() {
                        cx.open_with_system(&dir);
                    }
                }),
            ))
            .child(icon_button("guide-recheck", icons::REFRESH, "Check again", false).on_click(cx.listener(
                |this, _: &ClickEvent, _, cx| {
                    this.mail.update(cx, |m, cx| {
                        m.load_providers();
                        if m.providers.google.is_none() && m.providers.google_error.is_none() {
                            m.providers.google_error = Some("No client_secret*.json in the settings folder yet.".into());
                        }
                        cx.notify();
                    })
                },
            )))
    };

    let text_col = div()
        .w(px(300.))
        .flex_none()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(11.))
                .text_color(rgb(theme::accent()))
                .child(format!("STEP {} OF {}", current + 1, STEPS.len())),
        )
        .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(step.title))
        .children(points)
        .when(last, |d| {
            d.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(theme::dim()))
                    .child(SharedString::from(format!("Or copy it yourself into {dir}"))),
            )
        })
        .child(div().pt_1().child(actions))
        .when_some(mail.providers.google_error.clone().filter(|_| last), |d, e| {
            d.child(div().text_size(px(12.)).text_color(rgb(theme::danger())).child(e))
        });

    let image = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .justify_center()
        .child(
            img(icons::GUIDE[current])
                .w(px(480.))
                .h(px(260.))
                .flex_none()
                .rounded_lg()
                .object_fit(ObjectFit::Contain),
        );

    card()
        .child(
            div()
                .flex()
                .items_center()
                .child(setup::back_link("guide-back-providers", cx))
                .child(div().flex_1())
                .child(
                    div()
                        .id("gmail-app-password")
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(rgb(theme::accent()))
                        .child("Use an app password instead")
                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| this.choose_provider("gmail", w, cx))),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Connect Gmail with Google sign-in"),
                )
                .child(div().text_color(rgb(theme::muted())).child(
                    "5 steps, about 5 minutes, once. Or use an app password: quicker, but needs 2-Step Verification.",
                )),
        )
        .child(progress)
        .child(div().flex().gap_6().child(text_col).child(image))
        .child(
            div()
                .flex()
                .items_center()
                .pt_2()
                .border_t_1()
                .border_color(rgb(theme::border()))
                .child(
                    button("guide-back", "Back", false)
                        .when(current == 0, |d| d.opacity(0.4))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.welcome_step = this.welcome_step.saturating_sub(1);
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .when(!last, |d| {
                    d.child(button("guide-next", "Next", true).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.welcome_step = (this.welcome_step + 1).min(STEPS.len() - 1);
                        cx.notify();
                    })))
                }),
        )
        .into_any_element()
}

