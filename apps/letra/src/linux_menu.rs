//! The Linux desktop's global menu: Letra's menus ([`letra_ui_egui::global_menu`]) handed to the
//! shared `nodalia-global-menu` exporter, which puts them in the desktop's top bar (Nodalia's).
//!
//! A window on Wayland has no global id, so only a registrar that pairs a menu with its window by
//! process can show it: Nodalix's. With any other registrar, or none, nothing is registered and
//! Letra works as before: its ribbon is its menu. Keys stay with the window.

use std::collections::HashMap;

use letra_ui_egui::global_menu::{Backend, Item, MenuBar, Node};
use nodalia_global_menu::{Action, Entry, GlobalMenu, Menu};

/// The exporter, and the bar's items by the id the top bar reports back.
struct LinuxMenu {
    exporter: GlobalMenu,
    items: HashMap<String, Item>,
}

/// What an item is called to the exporter: the command and its params, so the id stays the same
/// while the bar changes around it.
fn id_of(item: &Item) -> String {
    format!("{}\u{1f}{}", item.command, item.params)
}

/// The bar as the exporter takes it, and its items by id.
fn menus(bar: &MenuBar) -> (Vec<Menu>, HashMap<String, Item>) {
    let mut items = HashMap::new();
    let menus = bar
        .menus
        .iter()
        .map(|menu| {
            let entries = menu
                .items
                .iter()
                .map(|node| match node {
                    Node::Separator => Entry::Separator,
                    Node::Item(item) => {
                        let id = id_of(item);
                        items.entry(id.clone()).or_insert_with(|| item.clone());
                        Entry::Action(Action::new(id, item.label.clone()).enabled(item.enabled))
                    }
                })
                .collect();
            Menu::new(menu.title.clone(), entries)
        })
        .collect();
    (menus, items)
}

impl Backend for LinuxMenu {
    fn sync(&mut self, bar: &MenuBar) {
        let (menus, items) = menus(bar);
        self.items = items;
        self.exporter.update(&menus);
    }

    fn drain(&mut self) -> Vec<Item> {
        self.exporter.take().into_iter().filter_map(|id| self.items.get(&id).cloned()).collect()
    }
}

/// Export the menus and register them with the desktop's registrar, now and whenever one
/// appears. `None` off Wayland or without a session bus.
pub fn install(ctx: &egui::Context, app: &letra_ui_egui::WordApp, wayland: bool) -> Option<Box<dyn Backend>> {
    if !wayland {
        return None;
    }
    let (menus, items) = menus(&letra_ui_egui::global_menu::bar(app));
    let wake = ctx.clone();
    let Some(exporter) = GlobalMenu::start(&menus, move || wake.request_repaint()) else {
        log::info!("global menu: no session bus");
        return None;
    };
    log::info!("global menu: {}", if exporter.shown() { "shown in the desktop's top bar" } else { "no registrar that shows it" });
    Some(Box::new(LinuxMenu { exporter, items }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use letra_ui_egui::global_menu::Menu as BarMenu;

    fn item(label: &str, command: &'static str, enabled: bool) -> Node {
        Node::Item(Item { label: label.into(), command, params: serde_json::json!({}), enabled })
    }

    fn bar() -> MenuBar {
        MenuBar {
            menus: vec![BarMenu {
                title: "File".into(),
                items: vec![item("New_Doc", "file.new", true), Node::Separator, item("Soon", "file.soon", false)],
            }],
        }
    }

    #[test]
    fn the_bar_maps_to_menus_with_enabled_states_and_a_separator() {
        let (menus, items) = menus(&bar());
        assert_eq!(menus.len(), 1);
        let first = menus.first().map(|m| m.entries.as_slice()).unwrap_or_default();
        assert!(matches!(first.first(), Some(Entry::Action(a)) if a.label == "New_Doc" && a.enabled));
        assert!(matches!(first.get(1), Some(Entry::Separator)));
        assert!(matches!(first.get(2), Some(Entry::Action(a)) if !a.enabled));
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn an_item_is_found_again_by_the_id_the_top_bar_reports() {
        let (menus, items) = menus(&bar());
        let id = match menus.first().and_then(|m| m.entries.first()) {
            Some(Entry::Action(a)) => a.id.clone(),
            _ => String::new(),
        };
        assert_eq!(items.get(&id).map(|i| i.command), Some("file.new"));
    }
}
