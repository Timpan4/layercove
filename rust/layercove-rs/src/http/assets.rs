//! A new HTML document and its lazy imports may reach different replicas.
//! Publish only immutable Vite chunks before accepting traffic. Each image
//! continues to serve its own HTML, manifest, and service worker.
use crate::{ApiError, ApiResult, App};
use std::{
    fs::{self, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

pub(super) fn is_chunk(name: &str) -> bool {
    static CHUNK: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^[a-zA-Z0-9_][a-zA-Z0-9._-]*-[a-zA-Z0-9_-]{8}\.[a-zA-Z0-9]+$").unwrap()
    });
    CHUNK.is_match(name)
}

pub(super) async fn publish(app: &App, assets: &Path) -> ApiResult<Option<Arc<PathBuf>>> {
    if !matches!(
        std::env::var("LAYERCOVE_SHARE_ASSETS").as_deref(),
        Ok("true" | "1")
    ) {
        return Ok(None);
    }
    let target = app.file(".layercove-assets")?;
    let source = assets.join("assets");
    tokio::task::spawn_blocking(move || {
        fs::create_dir_all(&target)?;
        for item in fs::read_dir(source)? {
            let item = item?;
            let name = item.file_name();
            if !item.file_type()?.is_file() || !name.to_str().is_some_and(is_chunk) {
                continue;
            }
            let destination = target.join(name);
            if !destination.try_exists()? {
                let mut temp = tempfile::NamedTempFile::new_in(&target)?;
                io::copy(&mut File::open(item.path())?, temp.as_file_mut())?;
                temp.as_file().sync_all()?;
                match temp.persist_noclobber(&destination) {
                    Ok(_) => continue,
                    Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.error.into()),
                }
            }
            // Concurrent publishers must agree on every byte for a given URL.
            let prior = destination.symlink_metadata()?;
            if !prior.is_file()
                || prior.len() != item.metadata()?.len()
                || fs::read(&destination)? != fs::read(item.path())?
            {
                return Err(ApiError::conflict("Conflicting shared frontend asset"));
            }
        }
        Ok(Some(Arc::new(target)))
    })
    .await
    .map_err(|_| ApiError::internal("Publishing frontend assets failed"))?
}
