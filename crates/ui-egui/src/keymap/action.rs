use super::{Binding, Bindings, Mouse, button::Button, default_for, format_shortcut, settings_shortcut};
use craft_keymap::Platform;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Command(&'static Binding),
    Mouse(Mouse),
}

impl Action {
    pub(super) fn name(self, platform: Platform) -> (&'static str, &'static str) {
        match self {
            Self::Command(b) => (b.id, b.label),
            Self::Mouse(action) => {
                let (id, label, ..) = action.spec(platform);
                (id, label)
            }
        }
    }

    pub(super) fn keys(self, edited: &Bindings) -> Vec<String> {
        let platform = edited.map.platform();
        match self {
            Self::Mouse(action) => edited.mouse[action as usize].iter().map(|chord| chord.text(None)).collect(),
            Self::Command(b) => {
                if let Some(saved) = edited.stored.get(b.id) {
                    return saved.lines().map(str::to_owned).collect();
                }
                let mut keys = Vec::new();
                if !edited.displaced_default(b.id)
                    && let Some(first) = default_for(b, platform)
                {
                    keys.push(first.to_owned());
                }
                if let Some(second) = super::alternate_for(b.id)
                    && edited.map.bindings(&super::CommandRef::new(b.id)).iter().any(|key| key.trigger.chord == second)
                {
                    keys.push(format_shortcut(&second.to_egui_shortcut()));
                }
                keys
            }
        }
    }

    pub(super) fn display(self, ctx: &egui::Context, key: &str, platform: Platform) -> String {
        if let Some(button) = Button::parse(key, platform) {
            button.text(Some(platform)).replace(" + ", "+")
        } else {
            settings_shortcut(ctx, key, platform).into_owned()
        }
    }
}
