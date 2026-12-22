use crate::theme::{LIGHT, Palette};
use gpui::{App, Global};

#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub palette: Palette,
}

impl Global for Look {}

impl Look {
    pub fn install(cx: &mut App) {
        cx.set_global(Self { palette: LIGHT });
    }

    pub fn of(cx: &App) -> Self {
        *cx.global::<Self>()
    }
}
