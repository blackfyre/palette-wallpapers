//! Library window entry point. Arguments: `--target <output-id>` and `--settings`.

fn main() -> cosmic::iced::Result {
    palette_wallpapers_ui::library::run(palette_wallpapers_ui::launch::parse_args(
        std::env::args().skip(1),
    ))
}
