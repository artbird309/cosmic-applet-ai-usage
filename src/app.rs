// SPDX-License-Identifier: MIT

use std::time::Duration;

use cosmic::Theme;
use cosmic::app;
use cosmic::applet::Size;
use cosmic::applet::cosmic_panel_config::PanelSize;
use cosmic::iced::platform_specific::shell::wayland::commands::popup::destroy_popup;
use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Border, Color, Length, Subscription};
use cosmic::prelude::*;
use cosmic::surface;
use cosmic::widget::{self, container};

use crate::icons::vendor_icon;
use crate::model::{Chip, Entry, Failure, Metric, Report, Section, Severity};
use crate::settings::{self, Settings, TextColor};
use crate::usagebar;

const ICON_SVG: &[u8] = include_bytes!("../resources/ai-usage-symbolic.svg");

/// ai-usagebar caches responses for 60s and recommends a 300s poll for Waybar
/// to stay clear of vendor rate limits; match that by default.
const DEFAULT_INTERVAL_SECS: u64 = 300;
const MIN_INTERVAL_SECS: u64 = 60;

fn refresh_interval() -> Duration {
    let secs = std::env::var("AI_USAGE_APPLET_INTERVAL")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_INTERVAL_SECS)
        .max(MIN_INTERVAL_SECS);
    Duration::from_secs(secs)
}

/// The color for a value, or None for the panel's own text color.
fn value_color(severity: Severity, mode: TextColor) -> Option<Color> {
    match (mode, severity) {
        (TextColor::Theme, Severity::Low) => None,
        _ => Some(severity.color()),
    }
}

#[derive(Default)]
pub struct AppModel {
    core: cosmic::Core,
    popup: Option<Id>,
    report: Option<Report>,
    /// Set when the whole CLI call failed, as opposed to a single vendor.
    error: Option<String>,
    loading: bool,
    /// Loaded at startup, then kept current by `watch_config`.
    settings: Settings,
}

#[derive(Debug, Clone)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Refresh,
    Fetched(Result<Report, String>),
    OpenTui,
    SettingsChanged(Settings),
}

impl AppModel {
    fn fetch(&mut self) -> app::Task<Message> {
        self.loading = true;
        cosmic::Task::perform(usagebar::fetch(), |result| {
            cosmic::action::Action::App(Message::Fetched(result))
        })
    }

    /// Compact panel string plus its color, e.g. "14% · 4h 53m".
    fn panel_summary(&self) -> Option<(String, Severity)> {
        self.report.as_ref()?.panel_entry()?.panel_summary()
    }

    /// One chip per configured vendor; empty when no vendors are configured.
    fn panel_chips(&self) -> Vec<Chip> {
        match &self.report {
            Some(report) => {
                let vendors = self.settings.vendors();
                if vendors.is_empty() {
                    return Vec::new();
                }
                // A vertical panel is one icon wide: no room for the reset time.
                let show_reset = self.settings.show_reset && self.core.applet.is_horizontal();
                report.chips(&vendors, show_reset)
            }
            _ => Vec::new(),
        }
    }
}

/// A severity-colored progress bar built from two proportional containers.
///
/// `FillPortion(0)` is degenerate in iced, so each side is pushed only when it
/// actually has width.
fn meter<'a>(percent: f32, color: Color) -> Element<'a, Message> {
    const HEIGHT: f32 = 6.0;
    const RADIUS: f32 = 3.0;

    let pct = percent.clamp(0.0, 100.0).round() as u16;
    let empty = 100u16.saturating_sub(pct);

    let fill_style = move |_t: &Theme| container::Style {
        background: Some(color.into()),
        border: Border {
            radius: RADIUS.into(),
            ..Default::default()
        },
        ..container::Style::default()
    };
    let track_style = move |_t: &Theme| container::Style {
        background: Some(Color::from_rgba(1.0, 1.0, 1.0, 0.10).into()),
        border: Border {
            radius: RADIUS.into(),
            ..Default::default()
        },
        ..container::Style::default()
    };

    let mut bar = widget::Row::new().height(Length::Fixed(HEIGHT)).spacing(0);
    if pct > 0 {
        bar = bar.push(
            widget::container(widget::space())
                .width(Length::FillPortion(pct))
                .height(Length::Fixed(HEIGHT))
                .class(cosmic::theme::Container::custom(fill_style)),
        );
    }
    if empty > 0 {
        bar = bar.push(
            widget::container(widget::space())
                .width(Length::FillPortion(empty))
                .height(Length::Fixed(HEIGHT))
                .class(cosmic::theme::Container::custom(track_style)),
        );
    }

    widget::container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(HEIGHT))
        .into()
}

fn metric_view<'a>(metric: &Metric) -> Element<'a, Message> {
    let color = metric.severity().color();

    let header = widget::Row::new()
        .push(widget::text::body(metric.label.clone()))
        .push(widget::space().width(Length::Fill))
        .push(widget::text::body(metric.value.clone()).class(cosmic::theme::Text::Color(color)))
        .align_y(Alignment::Center);

    let mut column = widget::Column::new()
        .push(header)
        .push(meter(metric.percent, color))
        .spacing(6);

    if let Some(detail) = metric.detail.as_deref() {
        column = column.push(widget::text::caption(detail.to_string()));
    }

    column.into()
}

/// A `text` row: a label and a plain value, e.g. "Balance    $12.34".
fn text_view<'a>(label: &str, value: &str) -> Element<'a, Message> {
    widget::Row::new()
        .push(widget::text::body(label.to_string()))
        .push(widget::space().width(Length::Fill))
        .push(widget::text::body(value.to_string()))
        .align_y(Alignment::Center)
        .into()
}

/// A `block` row: a label over free-text lines.
fn block_view<'a>(label: &str, body: &[String]) -> Element<'a, Message> {
    let mut column = widget::Column::new().spacing(2);
    if !label.is_empty() {
        column = column.push(widget::text::body(label.to_string()));
    }
    for line in body {
        column = column.push(widget::text::caption(line.clone()));
    }
    column.into()
}

fn entry_view<'a>(entry: &Entry) -> Element<'a, Message> {
    let mut title = widget::Row::new();
    if let Some(svg) = vendor_icon(entry.brand()) {
        title = title.push(widget::icon(widget::icon::from_svg_bytes(svg).symbolic(true)).size(16));
    }
    let mut title = title
        .push(widget::text::heading(entry.title().to_string()))
        .align_y(Alignment::Center)
        .spacing(6);

    if let Some(plan) = entry.plan.as_deref() {
        title = title
            .push(widget::space().width(Length::Fill))
            .push(widget::text::caption(plan.to_string()));
    }
    if entry.stale {
        title = title.push(widget::text::caption("stale"));
    }

    let mut column = widget::Column::new().push(title).spacing(10);

    // `rows()` is the lossless section list, so balance and free-text rows are
    // rendered instead of being dropped along with everything that is not a
    // gauge.
    for section in entry.rows() {
        column = match section {
            Section::Metric { metric } => column.push(metric_view(&metric)),
            Section::Text { label, value } => column.push(text_view(&label, &value)),
            Section::Block { label, body } => column.push(block_view(&label, &body)),
            // Spacing is already uniform; an explicit spacer would double it.
            Section::Spacer | Section::Unknown => column,
        };
    }

    column.into()
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = "dev.sieben.CosmicAppletAiUsage";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(core: cosmic::Core, _flags: Self::Flags) -> (Self, app::Task<Message>) {
        let mut app = AppModel {
            core,
            settings: Settings::load(Self::APP_ID),
            ..Default::default()
        };
        let task = app.fetch();
        (app, task)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn view(&self) -> Element<'_, Message> {
        // Sizes come from the panel's size setting, the same way COSMIC's own
        // battery applet does it (pop-os/cosmic-applets c0fca14), so the applet
        // scales with the panel and fits vertical panels.
        let applet = &self.core.applet;
        let horizontal = applet.is_horizontal();
        let (icon_size, icon_height) = applet.suggested_size(true);
        let (padding_major, padding_minor) = applet.suggested_padding(true);
        let mode = self.settings.text_color();

        let icon = |svg: &'static [u8]| -> Element<'_, Message> {
            widget::icon(widget::icon::from_svg_bytes(svg).symbolic(true))
                .size(icon_size)
                .into()
        };
        let text = |value: String, color: Option<Color>| -> Element<'_, Message> {
            let t = if horizontal {
                applet.text(value)
            } else {
                // One step smaller than applet.text() and one icon wide.
                match &applet.size {
                    Size::Hardcoded(_) => widget::text(value),
                    Size::PanelSize(PanelSize::XS) => widget::text::caption(value),
                    Size::PanelSize(PanelSize::S) => widget::text::body(value),
                    Size::PanelSize(PanelSize::M) => widget::text::title4(value),
                    Size::PanelSize(PanelSize::L) => widget::text::title3(value),
                    Size::PanelSize(PanelSize::XL | PanelSize::Custom(_)) => {
                        widget::text::title2(value)
                    }
                }
                .width(Length::Fixed(f32::from(icon_size)))
            }
            .font(cosmic::font::default())
            .height(Length::Fixed(f32::from(icon_height)))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center);
            match color {
                Some(c) => t.class(cosmic::theme::Text::Color(c)).into(),
                None => t.into(),
            }
        };
        let separator = || -> Element<'_, Message> {
            if horizontal {
                widget::container(widget::divider::vertical::default())
                    .height(Length::Fixed(f32::from(icon_size)))
                    .into()
            } else {
                widget::container(widget::divider::horizontal::default())
                    .width(Length::Fixed(f32::from(icon_size)))
                    .into()
            }
        };

        // The applet's own gauge icon always leads, so the panel item says what
        // it is; vendor logos follow in chip mode.
        let mut children: Vec<Element<'_, Message>> = vec![icon(ICON_SVG)];
        let chips = self.panel_chips();
        if chips.is_empty() {
            if let Some((value, severity)) = self.panel_summary() {
                children.push(text(value, value_color(severity, mode)));
            } else if self.error.is_some() {
                children.push(text("!".into(), None));
            }
        } else {
            for chip in chips {
                children.push(separator());
                let color = value_color(chip.severity, mode);
                if let Some(svg) = vendor_icon(&chip.brand) {
                    children.push(icon(svg));
                    children.push(text(chip.text, color));
                } else if horizontal {
                    children.push(text(format!("{} {}", chip.label, chip.text), color));
                } else {
                    children.push(text(chip.label, None));
                    children.push(text(chip.text, color));
                }
            }
        }

        let content: Element<'_, Message> = if horizontal {
            widget::Row::with_children(children)
                .spacing(padding_minor)
                .align_y(Alignment::Center)
                .into()
        } else {
            widget::Column::with_children(children)
                .spacing(padding_minor)
                .align_x(Alignment::Center)
                .into()
        };
        let (pad_x, pad_y) = if horizontal {
            (padding_major, padding_minor)
        } else {
            (padding_minor, padding_major)
        };

        // The padded button goes inside the autosize wrapper (as in the battery
        // and time applets), so the window grows to fit the padding too.
        applet
            .autosize_window(
                widget::button::custom(content)
                    .padding([pad_y, pad_x])
                    .on_press(Message::TogglePopup)
                    .class(cosmic::theme::Button::AppletIcon),
            )
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Message> {
        let mut content = widget::Column::new().spacing(16).padding(16);

        match (&self.report, &self.error) {
            (_, Some(error)) => {
                content = content
                    .push(widget::text::heading("ai-usagebar unavailable"))
                    .push(widget::text::body(error.clone()));
            }
            (Some(report), None) => {
                let mut any = false;
                for entry in report.ready() {
                    content = content.push(entry_view(entry));
                    any = true;
                }

                if !any {
                    content = content.push(widget::text::body(
                        "No vendor returned usage data. Check your credentials \
                         in ~/.config/ai-usagebar/config.toml.",
                    ));
                }

                // A vendor you never set up is the normal case and gets one
                // quiet line. A vendor that is set up and failing is worth
                // reading, so it keeps its message.
                let mut unconfigured: Vec<&str> = Vec::new();
                for entry in report.failed() {
                    match entry.failure() {
                        Failure::NotConfigured => unconfigured.push(entry.title()),
                        Failure::Broken(error) => {
                            content = content.push(
                                widget::Column::new()
                                    .push(widget::text::heading(entry.title().to_string()))
                                    .push(widget::text::caption(error.to_string()).class(
                                        cosmic::theme::Text::Color(Severity::Critical.color()),
                                    ))
                                    .spacing(4),
                            );
                        }
                    }
                }

                if !unconfigured.is_empty() {
                    content = content.push(widget::text::caption(format!(
                        "Not configured: {}",
                        unconfigured.join(", ")
                    )));
                }
            }
            (None, None) => {
                content = content.push(widget::text::body("Loading…"));
            }
        }

        let actions = widget::Row::new()
            .push(
                widget::button::standard(if self.loading {
                    "Refreshing…"
                } else {
                    "Refresh"
                })
                .on_press_maybe((!self.loading).then_some(Message::Refresh))
                .width(Length::Fill),
            )
            .push(
                widget::button::suggested("Open TUI")
                    .on_press(Message::OpenTui)
                    .width(Length::Fill),
            )
            .spacing(8);

        content = content.push(actions);

        self.core.applet.popup_container(content).into()
    }

    fn subscription(&self) -> Subscription<Message> {
        struct RefreshTick;

        Subscription::batch([
            Subscription::run_with(std::any::TypeId::of::<RefreshTick>(), |_| {
                cosmic::iced::stream::channel::<Message>(1, async |mut channel| {
                    use cosmic::iced::futures::SinkExt;
                    let interval = refresh_interval();
                    loop {
                        tokio::time::sleep(interval).await;
                        _ = channel.send(Message::Refresh).await;
                    }
                })
            }),
            // Same as pop-os/cosmic-applets: a saved settings file applies at once.
            self.core
                .watch_config::<Settings>(Self::APP_ID)
                .map(|update| {
                    settings::report_errors(&update.errors);
                    Message::SettingsChanged(update.config)
                }),
        ])
    }

    fn update(&mut self, message: Message) -> app::Task<Message> {
        match message {
            Message::SettingsChanged(settings) => self.settings = settings,
            Message::Refresh => {
                if !self.loading {
                    return self.fetch();
                }
            }
            Message::Fetched(result) => {
                self.loading = false;
                match result {
                    Ok(report) => {
                        self.report = Some(report);
                        self.error = None;
                    }
                    // Keep the last good report on screen; a transient network
                    // failure should not blank the panel.
                    Err(e) => self.error = Some(e),
                }
            }
            Message::OpenTui => {
                usagebar::open_tui();
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }
            }
            Message::TogglePopup => {
                if let Some(p) = self.popup.take() {
                    return destroy_popup(p);
                }

                // Opening the popup is the natural moment to show fresh
                // numbers; the CLI's own 60s cache absorbs the extra call.
                let refresh = self.fetch();
                let open = surface::surface_task(surface::action::app_popup(
                    |_| Default::default(),
                    |app: &mut Self| {
                        let new_id = Id::unique();
                        app.popup = Some(new_id);

                        let mut popup_settings = app.core.applet.get_popup_settings(
                            app.core.main_window_id().unwrap(),
                            new_id,
                            None,
                            None,
                            None,
                        );
                        popup_settings.positioner.size_limits = cosmic::iced::Limits::NONE
                            .max_width(400.0)
                            .min_width(320.0)
                            .min_height(120.0)
                            .max_height(600.0);
                        popup_settings
                    },
                    None,
                ));

                return cosmic::Task::batch([open, refresh]);
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
            }
        }
        cosmic::Task::none()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}
