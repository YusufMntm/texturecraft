//! The dialogs that hold the input while they are open, one over another.

use crate::dialog_layer::DialogLayer;
use crate::state::Windows;
use crate::theme::Tokens;

/// Each entry pairs the veil and window layers with the window widget that can receive focus.
#[derive(Clone, Default)]
pub(crate) struct HeldDialogs {
    open: Vec<DialogLayer>,
    this_frame: Vec<DialogLayer>,
    root_focus: Option<egui::Id>,
    pending_focus: Option<egui::Id>,
    project: u64,
}

impl HeldDialogs {
    fn id() -> egui::Id {
        egui::Id::unique("held_dialogs")
    }

    /// The layer of the dialog or window made with `id` by `windows::dialog` or `windows::window`.
    pub(crate) fn layer(id: &str) -> egui::LayerId {
        egui::LayerId::new(egui::Order::Middle, egui::Id::unique(id))
    }

    /// The layer that owns input before this pass registers the app and framework modals.
    pub(crate) fn input_layer(ctx: &egui::Context, windows: &Windows) -> Option<egui::LayerId> {
        // About can be requested before drawing, while egui still reports the previous pass
        ctx.memory(|memory| memory.top_modal_layer()).or_else(|| windows.about.then(|| Self::layer(crate::windows::ABOUT_DIALOG_ID)))
    }

    /// Viewport popups also wait for dialogs registered in this pass.
    pub(crate) fn blocks_background_popup(ctx: &egui::Context) -> bool {
        ctx.memory_mut(|memory| {
            // egui reports the modal layer from the previous pass
            memory.top_modal_layer().is_some() || !memory.data.get_temp_mut_or_default::<Self>(Self::id()).this_frame.is_empty()
        })
    }

    /// Focusing the window itself leaves Enter to the dialog's default action.
    pub(crate) fn focused_control(memory: &egui::Memory) -> Option<egui::Id> {
        memory.focused().filter(|id| Some(*id) != memory.data.get_temp::<egui::Id>(Self::id()))
    }

    /// Whether a window can take input. Disabling it stops accessibility actions that bypass pointer hit-testing.
    pub(crate) fn accepts_input(ctx: &egui::Context, id: &str) -> bool {
        ctx.memory(|memory| memory.allows_interaction(Self::layer(id)))
    }

    /// Place the veil below this dialog. The final order is set once all windows have been drawn.
    pub(crate) fn hold(ctx: &egui::Context, window: &egui::Response) {
        let layer = window.layer_id;
        let screen = ctx.content_rect();
        let veil = Tokens::get(ctx).backdrop;
        let backdrop = egui::Area::new(layer.id.with("backdrop")).order(egui::Order::Middle).fixed_pos(screen.min).constrain(false).show(ctx, |ui| {
            ui.painter().rect_filled(screen, 0.0, veil);

            // The veil absorbs pointer input without becoming a Tab stop
            ui.allocate_rect(screen, egui::Sense::CLICK | egui::Sense::DRAG);
        });

        // A sublayer follows its parent so the veil leaves its dialog visible
        ctx.set_sublayer(backdrop.response.layer_id, layer);
        let dialog = DialogLayer { veil: backdrop.response.layer_id, layer, window: window.id, covered_focus: None };
        ctx.data_mut(|data| data.get_temp_mut_or_default::<HeldDialogs>(Self::id()).this_frame.push(dialog));
    }

    /// Keep the opening order even when the drawing order differs.
    fn update(&mut self, prior_focus: Option<egui::Id>, project: u64) {
        if self.project != project {
            self.project = project;
            self.root_focus = None;
            self.pending_focus = None;
            for dialog in &mut self.open {
                dialog.covered_focus = None;
            }
        }

        let previous = self.open.last().map(|dialog| dialog.layer);
        if previous.is_none() && !self.this_frame.is_empty() {
            self.root_focus = prior_focus.or(self.pending_focus);
        }

        self.open.retain(|dialog| self.this_frame.iter().any(|shown| shown.layer == dialog.layer));
        for dialog in self.this_frame.drain(..) {
            if !self.open.iter().any(|open| open.layer == dialog.layer) {
                self.open.push(dialog);
            }
        }

        if previous == self.open.last().map(|dialog| dialog.layer) {
            return;
        }

        if let Some(covered) = self.open.iter_mut().find(|dialog| Some(dialog.layer) == previous) {
            covered.covered_focus = prior_focus.filter(|id| *id != covered.window);
        }

        // The newly exposed controls are disabled until egui advances its modal layer
        self.pending_focus = match self.open.last_mut() {
            Some(dialog) => dialog.covered_focus.take(),
            None => self.root_focus.take(),
        };
    }

    /// Hold input at the last opened dialog. Restore focus only to controls still present in the exposed layer.
    pub(crate) fn stack(ctx: &egui::Context, prior_focus: Option<egui::Id>, project: u64) {
        let (repaint, outline) = ctx.memory_mut(|memory| {
            let previous = memory.top_modal_layer();
            let held = memory.data.get_temp_mut_or_default::<HeldDialogs>(Self::id());
            held.update(prior_focus, project);

            let top = held.open.last().copied();
            let changed = previous != top.map(|dialog| dialog.layer);
            let restore = if changed { None } else { held.pending_focus.take() };
            let repaint = held.pending_focus.is_some();

            if let Some(dialog) = top {
                if held.open.len() == 1 {
                    memory.areas_mut().set_layer_order(&[dialog.veil]);
                } else {
                    let veils: Vec<_> = held.open.iter().map(|entry| entry.veil).collect();
                    memory.areas_mut().set_layer_order(&veils);
                }

                memory.set_modal_layer(dialog.layer);
                if changed {
                    memory.data.insert_temp(Self::id(), dialog.window);
                }

                // The window itself is outside the Tab order and egui clears its focus during layout
                let entering = changed && previous.is_none_or(|layer| layer.order == egui::Order::Middle);
                if (entering || prior_focus == Some(dialog.window)) && memory.focused().is_none_or(|id| Some(id) == prior_focus) {
                    memory.request_focus(dialog.window);
                }
            } else if previous.is_some() {
                memory.data.remove::<egui::Id>(Self::id());
            }

            if let Some(id) = restore
                && Self::focused_control(memory).is_none()
                && memory.focus_candidates().iter().any(|candidate| candidate.id == id && top.is_none_or(|dialog| candidate.layer == dialog.layer))
            {
                memory.request_focus(id);
            }

            let outline =
                top.filter(|dialog| memory.has_focus(dialog.window)).and_then(|dialog| memory.area_rect(dialog.layer.id).map(|rect| (dialog.layer, rect)));
            (repaint, outline)
        });

        if let Some((layer, rect)) = outline {
            let style = ctx.global_style();
            ctx.layer_painter(layer).rect_stroke(rect, style.visuals.window_corner_radius, style.visuals.selection.stroke, egui::StrokeKind::Inside);
        }

        if repaint {
            ctx.request_repaint();
        }
    }
}
