//! State kept only while a dialog is present in the stack.

#[derive(Clone, Copy)]
pub(super) struct DialogLayer {
    pub veil: egui::LayerId,
    pub layer: egui::LayerId,
    pub window: egui::Id,
    pub covered_focus: Option<egui::Id>,
}
