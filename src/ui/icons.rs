use nsh_core::{
    element::{ImageSrc, svg},
    prelude::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Icon {
    Agent,
    Broom,
    Code,
    Braces,
    Settings,
    Send,
    Connect,
    Locate,
    Notebook,
    Contents,
    Pin,
    Pinned,
    Folder,
    Waiting,
    Running,
    Complete,
    Edited,
    Error,
    Warning,
    Interrupted,
    Plus,
    Minus,
    Left,
    Right,
    Expand,
    Copy,
    Chevron,
    More,
    Play,
    Pause,
    RunAll,
    Stop,
    Restart,
    Search,
    Kernel,
    Close,
}

impl Icon {
    pub fn draw(self, size: f32, color: AdaptiveColor) -> impl IntoElement {
        // Row recycling can mount the same icon hundreds of times per second.
        // Only the fixed SVG sources are shared. Size and tint belong to each view.
        thread_local! {
            static SOURCES: std::cell::RefCell<std::collections::HashMap<Icon, ImageSrc>> = Default::default();
        }
        let source = SOURCES.with_borrow_mut(|sources| {
            sources.entry(self).or_insert_with(|| self.source()).clone()
        });
        svg(source).size(px(size)).text_color(color)
    }

    fn source(self) -> ImageSrc {
        let path = match self {
            Self::Broom => {
                "M21 3l-8 8M10 9l5 5M11 10c-5 1-3 6-9 7 3 3 8 5 14 4-2-2-2-5-1-7M8 20l2-3"
            }
            Self::Braces => {
                "M9 3H8a2 2 0 0 0-2 2v4q0 3-3 3 3 0 3 3v4a2 2 0 0 0 2 2h1M15 3h1a2 2 0 0 1 2 2v4q0 3 3 3-3 0-3 3v4a2 2 0 0 1-2 2h-1"
            }
            Self::Code => "M7 7l-5 5 5 5m10-10 5 5-5 5M14 4l-4 16",
            Self::Agent => {
                "M10 3c1 6 2 7 8 8-6 1-7 2-8 9-1-7-2-8-8-9 6-1 7-2 8-8ZM19 2v5m-2.5-2.5h5M19 16v5m-2.5-2.5h5"
            }
            Self::Settings => {
                "M3 7h4m5 0h9M3 17h9m5 0h4M12 7a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0ZM17 17a2.5 2.5 0 1 0-5 0 2.5 2.5 0 1 0 5 0Z"
            }
            Self::Send => "M12 20V4m-7 7 7-7 7 7",
            Self::Connect => "M9 3v5m6-5v5M5 8h14M7 8v4a5 5 0 0 0 10 0V8m-5 9v4",
            Self::Locate => "M5 19 19 5H8m11 0v11",
            Self::Contents => "M3 5h.6M3 12h.6M3 19h.6M9 5h12M9 12h12M9 19h9",
            Self::Pin => "M15 3l6 6-2.5 1-4.5 5-.2 3.8L5.2 10.2 9 10l5-4.5ZM9.5 14.5l-6 6",
            Self::Pinned => "M7 3h10l-1.5 3v6l3 3h-13l3-3V6ZM12 15v6",
            Self::Folder => "M3 8v-2q0-2 2-2h4l3 3h7q2 0 2 2v9q0 2-2 2H5q-2 0-2-2V8ZM3 10h18",
            Self::Waiting => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7v5l3 2",
            Self::Running => "M12 3a9 9 0 1 1-8 5",
            Self::Edited => "M15 5l4 4M4 20l4-1 13-13-4-4L4 15ZM13 20h8",
            Self::Complete => "M4.5 12.5 10 18 20 6",
            Self::Error => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM12 7.5v5M12 16v.3",
            Self::Warning => {
                "M10.3 4a2 2 0 0 1 3.4 0l8 14a2 2 0 0 1-1.7 3H4a2 2 0 0 1-1.7-3ZM12 9v4M12 17v.3"
            }
            Self::Interrupted => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM9 9h6v6H9Z",
            Self::Notebook => "M6 3h12q2 0 2 2v14q0 2-2 2H6q-2 0-2-2V5q0-2 2-2ZM9 3v18m4-13h3",
            Self::Minus => "M5 12h14",
            Self::Left => "M15 6l-6 6 6 6",
            Self::Right => "M9 6l6 6-6 6",
            Self::Expand => "M14 4h6v6m0-6-7 7M10 20H4v-6m0 6 7-7",
            Self::Copy => "M15 5V4a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h1M9 9h12v12H9Z",
            Self::Plus => "M5 12h14M12 5v14",
            Self::Chevron => "M6 9l6 6 6-6",
            Self::More => "M5 12h.1M12 12h.1M19 12h.1",
            Self::Play => "M6.5 4.5v15L20 12Z",
            Self::Pause => "M6 5h3v14H6zM15 5h3v14h-3z",
            Self::RunAll => "M3 5v14l9-7ZM13.5 5v14l9-7Z",
            Self::Stop => "M7 5h10q2 0 2 2v10q0 2-2 2H7q-2 0-2-2V7q0-2 2-2Z",
            Self::Restart => "M4 10a8 8 0 1 1 1 6M4 4v6h6",
            Self::Search => "M17 10.5a6.5 6.5 0 1 1-13 0 6.5 6.5 0 1 1 13 0ZM15 15l6 6",
            Self::Kernel => {
                "M5 5h14v14H5ZM9 9h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3"
            }
            Self::Close => "M6 6l12 12M18 6 6 18",
        };
        let fill = if matches!(
            self,
            Self::Play | Self::Pause | Self::RunAll | Self::Stop | Self::Pinned
        ) {
            "currentColor"
        } else {
            "none"
        };
        let stroke = if matches!(self, Self::More) { 3.6 } else { 1.9 };
        ImageSrc::svg_markup(&format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="{fill}" stroke="currentColor" stroke-width="{stroke}" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
        ))
    }
}
