use std::sync::Arc;

use tauri::State;

use crate::error::AppResult;
use crate::settings::{self, WindowState};
use crate::state::Shared;

#[tauri::command]
pub fn load_window_state(shared: State<'_, Arc<Shared>>) -> AppResult<Option<WindowState>> {
    Ok(settings::load_window(&shared.data_root))
}
