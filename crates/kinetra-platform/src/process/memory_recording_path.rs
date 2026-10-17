//! Private-directory file checks, not protection against a malicious same-user writer.
use super::MemoryStoreError;
use std::{
    fs::{self, File, Metadata, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity {
    device: u64,
    inode: u64,
    owner: u32,
}
impl Identity {
    fn from(meta: &Metadata) -> Self {
        Self {
            device: meta.dev(),
            inode: meta.ino(),
            owner: meta.uid(),
        }
    }
}
#[derive(Debug)]
pub(super) struct Directory {
    pub path: PathBuf,
    identity: Identity,
}
impl Directory {
    pub fn new(path: &Path) -> Result<Self, MemoryStoreError> {
        if !path.is_absolute() || path.canonicalize().map_err(MemoryStoreError::Io)? != path {
            return Err(MemoryStoreError::UnsafePath);
        }
        let meta = fs::symlink_metadata(path).map_err(MemoryStoreError::Io)?;
        if !meta.is_dir() || !owner_only(&meta) {
            return Err(MemoryStoreError::UnsafePath);
        }
        Ok(Self {
            path: path.into(),
            identity: Identity::from(&meta),
        })
    }
    pub fn check(&self) -> Result<(), MemoryStoreError> {
        let current = Self::new(&self.path)?;
        if current.identity != self.identity {
            return Err(MemoryStoreError::UnsafePath);
        }
        Ok(())
    }
    pub fn check_file(&self, path: &Path) -> Result<Option<Identity>, MemoryStoreError> {
        self.check()?;
        match fs::symlink_metadata(path) {
            Ok(meta)
                if meta.is_file()
                    && meta.nlink() == 1
                    && meta.uid() == self.identity.owner
                    && owner_only(&meta) =>
            {
                Ok(Some(Identity::from(&meta)))
            }
            Ok(_) => Err(MemoryStoreError::UnsafePath),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(MemoryStoreError::Io(e)),
        }
    }
    pub fn open(&self, path: &Path) -> Result<File, MemoryStoreError> {
        let identity = self.check_file(path)?.ok_or(MemoryStoreError::Missing)?;
        let file = File::open(path).map_err(MemoryStoreError::Io)?;
        if Identity::from(&file.metadata().map_err(MemoryStoreError::Io)?) != identity
            || self.check_file(path)? != Some(identity)
        {
            return Err(MemoryStoreError::UnsafePath);
        }
        Ok(file)
    }
    pub fn create(&self, path: &Path) -> Result<File, MemoryStoreError> {
        self.check()?;
        if self.check_file(path)?.is_some() {
            return Err(MemoryStoreError::Exists);
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    MemoryStoreError::Exists
                } else {
                    MemoryStoreError::Io(e)
                }
            })?;
        let identity = Identity::from(&file.metadata().map_err(MemoryStoreError::Io)?);
        if self.check_file(path)? != Some(identity) {
            return Err(MemoryStoreError::UnsafePath);
        }
        Ok(file)
    }
    pub fn sync(&self) -> io::Result<()> {
        File::open(&self.path)?.sync_all()
    }
}

/// Removes only the private file created by this guard, never a replacement.
#[derive(Debug)]
pub(super) struct OwnedFile {
    pub file: File,
    path: PathBuf,
    identity: Identity,
}
impl OwnedFile {
    pub fn new(directory: &Directory, path: PathBuf) -> Result<Self, MemoryStoreError> {
        let file = directory.create(&path)?;
        let identity = Identity::from(&file.metadata().map_err(MemoryStoreError::Io)?);
        Ok(Self {
            file,
            path,
            identity,
        })
    }
    pub fn check(&self, directory: &Directory) -> Result<(), MemoryStoreError> {
        if directory.check_file(&self.path)? != Some(self.identity) {
            return Err(MemoryStoreError::UnsafePath);
        }
        Ok(())
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
}
impl Drop for OwnedFile {
    fn drop(&mut self) {
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_file() && Identity::from(&m) == self.identity)
        {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn owner_only(metadata: &Metadata) -> bool {
    // POSIX group/other permissions occupy the lowest six bits.
    metadata.permissions().mode().trailing_zeros() >= 6
}
