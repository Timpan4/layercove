//! Shared validation for ZIP-backed library uploads and 3MF artifacts.
use crate::{ApiError, ApiResult};
use std::fs::File;
use zip::ZipArchive;

/// Orca streams its archives with ZIP data descriptors. In that case
/// decompressed_size() is unknown, but the completed central directory still
/// contains the member sizes. Readers also limit the bytes they actually read.
pub(crate) fn check_size(archive: &ZipArchive<File>, limit: u64) -> ApiResult<()> {
    let too_large = || ApiError::new(413, "Archive exceeds the extraction limit");
    if archive.len() > 10_000 {
        return Err(too_large());
    }
    if archive.has_duplicate_names() {
        return Err(ApiError::bad("Duplicate ZIP entries"));
    }
    let mut remaining = limit;
    for i in 0..archive.len() {
        let entry = archive
            .by_index_data(i)
            .map_err(|_| ApiError::bad("Invalid ZIP directory"))?;
        remaining = remaining.checked_sub(entry.size()).ok_or_else(too_large)?;
    }
    Ok(())
}
