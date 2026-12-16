//! Native macOS menus from TextureCraft's catalog and current shortcut assignments.

use craft_keymap::{CommandRef, Platform};
use craft_menu::{Gate, Item, ItemKind, ItemRole, LanguageChoice, LanguageLabels, LanguageMenu, LanguageRow, Layout, LayoutOptions, MenuRole, Node, Row};
use craft_ui::runtime::windows::WindowHost;
use serde_json::json;

use super::{CATALOG, TOP, checked, enabled, invoke, item_label, submenu_enabled};
use crate::TextureCraftApp;
use crate::i18n::{self, tr};
use crate::theme::Brightness;

pub(crate) fn install(app: &mut TextureCraftApp, ctx: &egui::Context) {
    app.bindings.sync(&app.ui.keymap, Platform::Mac);
    let bar = layout(app, &states(app)).bar;
    app.native_menu = craft_menu::mac::install(ctx, &bar);
    // The minimal menu still sends Quit through the window's unsaved-changes prompt.
    if app.native_menu.is_none()
        && let Err(error) = craft_menu::mac::install_app_menu(ctx, crate::os_window::name())
    {
        log::warn!("could not install the app menu: {error}");
    }
}

fn language(app: &TextureCraftApp) -> Node {
    let current = match app.ui.prefs.language.as_str() {
        i18n::SYSTEM_LANGUAGE => LanguageChoice::Automatic,
        code => LanguageChoice::Code(code.to_owned()),
    };
    let rows = i18n::LANGUAGES.iter().filter(|lang| i18n::available(lang.code)).map(|lang| LanguageRow::new(lang.code, lang.name)).collect();
    let mut labels = LanguageLabels::default();
    labels.automatic = tr("Default (System Language)").into();
    LanguageMenu::new(rows, current).submenu(&labels)
}

fn brightness(app: &TextureCraftApp) -> Node {
    let rows = Brightness::ALL
        .into_iter()
        .map(|level| {
            let command = CommandRef::with_params("ui.brightness", json!({"level": level.label()}));
            Item::new(command, tr(level.label())).radio(level == app.ui.prefs.brightness).into()
        })
        .collect();
    Node::submenu(tr("Appearance"), rows).role(ItemRole::Appearance)
}

type States = [(bool, Option<bool>); CATALOG.len()];

fn states(app: &TextureCraftApp) -> States {
    std::array::from_fn(|at| {
        let id = CATALOG[at].id;
        (!id.is_empty() && enabled(app, id), checked(app, id))
    })
}

fn layout(app: &TextureCraftApp, states: &States) -> Layout {
    let keymap = app.bindings.menu_keymap();
    let mut rows = Vec::with_capacity(CATALOG.len() + app.ui.recent.len());
    let mut updates = None;
    let mut discord = None;
    for (item, &(enabled, checked)) in CATALOG.iter().zip(states) {
        let path: Vec<_> = std::iter::once(item.menu).chain(item.sub).collect();
        if item.label == "-" {
            rows.push(Row::separator(&path));
            continue;
        }
        if item.id == "ui.recent.clear" && !app.ui.recent.is_empty() {
            for path_name in &app.ui.recent {
                let open = CommandRef::with_params("ui.openRecent", json!({"path": path_name}));
                rows.push(Row::new(&path, open, path_name));
            }
            rows.push(Row::separator(&path));
        }
        let command = CommandRef::new(item.id);
        let shortcut = keymap.shown_chord(&command);
        let link = match item.id {
            "ui.help.checkForUpdates" => Some((&mut updates, "Check for Updates…")),
            "ui.help.discord" => Some((&mut discord, "Join the ArtCraft Discord…")),
            _ => None,
        };
        if let Some((slot, label)) = link {
            let mut link = Item::new(command, tr(label)).english(label).enabled(enabled);
            link.shortcut = shortcut;
            *slot = Some(Node::Item(link));
            continue;
        }
        let mut row = Row::new(&path, command, item_label(app, item)).english(item.label).enabled(enabled);
        row.shortcut = shortcut;
        if let Some(on) = checked {
            row.kind = ItemKind::Check(on);
        }
        rows.push(row);
    }

    let mut bar = craft_menu::from_items(&TOP, &rows);
    for (name, role) in [("File", MenuRole::File), ("Edit", MenuRole::Edit), ("Window", MenuRole::Window), ("Help", MenuRole::Help)] {
        bar.tag_menu(name, role);
    }
    bar.tag_item(&CommandRef::new("ui.about"), ItemRole::About);
    bar.tag_item(&CommandRef::new("ui.settings"), ItemRole::Settings);
    bar.tag_item(&CommandRef::new("ui.quit"), ItemRole::Quit);
    for menu in &mut bar.menus {
        menu.title = tr(&menu.title).to_owned();
        for node in &mut menu.children {
            if let Node::Submenu { label, enabled, .. } = node {
                *enabled = submenu_enabled(app, label);
                *label = tr(label).to_owned();
            }
        }
        if menu.role == MenuRole::Edit {
            menu.children.extend([language(app), brightness(app)]);
        }
    }
    let label = |s| tr(s).to_owned();
    let keys = |chord: &craft_keymap::Chord| keymap.holder(chord);
    let options = LayoutOptions::new(crate::os_window::name()).label(&label).keys(&keys);
    let mut layout = craft_menu::mac_layout(&bar, &options);
    if let Some(menu) = layout.bar.menus.first_mut() {
        // mac_layout supplies Cmd+Q. An explicit replacement or removal still belongs to the user.
        for node in &mut menu.children {
            if let Node::Item(item) = node
                && item.role == Some(ItemRole::Quit)
                && app.ui.keymap.contains_key(&item.command.id)
            {
                item.shortcut = keymap.shown_chord(&item.command);
                item.layout_shortcut = false;
            }
        }
        if let Some(at) = menu.children.iter().position(|n| matches!(n, Node::Item(item) if item.role == Some(ItemRole::About))) {
            menu.children.splice(at + 1..at + 1, updates.into_iter().chain(discord));
        }
    }
    layout
}

fn gate(app: &TextureCraftApp, ctx: &egui::Context) -> Gate {
    Gate::default()
        .modal(crate::docking::input_blocked(app, ctx) || app.ui.windows.unsaved.is_some())
        .recording_shortcut(app.ui.windows.editing_shortcuts() || crate::keymap::capturing(ctx))
        .text_editing(WindowHost::of(ctx).typing())
}

pub(crate) fn clicks(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let Some(native) = &mut app.native_menu else { return };
    for command in native.take_clicks(ctx) {
        if !gate(app, ctx).allows_command(&command) {
            continue;
        }
        match command.id.as_str() {
            craft_menu::LANGUAGE_COMMAND => {
                let code = match LanguageChoice::from_command(&command) {
                    Some(LanguageChoice::Automatic) => i18n::SYSTEM_LANGUAGE.into(),
                    Some(LanguageChoice::Code(code)) => code,
                    _ => continue,
                };
                i18n::set_language(&code);
                app.ui.prefs.language = code;
            }
            "ui.brightness" => {
                if let Some(level) = Brightness::ALL.into_iter().find(|level| command.params["level"] == level.label()) {
                    app.ui.prefs.brightness = level;
                }
            }
            "ui.openRecent" => {
                if let Some(path) = command.params["path"].as_str() {
                    crate::windows::open_path(app, path);
                }
            }
            id => invoke(app, ctx, id),
        }
    }
}

pub(crate) fn sync(app: &mut TextureCraftApp, ctx: &egui::Context) {
    let Some(mut native) = app.native_menu.take() else { return };
    native.set_gate(gate(app, ctx));
    // Settings can apply a new binding in the UI pass, after the frame's keyboard dispatch.
    app.bindings.sync(&app.ui.keymap, Platform::Mac);
    let states = states(app);
    let prefs = &app.ui.prefs;
    let project = (app.session.project_open, app.session.tool.tool.label(), &app.ui.recent);
    let inputs = (project, prefs.language.as_str(), prefs.brightness.label(), &app.ui.keymap, &states);
    native.sync_with(&inputs, || layout(app, &states));
    app.native_menu = Some(native);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_menu_keeps_file_and_yields_the_settings_key_to_a_saved_command() {
        let session = texturecraft_engine::Session::closed().unwrap();
        let mut harness =
            egui_kittest::Harness::builder().with_context_setup(crate::framework::install_headless).build_eframe(|cc| TextureCraftApp::new(cc, session));
        let app = harness.state_mut();
        let recent = "recent.tcraft";
        app.ui.recent.push(recent.into());
        app.ui.keymap.insert("file.open".into(), "Ctrl+Comma".into());
        app.ui.keymap.insert("ui.quit".into(), String::new());
        app.bindings.sync(&app.ui.keymap, Platform::Mac);
        let bar = layout(app, &states(app)).bar;
        let [application, file, ..] = &bar.menus[..] else { panic!("missing menu") };
        assert_eq!(application.role, MenuRole::App);
        assert_eq!(file.role, MenuRole::File);
        let file = craft_menu::MenuBar::new(vec![file.clone()]);
        assert!(file.find(&CommandRef::with_params("ui.openRecent", json!({"path": recent}))).is_some());
        assert_eq!(file.find(&CommandRef::new("file.open")).unwrap().shortcut, crate::keymap::parse("Ctrl+Comma"));
        assert!(bar.find(&CommandRef::new("ui.settings")).unwrap().shortcut.is_none());
        assert!(bar.find(&CommandRef::new("ui.quit")).unwrap().shortcut.is_none());
        for id in ["ui.about", "ui.help.checkForUpdates", "ui.help.discord", "ui.settings", "ui.quit"] {
            assert!(application.children.iter().any(|n| matches!(n, Node::Item(item) if item.command.id == id)), "{id}");
            assert_eq!(bar.items().iter().filter(|item| item.command.id == id).count(), 1, "{id}");
        }
    }
}
