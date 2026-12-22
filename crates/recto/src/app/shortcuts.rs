use super::Recto;
use gpui::SharedString;

const IS_MAC: bool = cfg!(target_os = "macos");

impl Recto {
    pub(super) fn keys_with_shift(&self, key: &str) -> SharedString {
        if IS_MAC {
            format!("⇧⌘{key}").into()
        } else {
            let (control, shift) = (self.texts.key_control(), self.texts.key_shift());
            format!("{control}+{shift}+{key}").into()
        }
    }

    pub(super) fn control_keys(&self, key: &str) -> SharedString {
        if IS_MAC {
            format!("⌃{key}").into()
        } else {
            format!("{}+{key}", self.texts.key_control()).into()
        }
    }

    pub(super) fn shifted(&self, key: &str) -> SharedString {
        if IS_MAC {
            format!("⇧{key}").into()
        } else {
            format!("{}+{key}", self.texts.key_shift()).into()
        }
    }
}
