use gpui::{App, BorrowAppContext, Global, Task};
use recto_ocr::{ReadingRoom, Setup};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const LONGEST_FORGETTING: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Recognition {
    room: Option<ReadingRoom>,
    forgetting: Option<Receiver<()>>,
}

impl Global for Recognition {}

impl Recognition {
    pub fn install(cx: &mut App) {
        cx.set_global(Self::default());
        cx.on_app_quit(|cx| {
            cx.update_global(|recognition: &mut Self, _| recognition.finish_forgetting());
            async {}
        })
        .detach();
    }

    pub fn room(cx: &App) -> Option<&ReadingRoom> {
        cx.global::<Self>().room.as_ref()
    }

    pub fn note_activity(cx: &App) {
        if let Some(room) = Self::room(cx) {
            room.user_is_active();
        }
    }

    pub fn forget_everything(cx: &mut App) -> Task<Result<(), String>> {
        let Some(room) = Self::room(cx).cloned() else {
            return Task::ready(Ok(()));
        };
        let (sender, outcome) = futures_channel::oneshot::channel();
        let (done, forgetting) = channel();
        room.forget_everything(move |result| {
            let _ = done.send(());
            let _ = sender.send(result.map_err(|error| error.to_string()));
        });
        cx.global_mut::<Self>().forgetting = Some(forgetting);
        cx.background_executor().spawn(async move {
            outcome
                .await
                .unwrap_or_else(|_| Err(std::io::ErrorKind::Interrupted.to_string()))
        })
    }

    fn finish_forgetting(&mut self) {
        if let Some(forgetting) = self.forgetting.take() {
            let _ = forgetting.recv_timeout(LONGEST_FORGETTING);
        }
    }
}

pub fn recognize_with(setup: Setup, cx: &mut App) {
    cx.global_mut::<Recognition>().room = Some(ReadingRoom::open(setup));
}
