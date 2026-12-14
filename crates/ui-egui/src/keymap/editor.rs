//! The same edit controls for commands, held keys and mouse gestures.

use super::{Bindings, Keymap, action::Action, capture::Capture, ic, icon_button};
use crate::i18n::{tr, trf};
use crate::theme::Tokens;
use egui::{RichText, Ui};

pub(super) fn row(ui: &mut Ui, keymap: &mut Keymap, edited: &Bindings, action: Action, capture: &mut Option<Capture>) {
    let platform = edited.map.platform();
    let (id, label) = action.name(platform);
    let keys = action.keys(edited);
    let recording = capture.filter(|current| current.action == action);
    let count = keys.len().max(1).max(recording.map_or(0, |current| current.slot + 1));
    for slot in 0..count {
        ui.push_id((id, slot), |ui| {
            ui.horizontal(|ui| {
                let name = super::action_cell(ui, if slot == 0 { label } else { "" });
                if let Action::Command(b) = action {
                    name.on_hover_text(tr(b.group));
                }
                let waiting = recording.filter(|current| current.slot == slot);

                super::cell(ui, 130.0, |ui| {
                    if let Some(current) = waiting {
                        let text = if current.too_many {
                            tr("Up to 3 inputs")
                        } else if matches!(action, Action::Mouse(_)) {
                            tr("Press a button…")
                        } else {
                            tr("Press a key...")
                        };
                        ui.label(RichText::new(text).color(Tokens::get(ui.ctx()).accent));
                    } else if let Some(key) = keys.get(slot) {
                        ui.label(action.display(ui.ctx(), key, platform));
                    } else {
                        ui.label(RichText::new("—").weak()).on_hover_text(tr("Unassigned"));
                    }
                });
                let item = tr(label);
                let edit = if slot == 0 {
                    trf("Edit the shortcut of {item}", &[("item", &item)])
                } else {
                    trf("Edit shortcut {number} for {item}", &[("number", &(slot + 1).to_string()), ("item", &item)])
                };
                if icon_button(ui, ic::PENCIL_SIMPLE, &edit, waiting.is_some(), 20.0).clicked() {
                    *capture = waiting.is_none().then_some(Capture { action, slot, too_many: false });
                }
                if slot > 0 && slot < keys.len() {
                    let remove = trf("Remove shortcut {number} for {item}", &[("number", &(slot + 1).to_string()), ("item", &item)]);
                    if icon_button(ui, ic::X, &remove, false, 20.0).clicked() {
                        Capture { action, slot, too_many: false }.apply(keymap, edited, None);
                        *capture = None;
                    }
                }
                if slot == 0 {
                    if !keys.is_empty() && keys.len() < craft_keymap::MAX_BINDINGS {
                        let add = trf("Add shortcut for {item}", &[("item", &item)]);
                        if icon_button(ui, ic::PLUS, &add, false, 20.0).clicked() {
                            *capture = Some(Capture { action, slot: keys.len(), too_many: false });
                        }
                    }
                    if keymap.contains_key(id) {
                        let reset = trf("Reset shortcut for {item}", &[("item", &item)]);
                        if icon_button(ui, ic::ARROW_COUNTER_CLOCKWISE, &reset, false, 20.0).clicked() {
                            action.reset(keymap, edited);
                            *capture = None;
                        }
                    }
                    if let Action::Command(b) = action
                        && let Some(other) = edited.conflict(b)
                    {
                        ui.label(RichText::new(ic::WARNING).color(Tokens::get(ui.ctx()).danger)).on_hover_text(tr(other.label));
                    }
                }
            })
        });
    }
}
