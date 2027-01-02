//! 角色、光锥和行迹基础数据。

pub mod models;
pub use crate::currency_wars::{PlayableData, templates};
pub mod traces;

pub use models::*;
pub use templates::*;
pub use traces::*;

use serde::de::DeserializeOwned;
use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

/// A missing or invalid reference file, including its path.
#[derive(Debug)]
pub struct ReferenceLoadError {
    /// The file that could not be loaded.
    pub path: PathBuf,
    /// The original I/O or deserialization error.
    pub cause: Box<dyn std::error::Error + Send + Sync>,
}

impl fmt::Display for ReferenceLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.cause)
    }
}

impl std::error::Error for ReferenceLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.cause.as_ref())
    }
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, ReferenceLoadError> {
    let source = fs::read(path).map_err(|cause| ReferenceLoadError {
        path: path.to_owned(),
        cause: Box::new(cause),
    })?;
    serde_json::from_slice(&source).map_err(|cause| ReferenceLoadError {
        path: path.to_owned(),
        cause: Box::new(cause),
    })
}
