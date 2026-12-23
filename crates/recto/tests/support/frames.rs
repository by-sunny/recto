use super::Stage;
use gpui::{
    Decorations, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    Tiling, WindowButton, WindowButtonLayout,
};
use recto::WindowFrame;

pub fn frame_with(buttons: [Option<WindowButton>; 3], tiling: Tiling) -> WindowFrame {
    let layout = WindowButtonLayout {
        left: [None; 3],
        right: buttons,
    };
    WindowFrame::Desktop(Decorations::Client { tiling }, Some(layout))
}

pub fn own_frame() -> WindowFrame {
    let only_close = [Some(WindowButton::Close), None, None];
    frame_with(only_close, Tiling::default())
}

pub const FRAME_OF_THE_DESKTOP: WindowFrame = WindowFrame::Desktop(Decorations::Server, None);

pub fn every_frame() -> [WindowFrame; 4] {
    [
        FRAME_OF_THE_DESKTOP,
        own_frame(),
        WindowFrame::Windows,
        WindowFrame::Mac,
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftToTheSystem {
    pub press: bool,
    pub release: bool,
}

impl LeftToTheSystem {
    pub const WHOLE_CLICK: Self = Self {
        press: true,
        release: true,
    };
}

impl Stage<'_> {
    pub fn put_into(&mut self, frame: WindowFrame) {
        self.change(|recto, _, cx| recto.pretend_decorations(frame, cx));
        self.settle();
    }

    pub fn stay_in_place(&mut self) {
        if cfg!(target_os = "macos") {
            self.put_into(FRAME_OF_THE_DESKTOP);
        }
    }

    pub fn click_and_see_what_is_left(&mut self, position: Point<Pixels>) -> LeftToTheSystem {
        let (button, modifiers) = (MouseButton::Left, Modifiers::default());
        self.cx.simulate_mouse_move(position, None, modifiers);
        let press = MouseDownEvent {
            position,
            button,
            modifiers,
            click_count: 1,
            first_mouse: false,
        };
        let release = MouseUpEvent {
            position,
            button,
            modifiers,
            click_count: 1,
        };
        let inputs = [press.to_platform_input(), release.to_platform_input()];
        let [press, release] = inputs.map(|input| {
            let result = self
                .cx
                .update(|window, cx| window.dispatch_event(input, cx));
            self.cx.run_until_parked();
            result.propagate
        });
        LeftToTheSystem { press, release }
    }
}
