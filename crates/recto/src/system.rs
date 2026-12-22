#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod portal {
    use crate::keeper::Keeper;
    use ashpd::desktop::settings::{ReducedMotion, Settings};
    use futures_channel::mpsc::{UnboundedSender, unbounded};
    use futures_util::StreamExt;
    use gpui::App;

    const DESKTOP: &str = "org.gnome.desktop.interface";
    const ANIMATIONS: &str = "enable-animations";

    pub fn follow_reduced_motion(cx: &App) {
        let (sender, mut inbox) = unbounded();
        cx.background_executor()
            .spawn(async move {
                let _ = listen(sender).await;
            })
            .detach();
        cx.spawn(async move |cx| {
            while let Some(reduced) = inbox.next().await {
                cx.update(|cx| Keeper::hear_system_motion(reduced, cx));
            }
        })
        .detach();
    }

    async fn listen(sender: UnboundedSender<bool>) -> ashpd::Result<()> {
        let settings = Settings::new().await?;
        if let Ok(motion) = settings.reduced_motion().await {
            let _ = sender.unbounded_send(motion == ReducedMotion::ReducedMotion);
            let mut changes = settings.receive_reduced_motion_changed().await?;
            while let Some(motion) = changes.next().await {
                let _ = sender.unbounded_send(motion == ReducedMotion::ReducedMotion);
            }
            return Ok(());
        }
        let animated = settings.read::<bool>(DESKTOP, ANIMATIONS).await?;
        let _ = sender.unbounded_send(!animated);
        let mut changes = settings
            .receive_setting_changed_with_args::<bool>(DESKTOP, ANIMATIONS)
            .await?;
        while let Some(animated) = changes.next().await {
            let _ = sender.unbounded_send(!animated?);
        }
        Ok(())
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use portal::follow_reduced_motion;

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub fn follow_reduced_motion(_: &gpui::App) {}
