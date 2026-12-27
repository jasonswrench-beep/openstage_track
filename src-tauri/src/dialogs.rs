use tauri::plugin::{Plugin, TauriPlugin};
use tauri::{AppHandle, Wry};

type Problem = Box<dyn std::error::Error>;

/// Tauri's file dialogs without the script that comes with them.
///
/// The script replaces `alert` and `confirm`, and on Windows it lands in the
/// course as well. There, `confirm` would give the course a promise in place of
/// the learner's answer, and `alert` would show nothing.
pub struct Dialogs(TauriPlugin<Wry>);

pub fn init() -> Dialogs {
    Dialogs(tauri_plugin_dialog::init())
}

impl Plugin<Wry> for Dialogs {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn initialize(&mut self, app: &AppHandle, config: serde_json::Value) -> Result<(), Problem> {
        self.0.initialize(app, config)
    }
}
