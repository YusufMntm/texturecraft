//! Edit a single alternative at a time. Store one profile entry per action so Apply and
//! Cancel continue to merge settings by action, including profiles saved with a single key.

use super::{
    Bindings, Hold, Keymap, Mouse, SETTINGS_CAPTURE,
    action::Action,
    bindings,
    button::{Button, fits},
    format_shortcut, pressed,
};
use craft_keymap::Mods;
use egui::{Context, Id, Key};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Capture {
    pub(super) action: Action,
    pub(super) slot: usize,
    pub(super) too_many: bool,
}

impl Action {
    /// Give the edited action only the matching buttons, preserving other alternatives
    fn displace(self, keys: &mut Keymap, edited: &Bindings, buttons: &[Button]) {
        let platform = edited.map.platform();
        for action in Mouse::ALL.into_iter().map(Action::Mouse).chain(bindings().iter().map(Action::Command)) {
            let (other, _) = action.name(platform);
            if action == self || matches!(action, Action::Command(_)) && !keys.contains_key(other) {
                continue;
            }

            let mut old = action.keys(edited);
            let count = old.len();
            old.retain(|key| !Button::parse(key, platform).is_some_and(|button| buttons.contains(&button)));
            if old.len() != count {
                keys.insert(other.into(), old.join("\n"));
            }
        }
    }

    pub(super) fn reset(self, keys: &mut Keymap, edited: &Bindings) {
        let platform = edited.map.platform();
        keys.remove(self.name(platform).0);
        if let Action::Mouse(action) = self {
            let defaults = action.bindings(keys, platform, &edited.holds[Hold::Stencil as usize]);
            self.displace(keys, edited, &defaults);
        }
    }
}

impl Capture {
    pub(super) fn accepts_button(self) -> bool {
        match self.action {
            Action::Mouse(_) => true,
            Action::Command(b) => !Hold::ALL.iter().any(|hold| hold.binding().id == b.id),
        }
    }

    pub(super) fn apply(self, keys: &mut Keymap, edited: &Bindings, next: Option<String>) {
        let platform = edited.map.platform();
        let (id, _) = self.action.name(platform);
        let mut current = self.action.keys(edited);
        if self.slot < current.len() {
            current.remove(self.slot);
        }
        if let Some(next) = next {
            if let Some(button) = Button::parse(&next, platform) {
                self.action.displace(keys, edited, &[button]);
            }
            if !current.contains(&next) {
                current.insert(self.slot.min(current.len()), next);
            }
        }
        keys.insert(id.into(), current.join("\n"));
    }

    pub(super) fn read(ctx: &Context, keys: &mut Keymap, recorder: &Bindings, edited: &Bindings) -> Option<Self> {
        let id = Id::unique(SETTINGS_CAPTURE);
        let mut capture = ctx.data(|data| data.get_temp::<Self>(id))?;
        let platform = edited.map.platform();
        if let Some(button) = ctx.data_mut(|data| data.remove_temp::<Option<Button>>(id.with("button"))) {
            if let Some(button) = button {
                capture.apply(keys, edited, Some(button.text(None)));
                return None;
            }
            capture.too_many = true;
        } else if let Some(sc) = pressed(ctx, recorder) {
            if sc.modifiers.is_none() {
                match sc.logical_key {
                    Key::Escape => return None,
                    Key::Delete | Key::Backspace => {
                        capture.apply(keys, edited, None);
                        return None;
                    }
                    _ => {}
                }
            }
            if matches!(capture.action, Action::Command(_)) {
                if fits(Mods::from_egui(&sc.modifiers, platform), 1) {
                    capture.apply(keys, edited, Some(format_shortcut(&sc)));
                    return None;
                }
                capture.too_many = true;
            }
        }
        Some(capture)
    }
}
