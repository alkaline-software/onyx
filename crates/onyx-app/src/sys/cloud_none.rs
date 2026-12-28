//! `cloud.rs` where the system has none of it: a file is read and written as
//! it is, nothing is put aside, and a folder is nobody else's.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use file_core::together::{Aside, Cloud};

struct Files;

impl Cloud for Files {
    fn aside(&self, _: &Path) -> Vec<Aside> {
        Vec::new()
    }

    fn joined(&self, _: &Path, _: &[String]) {}
}

pub fn here() -> Arc<dyn Cloud + Send + Sync> {
    Arc::new(Files)
}

pub fn keeps_versions(_: &Path) -> bool {
    false
}

pub fn all_aside(_: &Path) -> Vec<PathBuf> {
    Vec::new()
}

pub fn bring_aside(_: &Path) {}

pub fn as_told(_: &Path, at: PathBuf) -> PathBuf {
    at
}

pub fn synced(_: &Path) -> bool {
    false
}

pub fn sent(_: &Path) -> bool {
    false
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shared {
    pub mine: bool,
    pub read_only: bool,
    pub by: Option<String>,
}

pub fn shared(_: &Path) -> Option<Shared> {
    None
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Changed(PathBuf),
    Aside(PathBuf),
    Moved(PathBuf, PathBuf),
    Went(PathBuf),
    Sharing,
}

pub struct Hearing;

impl Hearing {
    pub fn of(_: &Path, _: impl Fn(Heard) + Send + Sync + 'static) -> Self {
        Self
    }

    pub fn listen(&self, _: bool) {}
}
