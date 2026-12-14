//! A button, any modifiers and an optional held key in a shortcut profile.

use craft_keymap::{Mods, Platform};
use egui::PointerButton::{Middle, Primary, Secondary};
use egui::{Key, PointerButton};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Button {
    pub mods: Mods,
    pub key: Option<Key>,
    pub button: PointerButton,
}

impl Button {
    pub(super) fn parse(text: &str, platform: Platform) -> Option<Self> {
        let mut parts = text.split('+');
        let button = match parts.next_back()? {
            "LMB" => Primary,
            "RMB" => Secondary,
            "MMB" => Middle,
            _ => return None,
        };
        let mut mods = Mods::NONE;
        let mut key = None;
        for part in parts {
            match part {
                "Ctrl" => mods.cmd = true,
                "Control" => mods.ctrl = true,
                "Shift" => mods.shift = true,
                "Alt" => mods.alt = true,
                _ if key.is_none() => key = Some(Key::from_name(part)?),
                _ => return None,
            }
        }
        Some(Self { mods: mods.effective(platform), key, button })
    }

    pub(super) fn text(self, platform: Option<Platform>) -> String {
        let mut parts = match platform {
            Some(platform) => self.mods.spoken(platform),
            None => [(self.mods.cmd, "Ctrl"), (self.mods.ctrl, "Control"), (self.mods.alt, "Alt"), (self.mods.shift, "Shift")]
                .into_iter()
                .filter_map(|(on, name)| on.then_some(name))
                .collect(),
        };
        if let Some(key) = self.key {
            parts.push(key.name());
        }
        parts.push(match self.button {
            Primary => "LMB",
            Secondary => "RMB",
            Middle => "MMB",
            _ => return String::new(),
        });
        parts.join(if platform.is_some() { " + " } else { "+" })
    }

    /// Shift used to type a symbol is part of that symbol, just as in a keyboard shortcut
    pub(super) fn normalized(mut self, layout: &craft_keymap::Layout) -> Self {
        if let Some(key) = self.key.and_then(craft_keymap::Key::from_egui)
            && let Some(chord) = layout.resolve(&craft_keymap::KeyInput::new(self.mods).with_typed(key))
        {
            self.key = Some(chord.key.to_egui());
            self.mods = chord.mods;
        }
        self
    }

    pub(super) fn is_plain_left(self) -> bool {
        self.button == Primary && self.mods.is_none() && self.key.is_none()
    }

    pub(super) fn fits(self) -> bool {
        fits(self.mods, 1 + usize::from(self.key.is_some()))
    }
}

pub(super) fn fits(mods: Mods, inputs: usize) -> bool {
    const MAX_INPUTS: usize = 3;
    inputs + [mods.alt, mods.cmd, mods.ctrl, mods.shift].into_iter().filter(|on| *on).count() <= MAX_INPUTS
}
