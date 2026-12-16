//! Shared window builder for dialogs that hold input.

use crate::held_dialogs::HeldDialogs;

/// Captures egui's window response so focus can land on the named window without activating a button.
pub(crate) struct HeldDialog<'a> {
    window: egui::Window<'a>,
    open: bool,
}

impl<'a> HeldDialog<'a> {
    pub(crate) fn new(window: egui::Window<'a>, open: bool) -> Self {
        Self { window, open }
    }

    pub(crate) fn configure(mut self, configure: impl FnOnce(egui::Window<'a>) -> egui::Window<'a>) -> Self {
        self.window = configure(self.window);
        self
    }

    pub(crate) fn show(self, ctx: &egui::Context, content: impl FnOnce(&mut egui::Ui)) {
        if let Some(shown) = self.window.show(ctx, content)
            && self.open
        {
            HeldDialogs::hold(ctx, &shown.response);
        }
    }
}
