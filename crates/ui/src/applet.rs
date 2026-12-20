//! The COSMIC panel applet (FR-01, OpenSpec change `add-panel-applet`).
//!
//! A controller only: playback never depends on it (handover §1). The panel shows one
//! theme-aware symbolic icon; its popup follows the FR-01 reading order. Every value shown is
//! the last confirmed one; changes go through the service and appear after acknowledgement.

use std::sync::Arc;

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, window};
use cosmic::widget::{self, button, column, container, row, text, tooltip};
use cosmic::{Element, surface};
use ipc_contract::dbus::Client;
use ipc_contract::ids::WallpaperId;
use ipc_contract::responses::{Status, WallpaperPage};
use ipc_contract::values::{Fps, PlaybackMode, Revision, SpeedMilli, Target};
use ipc_contract::wire::Frame;
use ui_state::errors;
use ui_state::gallery::Gallery;
use ui_state::pending::{Pending, Scope};
use ui_state::popup::{self, PopupView};
use ui_state::settle::{self, SETTLE_AFTER, Settle};
use ui_state::snapshot::{Accepted, Snapshot, Unavailable};
use ui_state::targets::{self, Reconciled, Selection};

use crate::launch::{self, View};
use crate::poster::{self, BoxSize, Posters, Slot};
use crate::service::{self, CallResult, Failure, Handle};

/// Panel icon: the system's wallpaper symbolic icon, so it follows the theme.
pub const PANEL_ICON: &str = "preferences-desktop-wallpaper-symbolic";

/// Frame-limit choices (FR-01).
const FPS_LABELS: [&str; 5] = ["5 FPS", "10 FPS", "15 FPS", "30 FPS", "60 FPS"];

/// Runs the applet.
///
/// # Errors
/// When the panel connection fails.
pub fn run() -> cosmic::iced::Result {
    cosmic::applet::run::<Applet>(())
}

/// Applet state.
pub struct Applet {
    core: Core,
    popup: Option<window::Id>,
    client: Option<Handle>,
    snapshot: Snapshot,
    selection: Selection,
    pending: Pending,
    speed: Settle,
    library: Gallery,
    posters: Posters,
    notice: Option<String>,
    target_labels: Vec<String>,
    target_values: Vec<Target>,
}

/// Applet messages.
#[derive(Clone, Debug)]
pub enum Message {
    /// Panel icon pressed.
    TogglePopup,
    /// The popup closed.
    PopupClosed(window::Id),
    /// Surface action from a nested popup (dropdowns).
    Surface(surface::Action<Message>),
    /// Bus hint.
    Bus(service::Event),
    /// GetStatus replied.
    Status(CallResult<Status>),
    /// Retry pressed in the unavailable state.
    Retry,
    /// Display selector changed.
    SelectTarget(usize),
    /// Play/pause pressed; requests this mode.
    PlayPause(PlaybackMode),
    /// Speed slider moved.
    SpeedChanged(u32),
    /// Speed slider released.
    SpeedReleased,
    /// Speed idle timer.
    SpeedIdle(u64),
    /// Frame limit chosen.
    FpsSelected(usize),
    /// Recent wallpaper activated.
    ApplyRecent(WallpaperId),
    /// A mutation replied.
    Done(Scope, CallResult<Revision>),
    /// A library page replied (titles for recents).
    Page(u64, CallResult<WallpaperPage>),
    /// A poster replied.
    Poster(WallpaperId, BoxSize, CallResult<Frame>),
    /// Open the library window in a view.
    Open(View),
    /// Dismiss the error notice.
    DismissNotice,
}

impl Applet {
    fn fetch_status(&self) -> Task<Message> {
        match &self.client {
            Some(h) => service::call(
                h,
                |c: Arc<Client>| async move { c.get_status().await },
                Message::Status,
            ),
            None => Task::none(),
        }
    }

    fn list_page(&self, request: &ui_state::gallery::PageRequest) -> Task<Message> {
        let Some(h) = &self.client else {
            return Task::none();
        };
        let r = request.clone();
        let run = r.run;
        service::call(
            h,
            move |c: Arc<Client>| async move {
                c.list_wallpapers(&r.revision, r.sort, r.offset, r.limit)
                    .await
            },
            move |res| Message::Page(run, res),
        )
    }

    fn fetch_poster(&mut self, id: &WallpaperId, size: BoxSize) -> Task<Message> {
        let Some(h) = self.client.clone() else {
            return Task::none();
        };
        if self.popup.is_none() || !self.posters.request(id, size) {
            return Task::none();
        }
        let id = id.clone();
        let for_message = id.clone();
        service::call(
            &h,
            move |c: Arc<Client>| async move { c.get_poster(&id, size.width, size.height).await },
            move |res| Message::Poster(for_message, size, res),
        )
    }

    /// Posters for the current wallpaper and the recents of the selected target.
    fn fetch_visible_posters(&mut self) -> Task<Message> {
        let Some(status) = self.snapshot.status() else {
            return Task::none();
        };
        let mut wanted: Vec<(WallpaperId, BoxSize)> = status
            .recents
            .iter()
            .take(3)
            .map(|id| (id.clone(), poster::SMALL))
            .collect();
        if let Some(ipc_contract::values::Source::Managed(id)) =
            targets::presented_profile(status, self.selection.target()).map(|p| &p.source)
        {
            wanted.push((id.clone(), poster::LARGE));
        }
        Task::batch(
            wanted
                .iter()
                .map(|(id, size)| self.fetch_poster(id, *size))
                .collect::<Vec<_>>(),
        )
    }

    fn refresh_target_choices(&mut self) {
        let choices = self
            .snapshot
            .status()
            .map(targets::choices)
            .unwrap_or_default();
        self.target_labels = choices.iter().map(|c| c.label.clone()).collect();
        self.target_values = choices.into_iter().map(|c| c.target).collect();
    }

    fn mutate<F>(
        &mut self,
        scope: Scope,
        run: impl FnOnce(Arc<Client>, Revision) -> F + Send + 'static,
    ) -> Task<Message>
    where
        F: Future<Output = Result<Revision, ipc_contract::dbus::CallError>> + Send + 'static,
    {
        let (Some(h), Some(revision)) = (
            self.client.clone(),
            self.snapshot.mutation_revision().cloned(),
        ) else {
            return Task::none();
        };
        if !self.pending.begin(scope.clone()) {
            return Task::none();
        }
        self.notice = None;
        service::call(
            &h,
            move |c| run(c, revision),
            move |res| Message::Done(scope, res),
        )
    }

    fn lose(&mut self, reason: Unavailable) {
        self.snapshot.lose(reason);
        self.pending.clear();
        self.speed.reset();
    }

    fn confirmed_speed(&self) -> u32 {
        self.snapshot
            .status()
            .and_then(|s| targets::presented_profile(s, self.selection.target()))
            .map_or(1000, |p| p.playback.speed_milli.get())
    }

    fn send_speed(&mut self, value: Option<u32>) -> Task<Message> {
        let Some(speed) = value.and_then(SpeedMilli::new) else {
            return Task::none();
        };
        let target = self.selection.target().clone();
        self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
            c.set_playback(&rev, target, None, Some(speed), None).await
        })
    }

    fn view_popup(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let target = self.selection.target();
        let v: PopupView = popup::build(&self.snapshot, target, &self.pending, |id| {
            self.library.title(id)
        });
        let target_name = targets::target_label(self.snapshot.status(), target);

        let settings = tooltip(
            button::icon(widget::icon::from_name("emblem-system-symbolic"))
                .name("Open wallpaper settings")
                .on_press(Message::Open(View::Settings)),
            text::body("Open wallpaper settings"),
            tooltip::Position::Bottom,
        );
        let header = row![text::heading("Wallpaper").width(Length::Fill), settings]
            .align_y(Alignment::Center);

        let mut content = column![header].spacing(spacing.space_xs);

        if let Some(message) = v.unavailable {
            content = content.push(
                container(
                    row![
                        text::body(message).width(Length::Fill),
                        button::standard("Retry").on_press(Message::Retry),
                    ]
                    .spacing(spacing.space_xs)
                    .align_y(Alignment::Center),
                )
                .class(cosmic::theme::Container::Card)
                .padding(spacing.space_xs),
            );
        }
        if let Some(notice) = &self.notice {
            content = content.push(
                container(
                    row![
                        text::body(notice.as_str()).width(Length::Fill),
                        tooltip(
                            button::icon(widget::icon::from_name("window-close-symbolic"))
                                .name("Dismiss message")
                                .on_press(Message::DismissNotice),
                            text::body("Dismiss message"),
                            tooltip::Position::Bottom,
                        ),
                    ]
                    .align_y(Alignment::Center),
                )
                .class(cosmic::theme::Container::Card)
                .padding(spacing.space_xs),
            );
        }

        // Current wallpaper: poster, title and play/pause.
        let current_poster = v
            .current
            .as_ref()
            .and_then(|c| c.wallpaper.as_ref())
            .and_then(|id| self.posters.get(id, poster::LARGE));
        content = content.push(poster_box(current_poster, v.loading, Length::Fixed(180.0)));
        let title = match &v.current {
            Some(c) => match c.state_label {
                Some(state) => column![text::body(c.title.clone()), text::caption(state)],
                None => column![text::body(c.title.clone())],
            },
            None => column![text::body(if v.loading {
                "Loading…"
            } else {
                "No wallpaper information"
            })],
        };
        let mut current_row = row![title.width(Length::Fill)].align_y(Alignment::Center);
        if let Some(play) = &v.play {
            current_row = current_row.push(tooltip(
                button::icon(widget::icon::from_name(play.icon))
                    .name(play.label.clone())
                    .on_press_maybe(play.enabled.then_some(Message::PlayPause(play.requests))),
                text::body(play.label.clone()),
                tooltip::Position::Bottom,
            ));
        }
        content = content.push(current_row);

        // Display selector.
        let selected = self.target_values.iter().position(|t| t == target);
        let display = if self.target_values.is_empty() {
            Element::from(text::body(target_name.clone()))
        } else {
            let dropdown = widget::dropdown::popup_dropdown(
                self.target_labels.as_slice(),
                selected,
                Message::SelectTarget,
                self.popup.unwrap_or(window::Id::NONE),
                Message::Surface,
                |m| m,
            );
            dropdown.into()
        };
        content = content.push(
            row![text::body("Display").width(Length::Fill), display].align_y(Alignment::Center),
        );
        if let Some(note) = v.overrides_note {
            content = content.push(text::caption(note));
        }

        // Animation speed.
        let shown_speed = self.speed.shown(v.speed_milli);
        content = content.push(
            row![
                text::body("Animation speed").width(Length::Fill),
                text::body(settle::speed_label(shown_speed)),
            ]
            .align_y(Alignment::Center),
        );
        let slider = widget::slider(
            settle::SPEED_MIN..=settle::SPEED_MAX,
            shown_speed,
            Message::SpeedChanged,
        )
        .step(settle::SPEED_STEP)
        .on_release(Message::SpeedReleased);
        content = content.push(if v.animation_controls {
            Element::from(slider)
        } else {
            disabled()
        });

        // Frame limit.
        let fps_index = Fps::VALUES.iter().position(|f| *f == v.fps);
        let fps: Element<'_, Message> = if v.animation_controls {
            widget::dropdown::popup_dropdown(
                &FPS_LABELS[..],
                fps_index,
                Message::FpsSelected,
                self.popup.unwrap_or(window::Id::NONE),
                Message::Surface,
                |m| m,
            )
            .into()
        } else {
            text::body(format!("{} FPS", v.fps)).into()
        };
        content = content.push(
            row![text::body("Frame limit").width(Length::Fill), fps].align_y(Alignment::Center),
        );

        if let Some(note) = v.capability_note {
            content = content.push(text::caption(note));
        }
        if let Some(note) = v.reduced_motion_note {
            content = content.push(text::caption(note));
        }

        // Recents: omitted when empty.
        if !v.recents.is_empty() {
            let mut recents = row![].spacing(spacing.space_xs);
            for r in &v.recents {
                let slot = self.posters.get(&r.id, poster::SMALL);
                let face = column![
                    poster_box(slot, false, Length::Fixed(54.0)),
                    text::caption(r.title.clone())
                ]
                .spacing(spacing.space_xxxs)
                .width(Length::FillPortion(1));
                recents = recents.push(tooltip(
                    button::custom(face)
                        .width(Length::FillPortion(1))
                        .name(r.label.clone())
                        .class(cosmic::theme::Button::Image)
                        .padding(spacing.space_xxxs)
                        .on_press_maybe(v.can_assign.then(|| Message::ApplyRecent(r.id.clone()))),
                    text::body(r.label.clone()),
                    tooltip::Position::Top,
                ));
            }
            content = content
                .push(text::heading("Recent wallpapers"))
                .push(recents);
        }

        content = content.push(
            crate::widgets::wide_button("Manage wallpapers", cosmic::theme::Button::Standard)
                .on_press(Message::Open(View::Library)),
        );

        self.core
            .applet
            .popup_container(widget::scrollable(content.padding(spacing.space_s)))
            .into()
    }
}

/// A poster, or a placeholder while loading, failed or absent.
fn poster_box<'a>(slot: Option<&Slot>, loading: bool, height: Length) -> Element<'a, Message> {
    match slot {
        Some(Slot::Ready(handle)) => widget::image(handle.clone())
            .content_fit(cosmic::iced::ContentFit::Contain)
            .width(Length::Fill)
            .height(height)
            .into(),
        _ => container(
            widget::icon::from_name(if loading {
                "content-loading-symbolic"
            } else {
                "image-x-generic-symbolic"
            })
            .size(32),
        )
        .center(Length::Fill)
        .height(height)
        .class(cosmic::theme::Container::Card)
        .into(),
    }
}

/// Replaces an animation control that cannot be used now.
fn disabled<'a>() -> Element<'a, Message> {
    container(text::caption("Not available for the current wallpaper")).into()
}

impl cosmic::Application for Applet {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = crate::APPLET_APP_ID;

    fn init(core: Core, _flags: ()) -> (Self, Task<Message>) {
        (
            Self {
                core,
                popup: None,
                client: None,
                snapshot: Snapshot::default(),
                selection: Selection::default(),
                pending: Pending::default(),
                speed: Settle::default(),
                library: Gallery::default(),
                posters: Posters::default(),
                notice: None,
                target_labels: Vec::new(),
                target_values: Vec::new(),
            },
            Task::none(),
        )
    }

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        service::subscription().map(Message::Bus)
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TogglePopup => {
                if let Some(id) = self.popup.take() {
                    self.posters.clear();
                    return cosmic::surface::surface_task(cosmic::surface::action::destroy_popup(
                        id,
                    ));
                }
                let open = cosmic::surface::surface_task(cosmic::surface::action::app_popup(
                    |_: &Applet| cosmic::surface::action::LiveSettings::default(),
                    |app: &mut Applet| {
                        let id = window::Id::unique();
                        app.popup = Some(id);
                        app.core.applet.get_popup_settings(
                            app.core.main_window_id().unwrap_or(window::Id::RESERVED),
                            id,
                            None,
                            None,
                            None,
                        )
                    },
                    None,
                ));
                return Task::batch([open, self.fetch_status()]);
            }
            Message::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                    // Closing releases preview UI resources, never playback (FR-01).
                    self.posters.clear();
                    self.speed.reset();
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Bus(event) => match event {
                service::Event::Ready(handle) => {
                    self.client = Some(handle);
                    return self.fetch_status();
                }
                service::Event::BusUnavailable => self.lose(Unavailable::NotReachable),
                service::Event::ServiceAppeared => {
                    if let Some(h) = &self.client {
                        h.0.reset();
                    }
                    self.snapshot.reconnecting();
                    return self.fetch_status();
                }
                service::Event::ServiceVanished => self.lose(Unavailable::NotReachable),
                service::Event::StateChanged => return self.fetch_status(),
                service::Event::ImportJobChanged(_) => {}
            },
            Message::Status(Ok(status)) => {
                let accepted = self.snapshot.accept(status);
                if self
                    .selection
                    .reconcile(self.snapshot.status().expect("accepted"))
                    == Reconciled::FellBackToDefault
                {
                    self.speed.reset();
                }
                self.refresh_target_choices();
                let mut tasks = Vec::new();
                match accepted {
                    Accepted::NewEpoch => {
                        self.library.clear();
                        self.posters.clear();
                    }
                    Accepted::NewRevision | Accepted::Unchanged | Accepted::Incompatible => {}
                }
                if matches!(accepted, Accepted::NewEpoch | Accepted::NewRevision) {
                    let revision = self.snapshot.status().expect("accepted").revision.clone();
                    let request = self.library.restart(revision);
                    tasks.push(self.list_page(&request));
                }
                if let Accepted::Incompatible = accepted {
                    self.pending.clear();
                }
                tasks.push(self.fetch_visible_posters());
                return Task::batch(tasks);
            }
            Message::Status(Err(Failure::Unavailable(reason))) => self.lose(reason),
            Message::Status(Err(Failure::Service(e))) => self.notice = Some(errors::describe(&e)),
            Message::Retry => {
                if let Some(h) = &self.client {
                    h.0.reset();
                }
                self.snapshot.reconnecting();
                self.notice = None;
                return self.fetch_status();
            }
            Message::SelectTarget(index) => {
                if let Some(target) = self.target_values.get(index).cloned() {
                    self.selection.select(target);
                    self.speed.reset();
                    return self.fetch_visible_posters();
                }
            }
            Message::PlayPause(mode) => {
                let target = self.selection.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.set_playback(&rev, target, Some(mode), None, None).await
                });
            }
            Message::SpeedChanged(raw) => {
                let generation = self.speed.change(settle::snap_speed(raw));
                return cosmic::task::future(async move {
                    tokio::time::sleep(SETTLE_AFTER).await;
                    Message::SpeedIdle(generation)
                });
            }
            Message::SpeedReleased => {
                let value = self.speed.release(self.confirmed_speed());
                return self.send_speed(value);
            }
            Message::SpeedIdle(generation) => {
                let value = self.speed.idle(generation, self.confirmed_speed());
                return self.send_speed(value);
            }
            Message::FpsSelected(index) => {
                let Some(fps) = Fps::VALUES.get(index).copied().and_then(Fps::new) else {
                    return Task::none();
                };
                let target = self.selection.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.set_playback(&rev, target, None, None, Some(fps)).await
                });
            }
            Message::ApplyRecent(id) => {
                let target = self.selection.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.apply(&rev, target, &id, None).await
                });
            }
            Message::Done(scope, result) => {
                self.pending.end(&scope);
                self.speed.reset();
                match result {
                    Ok(_) => {}
                    Err(Failure::Unavailable(reason)) => {
                        self.lose(reason);
                        return Task::none();
                    }
                    Err(Failure::Service(e)) => self.notice = Some(errors::describe(&e)),
                }
                // Success or a service error: show the confirmed state (Conflict refreshes;
                // nothing is retried automatically).
                return self.fetch_status();
            }
            Message::Page(run, Ok(page)) => {
                if let Some(next) = self.library.on_page(run, page) {
                    return self.list_page(&next);
                }
            }
            Message::Page(run, Err(Failure::Service(e))) => {
                if let Some(next) = self.library.on_conflict(run, e.current_revision.clone()) {
                    return self.list_page(&next);
                }
            }
            Message::Page(run, Err(Failure::Unavailable(_))) => self.library.on_failure(run),
            Message::Poster(id, size, result) => {
                if self.popup.is_some() {
                    self.posters.store(id, size, result.ok());
                }
            }
            Message::Open(view) => {
                let args = launch::Args {
                    target: self.selection.target().clone(),
                    view,
                };
                if launch::open_library(&args).is_err() {
                    self.notice = Some(
                        "The wallpaper library could not be opened. Check that it is installed."
                            .to_owned(),
                    );
                }
            }
            Message::DismissNotice => self.notice = None,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        self.core
            .applet
            .icon_button(PANEL_ICON)
            .on_press_down(Message::TogglePopup)
            .into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, Message> {
        self.view_popup()
    }
}
