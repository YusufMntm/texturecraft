//! Mouse bindings are resolved when the user's keymap or platform changes, alongside keyboard shortcuts.

use super::{Hold, Keymap, button::Button};
use crate::i18n::tr;
use craft_keymap::{Mods, Platform};
use egui::PointerButton::{self, Middle, Primary, Secondary};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Mouse {
    Tool,
    Context,
    Rotate,
    SnapRotate,
    Translate,
    Zoom,
    Environment,
    Focus,
    TextureSet,
    Line,
    SnapLine,
    Size,
    Flow,
    StencilRotate,
    StencilSnap,
    StencilScale,
    StencilMove,
}

use Mouse::*;

impl Mouse {
    pub(super) const ALL: [Self; 17] = [
        Tool,
        Context,
        Rotate,
        SnapRotate,
        Translate,
        Zoom,
        Environment,
        Focus,
        TextureSet,
        Line,
        SnapLine,
        Size,
        Flow,
        StencilRotate,
        StencilSnap,
        StencilScale,
        StencilMove,
    ];

    pub(super) fn spec(self, platform: Platform) -> (&'static str, &'static str, PointerButton, Mods) {
        let mac = platform.is_mac();
        let pan = Mods { alt: true, ..Mods::CMD };
        match self {
            Rotate => ("mouse.rotate", "Camera rotate", Primary, Mods::ALT),
            SnapRotate => ("mouse.snapRotate", "Camera snap rotate", Primary, Mods { shift: true, ..if mac { Mods::CMD } else { Mods::ALT } }),
            Translate if mac => ("mouse.translate", "Camera translate", Primary, pan),
            Translate => ("mouse.translate", "Camera translate", Middle, Mods::ALT),
            Tool => ("mouse.tool", "Use tool", Primary, Mods::NONE),
            Context => ("mouse.context", "Context menu", Secondary, Mods::NONE),
            StencilRotate => ("mouse.stencil.rotate", "Rotate the stencil", Primary, Mods::NONE),
            StencilSnap => ("mouse.stencil.snap", "Snap stencil rotation", Primary, Mods::SHIFT),
            StencilMove => ("mouse.stencil.move", "Move the stencil", Middle, Mods::NONE),
            StencilScale => ("mouse.stencil.scale", "Scale the stencil", Secondary, Mods::NONE),
            Zoom if mac => ("mouse.zoom", "Camera zoom", Middle, Mods::NONE),
            Zoom => ("mouse.zoom", "Camera zoom", Secondary, Mods::ALT),
            Environment => ("mouse.environment", "Rotate environment", Secondary, Mods::SHIFT),
            Focus => ("mouse.focus", "Auto focus", Middle, Mods::CTRL),
            TextureSet => ("mouse.textureSet", "Select the texture set under the cursor", Secondary, pan),
            Line => ("mouse.line", "Paint a straight line", Primary, Mods::SHIFT),
            SnapLine => ("mouse.snapLine", "Draw snapped straight lines", Primary, Mods { shift: true, ..Mods::CTRL }),
            Size => ("mouse.size", "Adjust brush size and hardness", Secondary, Mods::CMD),
            Flow => ("mouse.flow", "Adjust brush flow and angle", Primary, Mods::CMD),
        }
    }

    pub(crate) fn stencil(self) -> bool {
        matches!(self, StencilRotate | StencilSnap | StencilMove | StencilScale)
    }

    pub(super) fn bindings(self, keys: &Keymap, platform: Platform, holds: &[craft_keymap::Chord]) -> Vec<Button> {
        let (id, _, button, mods) = self.spec(platform);
        if let Some(text) = keys.get(id) {
            return text.lines().filter_map(|line| Button::parse(line, platform)).collect();
        }
        if platform.is_mac() && matches!(self, Focus | StencilMove) {
            return Vec::new();
        }
        if self.stencil() {
            return holds
                .iter()
                .filter_map(|hold| {
                    let mut held = hold.mods.effective(platform);
                    held.shift |= mods.shift;
                    let chord = Button { button, mods: held, key: Some(hold.key.to_egui()) };
                    chord.fits().then_some(chord)
                })
                .collect();
        }
        let mut defaults = vec![Button { button, mods: mods.effective(platform), key: None }];
        if self == Translate && !platform.is_mac() {
            defaults.push(Button { button: Primary, mods: Mods { alt: true, ..Mods::CMD }, key: None });
        }
        defaults
    }

    pub(super) fn describe(self, keys: &Keymap, platform: Platform) -> String {
        let hold = super::shortcut_for(keys, &Hold::Stencil.binding(), platform).and_then(super::parse);
        let keys = self.bindings(keys, platform, hold.as_slice());
        if keys.is_empty() {
            return tr("Unassigned").into();
        }
        keys.into_iter().map(|key| key.text(Some(platform))).collect::<Vec<_>>().join(", ")
    }

    pub(super) fn resolve(keys: &Keymap, platform: Platform, holds: &[craft_keymap::Chord]) -> [Vec<Button>; Self::ALL.len()] {
        Self::ALL.map(|action| action.bindings(keys, platform, holds))
    }
}
