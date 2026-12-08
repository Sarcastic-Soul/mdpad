//! Things mdpad remembers between runs: recent files, where the caret was in
//! each file, and the window size. Saved as JSON in
//! `~/.local/share/mdpad/state.json`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 30;
const MAX_POSITIONS: usize = 300;

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct CaretPosition {
    /// 0-based line.
    pub line: u32,
    /// 0-based column, in UTF-16 units (as the editor counts).
    pub column: u32,
    /// Order of last use, to drop the oldest entries.
    pub used: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    pub positions: HashMap<PathBuf, CaretPosition>,
    pub window: Option<WindowSize>,
    /// Files open in the last window that closed, to open again next time.
    pub session: Vec<PathBuf>,
    pub session_active: usize,
    counter: u64,
}

impl Global for AppState {}

impl AppState {
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    fn path() -> Option<PathBuf> {
        dirs::data_dir().map(|dir| dir.join("mdpad").join("state.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        let result = (|| -> anyhow::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_string(self)?)?;
            std::fs::rename(&tmp, &path)?;
            Ok(())
        })();
        if let Err(err) = result {
            eprintln!("mdpad: could not save state: {err}");
        }
    }

    /// Change the state and save it.
    pub fn update(cx: &mut App, edit: impl FnOnce(&mut Self)) {
        let mut state = Self::global(cx).clone();
        edit(&mut state);
        state.save();
        cx.set_global(state);
    }

    pub fn add_recent(&mut self, path: &Path) {
        self.recent.retain(|recent| recent != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
    }

    pub fn set_position(&mut self, path: &Path, line: u32, column: u32) {
        self.counter += 1;
        self.positions.insert(
            path.to_path_buf(),
            CaretPosition {
                line,
                column,
                used: self.counter,
            },
        );
        if self.positions.len() > MAX_POSITIONS {
            let mut by_age: Vec<_> = self
                .positions
                .iter()
                .map(|(path, position)| (position.used, path.clone()))
                .collect();
            by_age.sort();
            for (_, path) in by_age
                .into_iter()
                .take(self.positions.len() - MAX_POSITIONS)
            {
                self.positions.remove(&path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn recent_moves_to_front_without_duplicates() {
        let mut state = AppState::default();
        state.add_recent(Path::new("/a"));
        state.add_recent(Path::new("/b"));
        state.add_recent(Path::new("/a"));
        assert_eq!(state.recent, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
    }

    #[::core::prelude::v1::test]
    fn positions_drop_the_oldest() {
        let mut state = AppState::default();
        for index in 0..MAX_POSITIONS + 5 {
            state.set_position(Path::new(&format!("/f{index}")), 1, 1);
        }
        assert_eq!(state.positions.len(), MAX_POSITIONS);
        assert!(!state.positions.contains_key(Path::new("/f0")));
        assert!(
            state
                .positions
                .contains_key(Path::new(&format!("/f{}", MAX_POSITIONS + 4)))
        );
    }
}
