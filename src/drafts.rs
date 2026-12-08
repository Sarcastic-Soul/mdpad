//! Unsaved text kept on disk while mdpad runs, so a crash or power cut does
//! not lose it. A draft is removed when its tab is saved or closed, so drafts
//! found at startup were left by a run that did not exit cleanly.
//!
//! Each draft is a JSON file in `~/.local/share/mdpad/drafts/`.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Draft {
    #[serde(skip)]
    pub id: String,
    /// The file the text belongs to; `None` for an untitled tab.
    pub path: Option<PathBuf>,
    pub text: String,
}

fn dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("mdpad").join("drafts"))
}

/// A new id, unique within this machine for practical purposes.
pub fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_nanos())
        .unwrap_or(0);
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn save(id: &str, path: Option<PathBuf>, text: String) {
    let Some(dir) = dir() else {
        return;
    };
    let draft = Draft {
        id: id.to_string(),
        path,
        text,
    };
    let result = (|| -> anyhow::Result<()> {
        std::fs::create_dir_all(&dir)?;
        let file = dir.join(format!("{id}.json"));
        let tmp = dir.join(format!(".{id}.json.tmp"));
        std::fs::write(&tmp, serde_json::to_vec(&draft)?)?;
        std::fs::rename(&tmp, &file)?;
        Ok(())
    })();
    if let Err(err) = result {
        eprintln!("mdpad: could not save draft: {err}");
    }
}

pub fn remove(id: &str) {
    if let Some(dir) = dir() {
        _ = std::fs::remove_file(dir.join(format!("{id}.json")));
    }
}

/// Drafts left by an earlier run, oldest first.
pub fn left_over() -> Vec<Draft> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut drafts: Vec<(std::time::SystemTime, Draft)> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| {
            let path = entry.path();
            let id = path.file_stem()?.to_string_lossy().to_string();
            let modified = entry.metadata().and_then(|meta| meta.modified()).ok()?;
            let mut draft: Draft = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
            draft.id = id;
            Some((modified, draft))
        })
        .collect();
    drafts.sort_by_key(|(modified, _)| *modified);
    drafts.into_iter().map(|(_, draft)| draft).collect()
}
