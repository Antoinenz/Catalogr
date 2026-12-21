//! Colours from docs/plan/ux.md. The pictures are the colour, so everything else is neutral.
use gpui_kit::{Hsla, WindowAppearance, rgb};

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Hsla,
    pub side: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub text: Hsla,
    pub dim: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub selection: Hsla,
    pub warn: Hsla,
    pub button: Hsla,
    pub button_line: Hsla,
    pub field: Hsla,
    pub menu: Hsla,
    pub shape: Hsla,
    pub shape_line: Hsla,
    pub shell: Hsla,
    pub foam: Hsla,
    pub slot: Hsla,
}

/// The inside of the case looks the same in both themes, like the real one.
pub struct Foam;
impl Foam {
    pub const GASKET: u32 = 0xaeb0ae;
    pub const RECESS: u32 = 0x141415;
    pub const RECESS_LINE: u32 = 0x323335;
    pub const CHIP: u32 = 0x36383b;
    pub const TEXT: u32 = 0xc9cbce;
    pub const DIM: u32 = 0x9b9ea2;
    pub const RING: u32 = 0x58a0ff;
}

impl Theme {
    pub fn of(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            _ => Self::light(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: c(0xfcfcfd),
            side: c(0xeff0f2),
            line: c(0xdddfe3),
            hover: c(0xf3f4f6),
            text: c(0x1d1f22),
            dim: c(0x5a6067),
            accent: c(0x0a60d0),
            on_accent: c(0xffffff),
            selection: c(0xdce8f8),
            warn: c(0x9a3b12),
            button: c(0xffffff),
            button_line: c(0xc9ccd1),
            field: c(0xffffff),
            menu: c(0xffffff),
            shape: c(0xd5d8dc),
            shape_line: c(0xa9aeb5),
            shell: c(0x3a3d41),
            foam: c(0x1c1c1d),
            slot: c(0x0d0d0e),
        }
    }

    pub fn dark() -> Self {
        Self {
            bg: c(0x1b1c1e),
            side: c(0x242528),
            line: c(0x35373b),
            hover: c(0x232427),
            text: c(0xe7e8ea),
            dim: c(0xa5aab0),
            accent: c(0x3d8bf2),
            on_accent: c(0x07111d),
            selection: c(0x26405f),
            warn: c(0xf0a07c),
            button: c(0x303236),
            button_line: c(0x46494e),
            field: c(0x131415),
            menu: c(0x2a2c30),
            shape: c(0x3c3f44),
            shape_line: c(0x5b6067),
            shell: c(0x45484d),
            foam: c(0x121213),
            slot: c(0x070708),
        }
    }
}

pub fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}
