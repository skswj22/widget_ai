use super::autostart;
use super::modes::{self, Shared, Theme, Widgets, clean};
use crate::{
    update::Found,
    usage::{model::Tool, providers, refresh},
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
pub struct Choice {
    tool: Tool,
    selected: bool,
    installed: bool,
}

#[derive(Serialize)]
pub struct Picker {
    first: bool,
    tools: Vec<Choice>,
    theme: Theme,
    fast: bool,
    autostart: bool,
    update: Option<String>,
    #[serde(flatten)]
    widgets: Widgets,
}

/// Picked tools come first in their saved order. The first run picks whatever is installed.
fn choices(saved: Option<&[Tool]>, installed: impl Fn(Tool) -> bool) -> Vec<Choice> {
    let mut rows = Tool::ALL.map(|tool| {
        let installed = installed(tool);
        Choice {
            tool,
            selected: saved.map_or(installed, |tools| tools.contains(&tool)),
            installed,
        }
    });
    rows.sort_by_key(|row| {
        let place = saved.and_then(|tools| tools.iter().position(|tool| *tool == row.tool));
        (!row.selected, place)
    });
    rows.into()
}

#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    Widget,
    Popup,
}

pub fn settings_place(desktop_visible: bool, popup_visible: bool) -> Place {
    if desktop_visible && !popup_visible {
        Place::Widget
    } else {
        Place::Popup
    }
}

#[tauri::command]
pub fn picker(state: State<'_, Shared>, found: State<'_, Found>) -> Picker {
    let current = state.modes();
    let widgets = Widgets::from(&current);
    let saved = current.tools;
    Picker {
        first: saved.is_none(),
        tools: choices(saved.as_deref(), providers::installed),
        theme: current.theme,
        fast: current.fast == Some(true),
        autostart: autostart::enabled(),
        update: found.version(),
        widgets,
    }
}

#[tauri::command]
pub fn choose_tools(app: AppHandle, tools: Vec<Tool>) {
    if let Some(tools) = clean(tools) {
        refresh::choose(&app, tools.clone());
        modes::change(&app, |m| m.tools = Some(tools));
        // The other window may still show the settings with the old choice.
        let _ = app.emit("tools-chosen", ());
        if app.state::<Shared>().fast() {
            std::thread::spawn(move || modes::sync_link(&app));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_order() {
        let shown = |saved: Option<&[Tool]>| -> Vec<_> {
            choices(saved, |tool| tool != Tool::Codex)
                .iter()
                .map(|c| (c.tool, c.selected, c.installed))
                .collect()
        };
        assert_eq!(
            shown(None),
            [
                (Tool::Claude, true, true),
                (Tool::Agy, true, true),
                (Tool::Codex, false, false)
            ]
        );
        assert_eq!(
            shown(Some(&[Tool::Agy, Tool::Codex])),
            [
                (Tool::Agy, true, true),
                (Tool::Codex, true, false),
                (Tool::Claude, false, true)
            ]
        );
    }

    #[test]
    fn settings_open_where_visible() {
        assert_eq!(settings_place(true, true), Place::Popup);
        assert_eq!(settings_place(true, false), Place::Widget);
        assert_eq!(settings_place(false, false), Place::Popup);
    }

    #[test]
    fn chosen_tools_are_checked() {
        assert_eq!(clean(vec![]), None);
        assert_eq!(
            clean(vec![Tool::Claude, Tool::Agy, Tool::Claude]),
            Some(vec![Tool::Claude, Tool::Agy])
        );
    }
}
