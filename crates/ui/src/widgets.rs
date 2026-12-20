//! Small widget helpers shared by the applet and the library window.

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{button, text};

/// A full-width text button with a centred label. libcosmic's text buttons shrink to their
/// label, so the FR-01 "full-width" button is built from a custom button.
pub fn wide_button<'a, Message: Clone + 'a>(
    label: &'a str,
    class: cosmic::theme::Button,
) -> button::Button<'a, Message> {
    let spacing = cosmic::theme::spacing();
    button::custom(
        text::body(label)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .name(label)
    .width(Length::Fill)
    .padding([spacing.space_xxs, spacing.space_s])
    .class(class)
}
