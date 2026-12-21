//! The roasted-peanut palette and fonts (peanut-writer's `frontend/src/styles/tokens.css`).

use gpui::{Hsla, rgb, rgba};
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, Ordering},
};

pub struct Theme {
    pub bg: Hsla,
    pub surface: Hsla,
    pub panel: Hsla,
    pub cream: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub marks: Hsla,
    pub quote: Hsla,
    pub shell: Hsla,
    pub accent: Hsla,
    pub accent_ink: Hsla,
    pub roast: Hsla,
    pub math: Hsla,
    pub highlight: Hsla,
    pub hover: Hsla,
    pub active: Hsla,
    pub canvas: Hsla,
    pub danger: Hsla,
    pub focus: Hsla,
    pub field: Hsla,
    pub code_bg: Hsla,
    pub math_bg: Hsla,
    pub overlay: Hsla,
    pub tab_back: Hsla,
    pub selection: Hsla,
    pub shadow: Hsla,
}

pub static THEME: LazyLock<Theme> = LazyLock::new(|| Theme {
    bg: rgb(0xebdfcb).into(),
    surface: rgb(0xfffcf6).into(),
    panel: rgb(0xf1e7d7).into(),
    cream: rgb(0xf6e9d2).into(),
    border: rgb(0xeadccb).into(),
    border_strong: rgb(0xdcc8b1).into(),
    ink: rgb(0x2b2118).into(),
    muted: rgb(0x8a7663).into(),
    marks: rgb(0xc4ab90).into(),
    quote: rgb(0x6e5a48).into(),
    shell: rgb(0xd99e82).into(),
    accent: rgb(0xc1694f).into(),
    accent_ink: rgb(0x9c5b2e).into(),
    roast: rgb(0x8b5528).into(),
    math: rgb(0x4f6b45).into(),
    highlight: rgb(0xfbe7a1).into(),
    hover: rgba(0xd99e8229).into(),
    active: rgba(0xd99e824d).into(),
    canvas: rgb(0xe6d9c5).into(),
    danger: rgb(0xb4412f).into(),
    focus: rgb(0x3d7bd9).into(),
    field: rgb(0xffffff).into(),
    code_bg: rgb(0xf8f1e7).into(),
    math_bg: rgb(0xf1f4ea).into(),
    overlay: rgba(0x3c261447).into(),
    tab_back: rgb(0xe2d3bb).into(),
    selection: rgba(0xd99e8259).into(),
    shadow: rgba(0x78461438).into(),
});

/// Dark: the same folders, roasted dark. Document pages stay white paper.
pub static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
    bg: rgb(0x1d1814).into(),
    surface: rgb(0x2a221c).into(),
    panel: rgb(0x241d18).into(),
    cream: rgb(0x33291f).into(),
    border: rgb(0x3a2f26).into(),
    border_strong: rgb(0x4b3d31).into(),
    ink: rgb(0xede2d4).into(),
    muted: rgb(0xa3907c).into(),
    marks: rgb(0x75624f).into(),
    quote: rgb(0xc8b29b).into(),
    shell: rgb(0xb87b61).into(),
    accent: rgb(0xd27a5c).into(),
    accent_ink: rgb(0xe3a06f).into(),
    roast: rgb(0xe6a774).into(),
    math: rgb(0xa2c392).into(),
    highlight: rgb(0x66521f).into(),
    hover: rgba(0xd99e821f).into(),
    active: rgba(0xd99e823d).into(),
    canvas: rgb(0x171310).into(),
    danger: rgb(0xe57560).into(),
    focus: rgb(0x6aa1f0).into(),
    field: rgb(0x30271f).into(),
    code_bg: rgb(0x30271f).into(),
    math_bg: rgb(0x262d20).into(),
    overlay: rgba(0x00000080).into(),
    tab_back: rgb(0x2e251e).into(),
    selection: rgba(0xd99e8259).into(),
    shadow: rgba(0x0000008c).into(),
});

static IS_DARK: AtomicBool = AtomicBool::new(false);

/// Switches the palette `theme` returns; windows pick it up when they next draw.
pub fn set_dark(dark: bool) {
    IS_DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    IS_DARK.load(Ordering::Relaxed)
}

pub fn theme() -> &'static Theme {
    if is_dark() { &DARK } else { &THEME }
}

/// UI text (`--ui`).
pub const UI_FONT: &str = ".SystemUIFont";
/// The editor's prose (`--writing`).
pub const WRITING_FONT: &str = "Iowan Old Style";
/// Code (`--mono`).
pub const MONO_FONT: &str = "Menlo";
