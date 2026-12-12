//! External paths are labels for the database. Walk every component without
//! following links, then use only single names relative to the open directory.
use super::*;
use rustix::fs::{
    AtFlags, Dir, FileType, Mode, OFlags, RenameFlags, openat, renameat_with, statat, unlinkat,
};
use std::{fs::File, io, path::Component};

pub(in crate::library) struct Directory(File);

impl Directory {
    pub(super) fn open(path: &DiskPath) -> io::Result<Self> {
        let mut dir = File::open("/")?;
        for component in path.components() {
            match component {
                Component::RootDir => continue,
                Component::Normal(name) => {
                    dir = openat(
                        &dir,
                        name,
                        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::DIRECTORY | OFlags::NOFOLLOW,
                        Mode::empty(),
                    )?
                    .into();
                }
                _ => return Err(io::ErrorKind::InvalidInput.into()),
            }
        }
        Ok(Self(dir))
    }

    pub(super) fn entries(&self) -> io::Result<Vec<(String, FileType)>> {
        let mut entries = Vec::new();
        for entry in Dir::read_from(&self.0)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            let stat = statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
            entries.push((name.to_owned(), FileType::from_raw_mode(stat.st_mode)));
        }
        Ok(entries)
    }

    pub(super) fn file(&self, name: &str) -> io::Result<File> {
        let file: File = openat(
            &self.0,
            name,
            OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY,
            Mode::empty(),
        )?
        .into();
        if !file.metadata()?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(file)
    }

    pub(super) fn exists(path: &DiskPath) -> io::Result<bool> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
        match Self::open(parent)
            .and_then(|dir| statat(dir.0, name, AtFlags::SYMLINK_NOFOLLOW).map_err(Into::into))
        {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    fn matches(&self, name: &str, file: &File) -> io::Result<bool> {
        let current = statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
        let original = rustix::fs::fstat(file)?;
        Ok(current.st_dev == original.st_dev && current.st_ino == original.st_ino)
    }

    pub(in crate::library) fn remove(&self, name: &str, file: &File) -> io::Result<()> {
        if !self.matches(name, file)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(unlinkat(&self.0, name, AtFlags::empty())?)
    }
}

// Staging and publication stay on the same filesystem even on removable mounts.
pub(in crate::library) struct Upload {
    dir: Directory,
    file: File,
    name: String,
}

impl Upload {
    pub(in crate::library) fn stage(parent: &DiskPath, mut source: File) -> ApiResult<Self> {
        let dir = Directory::open(parent)?;
        let name = format!(".{}.tmp", uuid::Uuid::new_v4().simple());
        let file = openat(
            &dir.0,
            name.as_str(),
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(io::Error::from)?;
        let mut upload = Self {
            dir,
            file: file.into(),
            name,
        };
        io::copy(&mut source, &mut upload.file)?;
        upload.file.sync_all()?;
        Ok(upload)
    }

    pub(in crate::library) fn publish(mut self, name: &str) -> ApiResult<()> {
        check_name(name)?;
        if !self.dir.matches(&self.name, &self.file)? {
            return Err(ApiError::conflict("Upload changed during publication"));
        }
        renameat_with(
            &self.dir.0,
            self.name.as_str(),
            &self.dir.0,
            name,
            RenameFlags::NOREPLACE,
        )
        .map_err(|e| {
            if e == rustix::io::Errno::EXIST {
                ApiError::conflict("A file with this name already exists")
            } else {
                ApiError::from(io::Error::from(e))
            }
        })?;
        self.name.clear();
        if !self.dir.matches(name, &self.file)? {
            return Err(ApiError::conflict("Upload changed during publication"));
        }
        Ok(())
    }
}
impl Drop for Upload {
    fn drop(&mut self) {
        if !self.name.is_empty() {
            let _ = self.dir.remove(&self.name, &self.file);
        }
    }
}
