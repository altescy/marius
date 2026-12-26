//! Adaptive colors shared by Marius views and NSH components.
use nsh_core::element::{AdaptiveColor, Tokens};

pub(super) const SURFACE: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x191b20);
pub(super) const SURFACE_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xf5f7f8, 0x23262d);
pub(super) const TEXT: AdaptiveColor = AdaptiveColor::rgb(0x222a33, 0xe9ecf1);
pub(super) const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x596777, 0xa9b3c1);
pub(super) const BORDER: AdaptiveColor = AdaptiveColor::rgb(0xe2e6ea, 0x353942);
pub(super) const ACCENT: AdaptiveColor = AdaptiveColor::rgb(0x00796d, 0x60d6c1);
pub(super) const ERROR: AdaptiveColor = AdaptiveColor::rgb(0xb73842, 0xff9299);
pub(super) const CONTROL_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xe9edf1, 0x30343d);
pub(super) const CONTROL_PRESSED: AdaptiveColor = AdaptiveColor::rgb(0xd3e6e4, 0x354f50);
pub(super) const POPOVER: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x22252c);
pub(super) const SELECTION: AdaptiveColor = AdaptiveColor::rgb(0xdff3ef, 0x264841);
pub(super) const PRIMARY_PRESSED: AdaptiveColor = AdaptiveColor::rgb(0x005249, 0x52bda9);
pub(super) const PRIMARY: AdaptiveColor = ACCENT;
pub(super) const PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x00635a, 0x80e4d3);
pub(super) const ON_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x102523);

pub(super) fn scrim() -> AdaptiveColor {
    AdaptiveColor::rgb(0x101820, 0x070b10).opacity(0.44)
}

pub fn tokens() -> Tokens {
    let mut tokens = nsh_base::tokens_of(None).expect("NSH default theme");
    for (role, color) in [
        ("background", SURFACE),
        ("foreground", TEXT),
        ("card", SURFACE),
        ("card-foreground", TEXT),
        ("popover", POPOVER),
        ("popover-foreground", TEXT),
        ("primary", PRIMARY),
        ("primary-foreground", ON_PRIMARY),
        ("secondary", SURFACE_SUBTLE),
        ("secondary-foreground", TEXT),
        ("muted", SURFACE_SUBTLE),
        ("muted-foreground", TEXT_SECONDARY),
        ("accent", SELECTION),
        ("accent-foreground", TEXT),
        ("destructive", ERROR),
        ("ring", ACCENT),
        ("border", BORDER),
        ("input", BORDER),
        ("syntax-comment", TEXT_SECONDARY),
    ] {
        tokens.set_color(role, color);
    }
    tokens
}
