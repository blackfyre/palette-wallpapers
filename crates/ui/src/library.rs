//! The library and settings window (FR-02, OpenSpec change `add-library-window`).
//!
//! A separate native libcosmic application window. The service is authoritative: the window
//! holds the last confirmed snapshot, the gallery listing, a per-target Apply draft and one
//! bounded preview. Selection and preview never apply anything; Apply is explicit.

use std::sync::Arc;

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, Size};
use cosmic::widget::{self, button, column, container, row, text, tooltip};
use cosmic::{ApplicationExt, Element};
use ipc_contract::dbus::{CallError, Client};
use ipc_contract::error::ErrorCode;
use ipc_contract::ids::{JobId, OutputId, PreviewId, WallpaperId};
use ipc_contract::responses::{Job, Status, Wallpaper, WallpaperPage};
use ipc_contract::values::{
    AssetType, Availability, Field, Fps, ImportKind, PlaybackMode, Revision, Scaling, Sort, Source,
    SpeedMilli, Target,
};
use ipc_contract::wire::Frame;
use ui_state::draft::{Draft, TargetChange};
use ui_state::errors;
use ui_state::gallery::{self, Gallery, PageRequest};
use ui_state::import::{Import, Outcome};
use ui_state::pending::{Pending, Scope};
use ui_state::preview::{self, Preview, PreviewCall};
use ui_state::removal::{self, Confirmation};
use ui_state::settle::{self, SETTLE_AFTER, Settle};
use ui_state::snapshot::{Accepted, Connection, Snapshot, Unavailable};
use ui_state::targets::{self, Reconciled};

use crate::launch::{Args, View};
use crate::poster::{self, BoxSize, Posters, Slot};
use crate::service::{self, CallResult, Failure, Handle};

/// Width at which gallery and detail sit side by side.
const TWO_COLUMN_MIN_WIDTH: f32 = 760.0;
/// Thumbnails per gallery page on screen.
const THUMBS_PER_PAGE: usize = 24;
/// Gallery thumbnail box.
const THUMB: BoxSize = BoxSize {
    width: 192,
    height: 108,
};

const SCALING: [Scaling; 4] = [
    Scaling::Fill,
    Scaling::Fit,
    Scaling::Centre,
    Scaling::IntegerFit,
];
const SCALING_LABELS: [&str; 4] = ["Fill", "Fit", "Centre", "Integer fit"];
const MODES: [PlaybackMode; 3] = [
    PlaybackMode::Playing,
    PlaybackMode::Paused,
    PlaybackMode::Static,
];
const MODE_LABELS: [&str; 3] = ["Playing", "Paused", "Static"];
const FPS_LABELS: [&str; 5] = ["5 FPS", "10 FPS", "15 FPS", "30 FPS", "60 FPS"];
const SORT_LABELS: [&str; 2] = ["Title A–Z", "Title Z–A"];

/// Runs the window.
///
/// # Errors
/// When the window cannot be created.
pub fn run(args: Args) -> cosmic::iced::Result {
    let settings = cosmic::app::Settings::default().size(Size::new(1000.0, 720.0));
    cosmic::app::run::<Library>(settings, args)
}

/// A confirmation dialog.
#[derive(Clone, Debug)]
enum Dialog {
    Remove(Confirmation),
    DiscardDraft,
}

/// Window state.
pub struct Library {
    core: Core,
    client: Option<Handle>,
    snapshot: Snapshot,
    pending: Pending,
    view: View,
    draft: Draft,
    gallery: Gallery,
    page: usize,
    selected: Option<WallpaperId>,
    preview: Preview,
    import: Import,
    posters: Posters,
    dialog: Option<Dialog>,
    notice: Option<String>,
    speed: Settle,
    target_labels: Vec<String>,
    target_values: Vec<Target>,
    width: f32,
}

/// Window messages.
#[derive(Clone, Debug)]
pub enum Message {
    /// Bus hint.
    Bus(service::Event),
    /// GetStatus replied.
    Status(CallResult<Status>),
    /// Retry pressed.
    Retry,
    /// Switch between library and settings.
    ShowView(View),
    /// Target selector changed.
    SelectTarget(usize),
    /// Discard the dirty draft and change target.
    ConfirmDiscard,
    /// Keep the draft.
    CancelDialog,
    /// Sort changed.
    SelectSort(usize),
    /// A page of the listing replied.
    Page(u64, CallResult<WallpaperPage>),
    /// Gallery page on screen.
    GalleryPage(usize),
    /// Gallery entry clicked: selection only.
    Select(WallpaperId),
    /// A poster replied.
    Poster(WallpaperId, BoxSize, CallResult<Frame>),
    /// Draft scaling chosen.
    DraftScaling(usize),
    /// Draft playback mode chosen.
    DraftMode(usize),
    /// Apply pressed.
    Apply,
    /// Apply replied.
    Applied(CallResult<Revision>),
    /// Remove pressed: build the confirmation.
    AskRemove,
    /// Removal confirmed.
    ConfirmRemove,
    /// Remove hit a Conflict: the refreshed status and a new confirmation.
    RemoveReconfirm(Status, Confirmation),
    /// Fetch the status again.
    Refresh,
    /// Remove replied.
    Removed(WallpaperId, CallResult<Revision>),
    /// Use COSMIC background pressed.
    RestoreNative,
    /// Reset display overrides pressed.
    ResetOverrides,
    /// Forget a retained disconnected display.
    Forget(OutputId),
    /// Settings: playback mode.
    SetMode(usize),
    /// Settings: speed slider moved.
    SpeedChanged(u32),
    /// Settings: speed released.
    SpeedReleased,
    /// Settings: speed idle timer.
    SpeedIdle(u64),
    /// Settings: frame cap.
    SetFps(usize),
    /// Settings: scaling.
    SetScaling(usize),
    /// Retry presentation of the selected target.
    RetryTarget,
    /// A settings mutation replied.
    Done(Scope, CallResult<Revision>),
    /// Import pressed.
    PickImport(ImportKind),
    /// The picker returned a path, or `None` when cancelled or unusable.
    Picked(ImportKind, Option<Result<String, &'static str>>),
    /// StartImport replied.
    ImportStarted(CallResult<JobId>),
    /// Poll timer for the import job.
    PollJob,
    /// GetImportJob or CancelImport replied.
    JobUpdate(CallResult<Job>),
    /// Cancel pressed.
    CancelImport,
    /// Preview: BeginPreview replied.
    PreviewBegun(u64, CallResult<PreviewId>),
    /// Preview: frame timer.
    PreviewTick,
    /// Preview: GetPreviewFrame replied.
    PreviewFrame(PreviewId, CallResult<Option<Frame>>),
    /// Preview: EndPreview replied (ignored).
    PreviewEnded,
    /// Export diagnostics pressed.
    ExportDiagnostics,
    /// Export finished.
    Exported(Result<(), String>),
    /// Dismiss the notice.
    DismissNotice,
}

impl Library {
    fn target(&self) -> &Target {
        self.draft.target()
    }

    fn status(&self) -> Option<&Status> {
        self.snapshot.status()
    }

    fn connected(&self) -> bool {
        self.snapshot.can_mutate()
    }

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

    fn list_page(&self, request: &PageRequest) -> Task<Message> {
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
        if !self.posters.request(id, size) {
            return Task::none();
        }
        let id = id.clone();
        let key = id.clone();
        service::call(
            &h,
            move |c: Arc<Client>| async move { c.get_poster(&id, size.width, size.height).await },
            move |res| Message::Poster(key, size, res),
        )
    }

    fn visible_entries(&self) -> &[Wallpaper] {
        let entries = self.gallery.entries();
        let start = (self.page * THUMBS_PER_PAGE).min(entries.len());
        let end = (start + THUMBS_PER_PAGE).min(entries.len());
        &entries[start..end]
    }

    fn fetch_visible_posters(&mut self) -> Task<Message> {
        let mut wanted: Vec<(WallpaperId, BoxSize)> = self
            .visible_entries()
            .iter()
            .map(|w| (w.id.clone(), THUMB))
            .collect();
        if let Some(id) = &self.selected {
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
        let choices = self.status().map(targets::choices).unwrap_or_default();
        self.target_labels = choices.iter().map(|c| c.label.clone()).collect();
        self.target_values = choices.into_iter().map(|c| c.target).collect();
    }

    fn run_preview_calls(&self, calls: Vec<PreviewCall>) -> Task<Message> {
        let Some(h) = &self.client else {
            return Task::none();
        };
        Task::batch(
            calls
                .into_iter()
                .map(|call| match call {
                    PreviewCall::Begin { wallpaper, token } => service::call(
                        h,
                        move |c: Arc<Client>| async move { c.begin_preview(&wallpaper).await },
                        move |res| Message::PreviewBegun(token, res),
                    ),
                    PreviewCall::Frame {
                        preview,
                        after_sequence,
                    } => {
                        let key = preview.clone();
                        service::call(
                            h,
                            move |c: Arc<Client>| async move {
                                c.get_preview_frame(&preview, after_sequence).await
                            },
                            move |res| Message::PreviewFrame(key, res),
                        )
                    }
                    PreviewCall::End(preview) => service::call(
                        h,
                        move |c: Arc<Client>| async move { c.end_preview(&preview).await },
                        |_| Message::PreviewEnded,
                    ),
                })
                .collect::<Vec<_>>(),
        )
    }

    /// Opens or closes the preview after a selection, capability or connection change.
    fn sync_preview(&mut self) -> Task<Message> {
        let allowed = self.connected()
            && self.view == View::Library
            && self
                .status()
                .is_some_and(|s| s.capabilities.animated_preview)
            && self
                .selected
                .as_ref()
                .and_then(|id| self.gallery.get(id))
                .is_some_and(preview::animatable);
        if allowed && self.preview.wallpaper() == self.selected.as_ref() {
            return Task::none();
        }
        let calls = if allowed {
            self.preview.open(self.selected.clone(), true)
        } else {
            self.preview.close()
        };
        self.run_preview_calls(calls)
    }

    fn mutate<F>(
        &mut self,
        scope: Scope,
        run: impl FnOnce(Arc<Client>, Revision) -> F + Send + 'static,
    ) -> Task<Message>
    where
        F: Future<Output = Result<Revision, CallError>> + Send + 'static,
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

    fn lose(&mut self, reason: Unavailable) -> Task<Message> {
        self.snapshot.lose(reason);
        self.pending.clear();
        self.import.on_disconnect();
        self.speed.reset();
        let calls = self.preview.close();
        drop(calls); // The service closes previews of a vanished peer; nothing to send.
        Task::none()
    }

    fn handle_failure(&mut self, failure: Failure) -> Task<Message> {
        match failure {
            Failure::Unavailable(reason) => self.lose(reason),
            Failure::Service(e) => {
                self.notice = Some(errors::describe(&e));
                self.fetch_status()
            }
        }
    }

    fn change_target(&mut self, target: Target) -> Task<Message> {
        match self.draft.request_target_change(target) {
            TargetChange::Changed => {
                self.speed.reset();
                Task::none()
            }
            TargetChange::NeedsConfirmation(_) => {
                self.dialog = Some(Dialog::DiscardDraft);
                Task::none()
            }
        }
    }

    fn confirmed_speed(&self) -> u32 {
        self.status()
            .and_then(|s| targets::presented_profile(s, self.target()))
            .map_or(1000, |p| p.playback.speed_milli.get())
    }

    fn send_speed(&mut self, value: Option<u32>) -> Task<Message> {
        let Some(speed) = value.and_then(SpeedMilli::new) else {
            return Task::none();
        };
        let target = self.target().clone();
        self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
            c.set_playback(&rev, target, None, Some(speed), None).await
        })
    }

    // ---- views ------------------------------------------------------------------------

    fn header(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let selected = self.target_values.iter().position(|t| t == self.target());
        let target: Element<'_, Message> = if self.target_values.is_empty() {
            text::body(targets::target_label(self.status(), self.target())).into()
        } else {
            widget::dropdown(
                self.target_labels.as_slice(),
                selected,
                Message::SelectTarget,
            )
            .into()
        };
        let sort = widget::dropdown(
            &SORT_LABELS[..],
            Some(usize::from(self.gallery.sort() == Sort::TitleDesc)),
            Message::SelectSort,
        );
        let mut controls = row![text::body("Target"), target]
            .spacing(spacing.space_xs)
            .align_y(Alignment::Center);
        if self.view == View::Library {
            controls = controls
                .push(widget::space::horizontal().width(Length::Fixed(f32::from(spacing.space_m))))
                .push(text::body("Sort"))
                .push(sort);
        }
        let mut col = column![controls.wrap()].spacing(spacing.space_xs);

        if let Connection::Unavailable(reason) = self.snapshot.connection() {
            col = col.push(banner(
                errors::unavailable(reason),
                Some(button::standard("Retry").on_press(Message::Retry).into()),
            ));
        }
        if let Some(label) = self.import.state_label() {
            let mut r = row![text::body(label)]
                .spacing(spacing.space_xs)
                .align_y(Alignment::Center);
            if let Some(p) = self.import.progress() {
                r = r.push(widget::progress_bar::determinate_linear(p).width(Length::Fixed(200.0)));
            }
            if self.import.can_cancel() {
                r = r.push(button::standard("Cancel import").on_press(Message::CancelImport));
            }
            col = col.push(
                container(r)
                    .class(cosmic::theme::Container::Card)
                    .padding(spacing.space_xs),
            );
        }
        if let Some(notice) = &self.notice {
            col = col.push(banner(
                notice,
                Some(
                    tooltip(
                        button::icon(widget::icon::from_name("window-close-symbolic"))
                            .name("Dismiss message")
                            .on_press(Message::DismissNotice),
                        text::body("Dismiss message"),
                        tooltip::Position::Bottom,
                    )
                    .into(),
                ),
            ));
        }
        col.into()
    }

    fn applied_id(&self) -> Option<&WallpaperId> {
        match &targets::presented_profile(self.status()?, self.target())?.source {
            Source::Managed(id) => Some(id),
            Source::Native => None,
        }
    }

    fn gallery_view(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        if !self.gallery.is_loaded() {
            let label = if self.gallery.is_loading() {
                "Loading the library…"
            } else {
                "The library is not loaded."
            };
            return container(text::body(label)).padding(spacing.space_m).into();
        }
        if self.gallery.entries().is_empty() {
            return column![
                text::title4("No wallpapers yet"),
                text::body(
                    "Import an image or a scene folder. Until then the COSMIC background is used."
                ),
                row![
                    button::suggested("Import file…").on_press_maybe(
                        self.can_import()
                            .then_some(Message::PickImport(ImportKind::File))
                    ),
                    button::standard("Import scene folder…").on_press_maybe(
                        self.can_import()
                            .then_some(Message::PickImport(ImportKind::Folder))
                    ),
                ]
                .spacing(spacing.space_xs),
            ]
            .spacing(spacing.space_s)
            .padding(spacing.space_m)
            .into();
        }
        let applied = self.applied_id();
        let mut items: Vec<Element<'_, Message>> = Vec::new();
        for entry in self.visible_entries() {
            let is_applied = applied == Some(&entry.id);
            let is_selected = self.selected.as_ref() == Some(&entry.id);
            let face = poster_box(
                self.posters.get(&entry.id, THUMB),
                Length::Fixed(160.0),
                Length::Fixed(90.0),
            );
            let mut caption = row![text::caption(entry.title.clone()).width(Length::Fill)]
                .spacing(spacing.space_xxxs);
            if is_applied {
                caption = caption.push(text::caption("Applied"));
            }
            if entry.availability != Availability::Available {
                caption = caption.push(text::caption("Unavailable"));
            }
            let mut name = entry.title.clone();
            if is_applied {
                name.push_str(", applied to this target");
            }
            if is_selected {
                name.push_str(", selected");
            }
            items.push(
                button::custom(
                    column![face, caption]
                        .spacing(spacing.space_xxxs)
                        .width(Length::Fixed(160.0)),
                )
                .name(name)
                .selected(is_selected)
                .class(cosmic::theme::Button::Image)
                .padding(spacing.space_xxxs)
                .on_press(Message::Select(entry.id.clone()))
                .into(),
            );
        }
        let pages = self.gallery.entries().len().div_ceil(THUMBS_PER_PAGE);
        let mut col = column![
            widget::flex_row(items)
                .row_spacing(spacing.space_xs)
                .column_spacing(spacing.space_xs)
        ]
        .spacing(spacing.space_s);
        if pages > 1 {
            col = col.push(
                row![
                    button::standard("Previous").on_press_maybe(
                        (self.page > 0).then(|| Message::GalleryPage(self.page - 1))
                    ),
                    text::body(format!("Page {} of {pages}", self.page + 1)),
                    button::standard("Next").on_press_maybe(
                        (self.page + 1 < pages).then(|| Message::GalleryPage(self.page + 1))
                    ),
                ]
                .spacing(spacing.space_xs)
                .align_y(Alignment::Center),
            );
        }
        col.into()
    }

    fn detail_view(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let Some(entry) = self.selected.as_ref().and_then(|id| self.gallery.get(id)) else {
            return container(text::body("Select a wallpaper to see its details."))
                .padding(spacing.space_m)
                .into();
        };
        let preview: Element<'_, Message> = match self.preview.frame() {
            Some(frame) => widget::image(poster::handle(frame.clone()))
                .content_fit(cosmic::iced::ContentFit::Contain)
                .width(Length::Fill)
                .height(Length::Fixed(240.0))
                .into(),
            None => poster_box(
                self.posters.get(&entry.id, poster::LARGE),
                Length::Fill,
                Length::Fixed(240.0),
            ),
        };
        let preview_label = if self.preview.frame().is_some() {
            "Animated preview"
        } else if self
            .status()
            .is_some_and(|s| !s.capabilities.animated_preview)
        {
            "Still poster (animated preview not available)"
        } else {
            "Still poster"
        };
        let types: Vec<&str> = entry
            .asset_types
            .iter()
            .map(|t| match t {
                AssetType::Image => "Image",
                AssetType::Indexed => "Indexed PNG",
                AssetType::Apng => "APNG",
            })
            .collect();
        let availability = match entry.availability {
            Availability::Available => "Available",
            Availability::Missing => "Unavailable: files are missing. Reimport or remove it.",
            Availability::Invalid => {
                "Unavailable: the files are no longer valid. Reimport or remove it."
            }
            Availability::ResourceUnavailable => "Unavailable: not enough resources to show it.",
        };
        let profile = self
            .status()
            .and_then(|s| targets::presented_profile(s, self.target()));
        let scaling = self.draft.scaling().or(profile.map(|p| p.scaling));
        let mode = self.draft.mode().or(profile.map(|p| p.playback.mode));
        let blocked = Draft::blocked_by_desktop(
            entry,
            self.status().is_some_and(|s| s.capabilities.gpu_animation),
        );
        let can_apply = !blocked
            && self.draft.can_apply(
                entry.availability,
                self.connected(),
                self.pending.is_pending(self.target()),
            );

        let mut col = column![
            preview,
            text::caption(preview_label),
            text::title4(entry.title.clone()),
        ]
        .spacing(spacing.space_xs);
        if let Some(author) = &entry.author {
            col = col.push(text::body(format!("By {author}")));
        }
        if let Some(licence) = &entry.license {
            col = col.push(text::body(format!("Licence: {licence}")));
        }
        col = col
            .push(text::body(types.join(" · ")))
            .push(text::body(availability))
            .push(
                row![
                    text::body("Scaling").width(Length::Fill),
                    widget::dropdown(
                        &SCALING_LABELS[..],
                        scaling.and_then(|s| SCALING.iter().position(|x| *x == s)),
                        Message::DraftScaling
                    ),
                ]
                .align_y(Alignment::Center),
            );
        // A still has nothing to play, so its playback mode is not offered.
        if preview::has_animation(entry) {
            col = col.push(
                row![
                    text::body("Playback").width(Length::Fill),
                    widget::dropdown(
                        &MODE_LABELS[..],
                        mode.and_then(|m| MODES.iter().position(|x| *x == m)),
                        Message::DraftMode
                    ),
                ]
                .align_y(Alignment::Center),
            );
        }
        if self.draft.is_dirty() {
            col = col.push(text::caption(
                "Edited settings are applied together with the wallpaper.",
            ));
        }
        if blocked {
            col = col.push(text::caption(
                "Animated wallpapers cannot play on the desktop yet, so this one cannot be applied.",
            ));
        }
        col = col
            .push(
                crate::widgets::wide_button("Apply wallpaper", cosmic::theme::Button::Suggested)
                    .on_press_maybe(can_apply.then_some(Message::Apply)),
            )
            .push(
                crate::widgets::wide_button(
                    "Remove from library",
                    cosmic::theme::Button::Destructive,
                )
                .on_press_maybe(
                    (self.connected() && !self.pending.any()).then_some(Message::AskRemove),
                ),
            );
        col.into()
    }

    fn footer(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let live = self.connected() && !self.pending.is_pending(self.target());
        let is_display = matches!(self.target(), Target::Display(_));
        row![
            button::standard("Use COSMIC background")
                .on_press_maybe(live.then_some(Message::RestoreNative)),
            widget::space::horizontal(),
            button::standard("Reset display overrides")
                .on_press_maybe((live && is_display).then_some(Message::ResetOverrides)),
        ]
        .spacing(spacing.space_xs)
        .into()
    }

    fn library_view(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let gallery = widget::scrollable(container(self.gallery_view()).padding(spacing.space_xxs));
        let detail = widget::scrollable(container(self.detail_view()).padding(spacing.space_xxs));
        let body: Element<'_, Message> = if self.width >= TWO_COLUMN_MIN_WIDTH {
            row![
                container(gallery).width(Length::FillPortion(3)),
                container(detail).width(Length::FillPortion(2)),
            ]
            .spacing(spacing.space_m)
            .height(Length::Fill)
            .into()
        } else {
            // Stacked: one scrollable column, so every control stays reachable.
            widget::scrollable(
                column![
                    self.gallery_view(),
                    widget::divider::horizontal::default(),
                    self.detail_view()
                ]
                .spacing(spacing.space_m),
            )
            .height(Length::Fill)
            .into()
        };
        column![self.header(), body, self.footer()]
            .spacing(spacing.space_s)
            .padding(spacing.space_m)
            .into()
    }

    fn settings_view(&self) -> Element<'_, Message> {
        let spacing = cosmic::theme::spacing();
        let mut sections: Vec<Element<'_, Message>> = vec![self.header()];
        let live = self.connected() && !self.pending.is_pending(self.target());

        if let Some(status) = self.status() {
            let profile = targets::presented_profile(status, self.target());
            let overrides = targets::overrides(status, self.target());
            let mark = |field: Field| -> &'static str {
                let set = overrides.is_some_and(|o| match field {
                    Field::Source => o.source.is_some(),
                    Field::Mode => o.mode.is_some(),
                    Field::SpeedMilli => o.speed_milli.is_some(),
                    Field::Fps => o.fps.is_some(),
                    Field::Scaling => o.scaling.is_some(),
                });
                match (self.target(), set) {
                    (Target::Default, _) => "",
                    (Target::Display(_), true) => " (set for this display)",
                    (Target::Display(_), false) => " (inherited from default)",
                }
            };
            if let Some(p) = profile {
                let speed = self.speed.shown(p.playback.speed_milli.get());
                let mut section =
                    widget::settings::section().title("Playback and scaling for this target");
                section = section
                    .add(widget::settings::item(
                        format!("Playback mode{}", mark(Field::Mode)),
                        widget::dropdown(
                            &MODE_LABELS[..],
                            MODES.iter().position(|m| *m == p.playback.mode),
                            Message::SetMode,
                        ),
                    ))
                    .add(widget::settings::item(
                        format!(
                            "Animation speed {}{}",
                            settle::speed_label(speed),
                            mark(Field::SpeedMilli)
                        ),
                        widget::slider(
                            settle::SPEED_MIN..=settle::SPEED_MAX,
                            speed,
                            Message::SpeedChanged,
                        )
                        .step(settle::SPEED_STEP)
                        .on_release(Message::SpeedReleased)
                        .width(Length::Fixed(220.0)),
                    ))
                    .add(widget::settings::item(
                        format!("Frame limit{}", mark(Field::Fps)),
                        widget::dropdown(
                            &FPS_LABELS[..],
                            Fps::VALUES.iter().position(|f| *f == p.playback.fps.get()),
                            Message::SetFps,
                        ),
                    ))
                    .add(widget::settings::item(
                        format!("Scaling{}", mark(Field::Scaling)),
                        widget::dropdown(
                            &SCALING_LABELS[..],
                            SCALING.iter().position(|s| *s == p.scaling),
                            Message::SetScaling,
                        ),
                    ));
                if !live {
                    section = section.add(widget::settings::item_row(vec![
                        text::caption(
                            "Changes are possible while the service is connected and idle.",
                        )
                        .into(),
                    ]));
                }
                sections.push(section.into());
            }

            let caps = status.capabilities;
            let yes_no = |b: bool| if b { "Available" } else { "Not available" };
            let reduced = match status.reduced_motion_enabled {
                Some(true) => "On",
                Some(false) => "Off",
                None => "Not reported",
            };
            let mut section = widget::settings::section().title("Capabilities and status");
            section = section
                .add(widget::settings::item(
                    "Native COSMIC background",
                    text::body(yes_no(caps.native_integration)),
                ))
                .add(widget::settings::item(
                    "Animated wallpapers on the desktop",
                    text::body(yes_no(caps.gpu_animation)),
                ))
                .add(widget::settings::item(
                    "Animated preview in this window",
                    text::body(yes_no(caps.animated_preview)),
                ))
                .add(widget::settings::item(
                    "Visibility notifications",
                    text::body(yes_no(caps.visibility_notifications)),
                ))
                .add(widget::settings::item(
                    "Reduced-motion signal",
                    text::body(yes_no(caps.reduced_motion_signal)),
                ))
                .add(widget::settings::item(
                    "Reduced motion",
                    text::body(reduced),
                ));
            if !caps.gpu_animation {
                section = section.add(widget::settings::item_row(vec![
                    text::caption(ui_state::popup::DESKTOP_ANIMATION_UNAVAILABLE).into(),
                ]));
            }
            if let Some(e) = &status.service_error {
                section = section.add(widget::settings::item(
                    "Service error",
                    text::body(errors::describe(e)),
                ));
            }
            for output in status.outputs.iter().filter(|o| o.connected) {
                let state = format!("{:?}", output.presentation_state);
                let mut line = state;
                if let Some(e) = &output.error {
                    line = format!("{line}: {}", errors::describe(e));
                }
                section = section.add(widget::settings::item(
                    targets::display_label(output),
                    text::body(line),
                ));
            }
            section = section.add(widget::settings::item_row(vec![
                button::standard("Retry this target")
                    .on_press_maybe(self.connected().then_some(Message::RetryTarget))
                    .into(),
                button::standard("Export diagnostics…")
                    .on_press(Message::ExportDiagnostics)
                    .into(),
            ]));
            sections.push(section.into());

            let retained: Vec<_> = targets::disconnected(status).collect();
            if !retained.is_empty() {
                let mut section =
                    widget::settings::section().title("Disconnected displays with saved settings");
                for output in retained {
                    let o = &output.overrides;
                    let mut fields = Vec::new();
                    if let Some(s) = &o.source {
                        fields.push(match s {
                            Source::Native => "wallpaper: COSMIC background".to_owned(),
                            Source::Managed(id) => format!(
                                "wallpaper: {}",
                                self.gallery.title(id).unwrap_or("library entry")
                            ),
                        });
                    }
                    if let Some(m) = o.mode {
                        fields.push(format!(
                            "mode: {}",
                            MODE_LABELS[MODES.iter().position(|x| *x == m).unwrap_or(0)]
                        ));
                    }
                    if let Some(s) = o.speed_milli {
                        fields.push(format!("speed: {}", settle::speed_label(s.get())));
                    }
                    if let Some(f) = o.fps {
                        fields.push(format!("frame limit: {} FPS", f.get()));
                    }
                    if let Some(s) = o.scaling {
                        fields.push(format!(
                            "scaling: {}",
                            SCALING_LABELS[SCALING.iter().position(|x| *x == s).unwrap_or(0)]
                        ));
                    }
                    let summary = if fields.is_empty() {
                        "no saved settings".to_owned()
                    } else {
                        fields.join(", ")
                    };
                    section = section.add(widget::settings::item(
                        format!("{}: {summary}", targets::display_label(output)),
                        button::standard("Forget").on_press_maybe(
                            self.connected().then(|| Message::Forget(output.id.clone())),
                        ),
                    ));
                }
                sections.push(section.into());
            }
        }
        sections.push(self.footer());
        widget::scrollable(
            column(sections)
                .spacing(spacing.space_m)
                .padding(spacing.space_m),
        )
        .into()
    }

    fn can_import(&self) -> bool {
        self.connected() && !self.import.is_busy()
    }
}

fn banner<'a>(message: &str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let spacing = cosmic::theme::spacing();
    let mut r = row![text::body(message.to_owned()).width(Length::Fill)]
        .spacing(spacing.space_xs)
        .align_y(Alignment::Center);
    if let Some(a) = action {
        r = r.push(a);
    }
    container(r)
        .class(cosmic::theme::Container::Card)
        .padding(spacing.space_xs)
        .into()
}

fn poster_box<'a>(slot: Option<&Slot>, width: Length, height: Length) -> Element<'a, Message> {
    match slot {
        Some(Slot::Ready(handle)) => widget::image(handle.clone())
            .content_fit(cosmic::iced::ContentFit::Contain)
            .width(width)
            .height(height)
            .into(),
        _ => container(widget::icon::from_name("image-x-generic-symbolic").size(32))
            .center_x(width)
            .center_y(height)
            .class(cosmic::theme::Container::Card)
            .into(),
    }
}

/// Redacted local diagnostics: no paths, artwork, titles or serial numbers (handover §5).
#[must_use]
pub fn diagnostics_text(status: Option<&Status>, connection: &Connection) -> String {
    use std::fmt::Write;
    let mut out = String::from(
        "Palette Wallpapers diagnostics (local export: no paths, artwork, titles or serial numbers)\n",
    );
    let _ = writeln!(out, "Connection: {connection:?}");
    let Some(s) = status else {
        out.push_str("No service status.\n");
        return out;
    };
    let _ = writeln!(out, "API: {}.{}", s.api_major, s.api_minor);
    let _ = writeln!(
        out,
        "Revision: {} (epoch {})",
        s.revision.number, s.revision.epoch
    );
    let _ = writeln!(out, "Capabilities: {:?}", s.capabilities);
    let _ = writeln!(out, "Reduced motion: {:?}", s.reduced_motion_enabled);
    if let Some(e) = &s.service_error {
        let _ = writeln!(out, "Service error: {} reference {}", e.code, e.reference);
    }
    let source = |src: &Source| match src {
        Source::Native => "native".to_owned(),
        Source::Managed(id) => format!("managed {id}"),
    };
    let p = &s.default_profile;
    let _ = writeln!(
        out,
        "Default profile: source {}, mode {}, speed {}, fps {}, scaling {}",
        source(&p.source),
        p.playback.mode,
        p.playback.speed_milli.get(),
        p.playback.fps.get(),
        p.scaling
    );
    for o in &s.outputs {
        let _ = write!(
            out,
            "Output {}: connected {}, presentation {}, effective source {}",
            o.connector,
            o.connected,
            o.presentation_state,
            source(&o.effective_profile.source)
        );
        if let Some(e) = &o.error {
            let _ = write!(out, ", error {} reference {}", e.code, e.reference);
        }
        out.push('\n');
    }
    let _ = writeln!(out, "Recents: {}", s.recents.len());
    out
}

impl cosmic::Application for Library {
    type Executor = cosmic::executor::Default;
    type Flags = Args;
    type Message = Message;
    const APP_ID: &'static str = crate::LIBRARY_APP_ID;

    fn init(core: Core, args: Args) -> (Self, Task<Message>) {
        let mut app = Self {
            core,
            client: None,
            snapshot: Snapshot::default(),
            pending: Pending::default(),
            view: args.view,
            draft: Draft::new(args.target),
            gallery: Gallery::default(),
            page: 0,
            selected: None,
            preview: Preview::default(),
            import: Import::default(),
            posters: Posters::default(),
            dialog: None,
            notice: None,
            speed: Settle::default(),
            target_labels: Vec::new(),
            target_values: Vec::new(),
            width: 1000.0,
        };
        let title = match app.core.main_window_id() {
            Some(id) => app.set_window_title("Wallpaper library".to_owned(), id),
            None => Task::none(),
        };
        (app, title)
    }

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn header_start(&self) -> Vec<Element<'_, Message>> {
        vec![
            text::heading(match self.view {
                View::Library => "Wallpaper library",
                View::Settings => "Wallpaper settings",
            })
            .into(),
        ]
    }

    fn header_end(&self) -> Vec<Element<'_, Message>> {
        let can_import = self.can_import();
        let (switch_label, switch_icon, switch_to) = match self.view {
            View::Library => ("Settings", "emblem-system-symbolic", View::Settings),
            View::Settings => ("Library", "view-grid-symbolic", View::Library),
        };
        let actions = [
            (
                "Import file…",
                "document-open-symbolic",
                can_import.then_some(Message::PickImport(ImportKind::File)),
            ),
            (
                "Import scene folder…",
                "folder-open-symbolic",
                can_import.then_some(Message::PickImport(ImportKind::Folder)),
            ),
            (
                switch_label,
                switch_icon,
                Some(Message::ShowView(switch_to)),
            ),
        ];
        // Text buttons push the window controls out of a narrow header, so the narrow
        // layout uses named icon buttons with tooltips.
        let narrow = self.width < TWO_COLUMN_MIN_WIDTH;
        actions
            .into_iter()
            .map(|(label, icon, message)| {
                if narrow {
                    tooltip(
                        button::icon(widget::icon::from_name(icon))
                            .name(label)
                            .on_press_maybe(message),
                        text::body(label),
                        tooltip::Position::Bottom,
                    )
                    .into()
                } else {
                    button::standard(label).on_press_maybe(message).into()
                }
            })
            .collect()
    }

    fn on_window_resize(&mut self, _id: cosmic::iced::window::Id, width: f32, _height: f32) {
        self.width = width;
    }

    fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        let mut subs = vec![service::subscription().map(Message::Bus)];
        if self.preview.is_active() {
            subs.push(
                cosmic::iced::time::every(preview::FRAME_INTERVAL).map(|_| Message::PreviewTick),
            );
        }
        if self.import.job().is_some() {
            subs.push(
                cosmic::iced::time::every(ui_state::import::POLL_INTERVAL)
                    .map(|_| Message::PollJob),
            );
        }
        cosmic::iced::Subscription::batch(subs)
    }

    fn dialog(&self) -> Option<Element<'_, Message>> {
        match self.dialog.as_ref()? {
            Dialog::Remove(c) => Some(
                widget::dialog()
                    .title("Remove from library?")
                    .body(c.text.clone())
                    .primary_action(button::destructive("Remove").on_press(Message::ConfirmRemove))
                    .secondary_action(button::standard("Cancel").on_press(Message::CancelDialog))
                    .into(),
            ),
            Dialog::DiscardDraft => Some(
                widget::dialog()
                    .title("Discard edited settings?")
                    .body("The scaling and playback changes for this target have not been applied. Changing the target discards them.")
                    .primary_action(button::destructive("Discard and change target").on_press(Message::ConfirmDiscard))
                    .secondary_action(button::standard("Keep editing").on_press(Message::CancelDialog))
                    .into(),
            ),
        }
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        // The service also closes previews of a vanished peer (handover §4.4).
        let calls = self.preview.close();
        drop(calls);
        None
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Bus(event) => match event {
                service::Event::Ready(h) => {
                    self.client = Some(h);
                    return self.fetch_status();
                }
                service::Event::BusUnavailable | service::Event::ServiceVanished => {
                    return self.lose(Unavailable::NotReachable);
                }
                service::Event::ServiceAppeared => {
                    if let Some(h) = &self.client {
                        h.0.reset();
                    }
                    self.snapshot.reconnecting();
                    return self.fetch_status();
                }
                service::Event::StateChanged => return self.fetch_status(),
                service::Event::ImportJobChanged(id) => {
                    if self.import.job_id() == Some(&id) {
                        return self.update(Message::PollJob);
                    }
                }
            },
            Message::Status(Ok(status)) => {
                let accepted = self.snapshot.accept(status);
                let mut tasks = Vec::new();
                if let Some(s) = self.snapshot.status() {
                    let mut probe = ui_state::targets::Selection::new(self.target().clone());
                    if probe.reconcile(s) == Reconciled::FellBackToDefault {
                        // The display disconnected: return to the default; its overrides stay.
                        self.draft = Draft::new(Target::Default);
                        self.speed.reset();
                    }
                }
                self.refresh_target_choices();
                if accepted == Accepted::NewEpoch {
                    self.gallery.clear();
                    self.posters.clear();
                    let _ = self.preview.close();
                }
                if matches!(accepted, Accepted::NewEpoch | Accepted::NewRevision)
                    && let Some(rev) = self.status().map(|s| s.revision.clone())
                {
                    let request = self.gallery.restart(rev);
                    tasks.push(self.list_page(&request));
                }
                if accepted == Accepted::Incompatible {
                    self.pending.clear();
                }
                // Reattach a running import after a reconnect.
                if self.import.job_id().is_some() {
                    tasks.push(self.update(Message::PollJob));
                }
                tasks.push(self.sync_preview());
                return Task::batch(tasks);
            }
            Message::Status(Err(Failure::Unavailable(reason))) => return self.lose(reason),
            Message::Status(Err(Failure::Service(e))) => self.notice = Some(errors::describe(&e)),
            Message::Retry => {
                if let Some(h) = &self.client {
                    h.0.reset();
                }
                self.snapshot.reconnecting();
                self.notice = None;
                return self.fetch_status();
            }
            Message::ShowView(view) => {
                self.view = view;
                return Task::batch([self.sync_preview(), self.fetch_visible_posters()]);
            }
            Message::SelectTarget(index) => {
                if let Some(t) = self.target_values.get(index).cloned() {
                    return self.change_target(t);
                }
            }
            Message::ConfirmDiscard => {
                self.dialog = None;
                self.draft.confirm_target_change();
                self.speed.reset();
            }
            Message::CancelDialog => {
                self.dialog = None;
                self.draft.cancel_target_change();
            }
            Message::SelectSort(index) => {
                let sort = if index == 1 {
                    Sort::TitleDesc
                } else {
                    Sort::TitleAsc
                };
                if let Some(rev) = self.status().map(|s| s.revision.clone()) {
                    self.page = 0;
                    let request = self.gallery.set_sort(sort, rev);
                    return self.list_page(&request);
                }
            }
            Message::Page(run, Ok(page)) => {
                if let Some(next) = self.gallery.on_page(run, page) {
                    return self.list_page(&next);
                }
                if self.gallery.is_loaded() && !self.gallery.is_loading() {
                    self.selected = gallery::keep_selection(&self.gallery, self.selected.as_ref());
                    let pages = self
                        .gallery
                        .entries()
                        .len()
                        .div_ceil(THUMBS_PER_PAGE)
                        .max(1);
                    self.page = self.page.min(pages - 1);
                    return Task::batch([self.fetch_visible_posters(), self.sync_preview()]);
                }
            }
            Message::Page(run, Err(Failure::Service(e))) => {
                if e.code == ErrorCode::Conflict {
                    if let Some(next) = self.gallery.on_conflict(run, e.current_revision.clone()) {
                        return self.list_page(&next);
                    }
                    return self.fetch_status();
                }
                self.gallery.on_failure(run);
                self.notice = Some(errors::describe(&e));
            }
            Message::Page(run, Err(Failure::Unavailable(reason))) => {
                self.gallery.on_failure(run);
                return self.lose(reason);
            }
            Message::GalleryPage(page) => {
                self.page = page;
                return self.fetch_visible_posters();
            }
            Message::Select(id) => {
                if self.selected.as_ref() != Some(&id) {
                    self.selected = Some(id);
                    self.draft.reset();
                    return Task::batch([self.fetch_visible_posters(), self.sync_preview()]);
                }
            }
            Message::Poster(id, size, result) => self.posters.store(id, size, result.ok()),
            Message::DraftScaling(i) => {
                if let Some(s) = SCALING.get(i) {
                    self.draft.set_scaling(*s);
                }
            }
            Message::DraftMode(i) => {
                if let Some(m) = MODES.get(i) {
                    self.draft.set_mode(*m);
                }
            }
            Message::Apply => {
                let (Some(h), Some(rev), Some(id)) = (
                    self.client.clone(),
                    self.snapshot.mutation_revision().cloned(),
                    self.selected.clone(),
                ) else {
                    return Task::none();
                };
                let scope = Scope::Target(self.target().clone());
                if self.pending.is_pending(self.target()) {
                    return Task::none();
                }
                let Some(call) = self.draft.submit(id) else {
                    return Task::none();
                };
                self.pending.begin(scope);
                self.notice = None;
                return service::call(
                    &h,
                    move |c: Arc<Client>| async move {
                        c.apply(&rev, call.target, &call.wallpaper, call.patch)
                            .await
                    },
                    Message::Applied,
                );
            }
            Message::Applied(result) => {
                self.pending.end(&Scope::Target(self.target().clone()));
                self.draft.finish(result.is_ok());
                return match result {
                    Ok(_) => self.fetch_status(),
                    Err(f) => self.handle_failure(f),
                };
            }
            Message::AskRemove => {
                if let (Some(status), Some(id)) = (self.status(), self.selected.clone()) {
                    let title = self
                        .gallery
                        .title(&id)
                        .unwrap_or("this wallpaper")
                        .to_owned();
                    self.dialog = Some(Dialog::Remove(removal::confirm(status, &id, &title)));
                }
            }
            Message::ConfirmRemove => {
                let Some(Dialog::Remove(c)) = self.dialog.take() else {
                    return Task::none();
                };
                let Some(h) = self.client.clone() else {
                    return Task::none();
                };
                if !self.connected() || !self.pending.begin(Scope::Library) {
                    return Task::none();
                }
                let id = c.wallpaper.clone();
                let rev = c.revision;
                return service::call(
                    &h,
                    move |cl: Arc<Client>| async move { cl.remove(&rev, &id).await },
                    move |res| Message::Removed(c.wallpaper, res),
                );
            }
            Message::Removed(id, result) => {
                self.pending.end(&Scope::Library);
                match result {
                    Ok(_) => {
                        self.posters.forget(&id);
                        if self.selected.as_ref() == Some(&id) {
                            self.selected = None;
                            let calls = self.preview.close();
                            return Task::batch([
                                self.run_preview_calls(calls),
                                self.fetch_status(),
                            ]);
                        }
                        return self.fetch_status();
                    }
                    Err(Failure::Service(e)) if e.code == ErrorCode::Conflict => {
                        // Assignments changed after confirmation: refresh, then ask again.
                        let client = self.client.clone();
                        let title = self
                            .gallery
                            .title(&id)
                            .unwrap_or("this wallpaper")
                            .to_owned();
                        let Some(h) = client else { return Task::none() };
                        return service::call(
                            &h,
                            |c: Arc<Client>| async move { c.get_status().await },
                            move |res| match res {
                                Ok(status) => {
                                    let c = removal::confirm(&status, &id, &title);
                                    Message::RemoveReconfirm(status, c)
                                }
                                Err(f) => Message::Status(Err(f)),
                            },
                        );
                    }
                    Err(f) => return self.handle_failure(f),
                }
            }
            Message::RemoveReconfirm(status, confirmation) => {
                self.dialog = Some(Dialog::Remove(confirmation));
                return self.update(Message::Status(Ok(status)));
            }
            Message::Refresh => return self.fetch_status(),
            Message::RestoreNative => {
                let target = self.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.restore_native(&rev, target).await
                });
            }
            Message::ResetOverrides => {
                if let Target::Display(id) = self.target().clone() {
                    return self.mutate(
                        Scope::Target(self.target().clone()),
                        move |c, rev| async move { c.clear_override(&rev, &id, Field::ALL).await },
                    );
                }
            }
            Message::Forget(id) => {
                return self.mutate(
                    Scope::Target(Target::Display(id.clone())),
                    move |c, rev| async move { c.clear_override(&rev, &id, Field::ALL).await },
                );
            }
            Message::SetMode(i) => {
                let Some(mode) = MODES.get(i).copied() else {
                    return Task::none();
                };
                let target = self.target().clone();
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
            Message::SetFps(i) => {
                let Some(fps) = Fps::VALUES.get(i).copied().and_then(Fps::new) else {
                    return Task::none();
                };
                let target = self.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.set_playback(&rev, target, None, None, Some(fps)).await
                });
            }
            Message::SetScaling(i) => {
                let Some(scaling) = SCALING.get(i).copied() else {
                    return Task::none();
                };
                let target = self.target().clone();
                return self.mutate(Scope::Target(target.clone()), move |c, rev| async move {
                    c.set_scaling(&rev, target, scaling).await
                });
            }
            Message::RetryTarget => {
                let Some(h) = self.client.clone() else {
                    return Task::none();
                };
                let target = self.target().clone();
                return service::call(
                    &h,
                    move |c: Arc<Client>| async move { c.retry_target(target).await },
                    |res| match res {
                        Ok(()) => Message::Refresh,
                        Err(f) => Message::Done(Scope::Library, Err(f)),
                    },
                );
            }
            Message::Done(scope, result) => {
                self.pending.end(&scope);
                self.speed.reset();
                return match result {
                    Ok(_) => self.fetch_status(),
                    Err(f) => self.handle_failure(f),
                };
            }
            Message::PickImport(kind) => {
                return cosmic::task::future(async move {
                    use cosmic::dialog::file_chooser;
                    let dialog = file_chooser::open::Dialog::new().title(match kind {
                        ImportKind::File => "Import a wallpaper image",
                        ImportKind::Folder => "Import a scene folder",
                    });
                    let response = match kind {
                        ImportKind::File => dialog.open_file().await,
                        ImportKind::Folder => dialog.open_folder().await,
                    };
                    let picked = match response {
                        Ok(r) => Some(match r.url().to_file_path() {
                            Ok(path) => path
                                .into_os_string()
                                .into_string()
                                .map_err(|_| "This path cannot be imported because its name is not valid UTF-8."),
                            Err(()) => Err("Only local files and folders can be imported."),
                        }),
                        Err(file_chooser::Error::Cancelled) => None,
                        Err(_) => Some(Err("The file chooser could not be opened.")),
                    };
                    Message::Picked(kind, picked)
                });
            }
            Message::Picked(_, None) => {}
            Message::Picked(_, Some(Err(reason))) => self.notice = Some(reason.to_owned()),
            Message::Picked(kind, Some(Ok(path))) => {
                if path.len() > ipc_contract::requests::MAX_IMPORT_PATH_BYTES {
                    self.notice = Some("This path is too long to import.".to_owned());
                    return Task::none();
                }
                let Ok(request) = service::new_request_id() else {
                    self.notice = Some("The import could not start. Try again.".to_owned());
                    return Task::none();
                };
                let Some(h) = self.client.clone() else {
                    return Task::none();
                };
                // Submit only while connected (FR-02); choosing a path is always possible.
                let Some(call) = self.import.start(self.connected(), request, kind, path) else {
                    self.notice = Some("Import is possible while the service is connected and no other import runs.".to_owned());
                    return Task::none();
                };
                return service::call(
                    &h,
                    move |c: Arc<Client>| async move {
                        c.start_import(&call.request, call.kind, &call.path).await
                    },
                    Message::ImportStarted,
                );
            }
            Message::ImportStarted(Ok(job)) => {
                self.import.on_started(job);
                return self.update(Message::PollJob);
            }
            Message::ImportStarted(Err(Failure::Service(e))) => self.import.on_start_failed(&e),
            Message::ImportStarted(Err(Failure::Unavailable(reason))) => return self.lose(reason),
            Message::PollJob => {
                let (Some(h), Some(id)) = (self.client.clone(), self.import.job_id().cloned())
                else {
                    return Task::none();
                };
                return service::call(
                    &h,
                    move |c: Arc<Client>| async move { c.get_import_job(&id).await },
                    Message::JobUpdate,
                );
            }
            Message::CancelImport => {
                let (Some(h), Some(id)) = (self.client.clone(), self.import.job_id().cloned())
                else {
                    return Task::none();
                };
                return service::call(
                    &h,
                    move |c: Arc<Client>| async move { c.cancel_import(&id).await },
                    Message::JobUpdate,
                );
            }
            Message::JobUpdate(Ok(job)) => match self.import.on_job(job) {
                Some(Outcome::Imported(id)) => {
                    // Select the new entry without applying it.
                    self.selected = Some(id);
                    self.draft.reset();
                    self.notice = Some("Imported. Select Apply wallpaper to use it.".to_owned());
                    return self.fetch_status();
                }
                Some(Outcome::Failed(text)) => self.notice = Some(text),
                Some(Outcome::Cancelled) => self.notice = Some("Import cancelled.".to_owned()),
                None => {}
            },
            Message::JobUpdate(Err(Failure::Service(e))) if e.code == ErrorCode::Conflict => {
                // Too late to cancel: the job is committing. Keep polling.
                self.notice = Some(
                    "The import is already being added and can no longer be cancelled.".to_owned(),
                );
            }
            Message::JobUpdate(Err(f)) => return self.handle_failure(f),
            Message::PreviewBegun(token, result) => {
                let calls = self.preview.on_begun(token, result.ok());
                return self.run_preview_calls(calls);
            }
            Message::PreviewTick => {
                // libcosmic gives no reliable signal for a minimised or covered window, so the
                // preview polls while the window is open; it stops while the settings view
                // hides it.
                let visible = self.view == View::Library;
                let calls: Vec<PreviewCall> = self.preview.tick(visible).into_iter().collect();
                return self.run_preview_calls(calls);
            }
            Message::PreviewFrame(id, result) => {
                let mapped = match result {
                    Ok(frame) => Ok(frame),
                    Err(Failure::Service(e))
                        if e.code == ErrorCode::Busy || e.code == ErrorCode::Timeout =>
                    {
                        Ok(None)
                    }
                    Err(_) => Err(()),
                };
                self.preview.on_frame(&id, mapped);
            }
            Message::PreviewEnded => {}
            Message::ExportDiagnostics => {
                let text = diagnostics_text(self.status(), self.snapshot.connection());
                return cosmic::task::future(async move {
                    use cosmic::dialog::file_chooser;
                    let dialog = file_chooser::save::Dialog::new()
                        .title("Export wallpaper diagnostics".to_owned())
                        .file_name("palette-wallpapers-diagnostics.txt".to_owned());
                    let result = match dialog.save_file().await {
                        Ok(r) => match r.url().and_then(|u| u.to_file_path().ok()) {
                            Some(path) => std::fs::write(path, text).map_err(|_| {
                                "The diagnostics file could not be written.".to_owned()
                            }),
                            None => Err("Choose a local file.".to_owned()),
                        },
                        Err(file_chooser::Error::Cancelled) => Ok(()),
                        Err(_) => Err("The file chooser could not be opened.".to_owned()),
                    };
                    Message::Exported(result)
                });
            }
            Message::Exported(Ok(())) => {}
            Message::Exported(Err(text)) => self.notice = Some(text),
            Message::DismissNotice => {
                self.notice = None;
                self.import.dismiss();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        match self.view {
            View::Library => self.library_view(),
            View::Settings => self.settings_view(),
        }
    }
}
