//! The one map `MemFs` keeps: a tree of folders and files, resolved as the kernel resolves paths.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::ops::Bound;
use std::path::{Path, PathBuf};

use crate::fs::{FileIdentity, Mtime};

/// What one path holds: a folder or a file, never both.
#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) struct Node {
    pub(super) mtime: Mtime,
    /// As given: a fixture may set any `device`.
    pub(super) identity: FileIdentity,
    pub(super) body: Body,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(super) enum Body {
    Dir,
    File(Vec<u8>),
}

/// Every node's parent is a folder node or a path with no parent (the root, always a folder).
#[derive(Default)]
#[cfg_attr(test, derive(Clone, Debug, PartialEq))]
pub(super) struct Tree {
    nodes: BTreeMap<PathBuf, Node>,
}

#[derive(Clone, Copy)]
pub(super) enum Slot<'a> {
    Taken(&'a Node),
    /// Nothing at the path, and its parent is a folder.
    Free,
}

/// A new node's slot, as `O_EXCL` or `mkdir`: anything there is `AlreadyExists`.
pub(super) fn free(slot: Slot<'_>) -> Result<(), ErrorKind> {
    match slot {
        Slot::Taken(_) => Err(ErrorKind::AlreadyExists),
        Slot::Free => Ok(()),
    }
}

/// The identity a file written at `slot` replaces: a folder is `IsADirectory`.
pub(super) fn kept(slot: Slot<'_>) -> Result<Option<FileIdentity>, ErrorKind> {
    match slot {
        Slot::Taken(Node {
            body: Body::Dir, ..
        }) => Err(ErrorKind::IsADirectory),
        Slot::Taken(node) => Ok(Some(node.identity)),
        Slot::Free => Ok(None),
    }
}

/// What a write mints for the node it stores.
pub(super) type Stamped = (Mtime, FileIdentity);

type Written = Result<Stamped, ErrorKind>;

impl Tree {
    /// As the kernel, root-down: the first missing ancestor is `NotFound`, the first file
    /// ancestor `NotADirectory`. Under the invariant, the nearest stored ancestor decides.
    pub(super) fn resolve(&self, path: &Path) -> Result<Slot<'_>, ErrorKind> {
        if let Some(node) = self.nodes.get(path) {
            return Ok(Slot::Taken(node));
        }
        for (depth, ancestor) in path.ancestors().skip(1).enumerate() {
            let found = match self.nodes.get(ancestor) {
                Some(Node {
                    body: Body::File(_),
                    ..
                }) => return Err(ErrorKind::NotADirectory),
                Some(_) => true,
                None => ancestor.parent().is_none(),
            };
            if found {
                return if depth == 0 {
                    Ok(Slot::Free)
                } else {
                    Err(ErrorKind::NotFound)
                };
            }
        }
        Ok(Slot::Free)
    }

    /// A file and its bytes: a folder is `IsADirectory`, nothing `NotFound`.
    pub(super) fn file(&self, path: &Path) -> Result<(&Node, &[u8]), ErrorKind> {
        match self.resolve(path)? {
            Slot::Taken(
                node @ Node {
                    body: Body::File(bytes),
                    ..
                },
            ) => Ok((node, bytes)),
            Slot::Taken(_) => Err(ErrorKind::IsADirectory),
            Slot::Free => Err(ErrorKind::NotFound),
        }
    }

    /// A folder: a file is `NotADirectory`, nothing `NotFound`.
    pub(super) fn dir(&self, path: &Path) -> Result<(), ErrorKind> {
        match self.resolve(path)? {
            Slot::Taken(Node {
                body: Body::Dir, ..
            }) => Ok(()),
            Slot::Taken(_) => Err(ErrorKind::NotADirectory),
            Slot::Free => Err(ErrorKind::NotFound),
        }
    }

    /// Direct children, in path order.
    pub(super) fn children<'a>(
        &'a self,
        dir: &'a Path,
    ) -> impl Iterator<Item = (&'a Path, &'a Node)> {
        self.subtree(dir)
            .filter(move |(path, _)| path.parent() == Some(dir))
    }

    /// A new node at a free name (`free`).
    /// `mint` runs once the name is free, so a refused write spends nothing.
    pub(super) fn put(
        &mut self,
        path: &Path,
        body: Body,
        mint: impl FnOnce() -> Stamped,
    ) -> Written {
        free(self.resolve(path)?)?;
        Ok(self.store(path, body, mint()))
    }

    /// A file at `path`, over a file or at a free name (`kept`).
    /// `mint` gets the replaced file's identity and runs once the write is allowed.
    pub(super) fn write_file(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        mint: impl FnOnce(Option<FileIdentity>) -> Stamped,
    ) -> Written {
        let kept = kept(self.resolve(path)?)?;
        Ok(self.store(path, Body::File(bytes), mint(kept)))
    }

    /// `mkdir -p` of `path`'s parent, then `path`'s slot: that walk is the one refusal above
    /// `path`. The folders it made, nearest first.
    pub(super) fn make_parents(
        &mut self,
        path: &Path,
        mint: impl FnMut() -> Stamped,
    ) -> Result<(Vec<PathBuf>, Slot<'_>), ErrorKind> {
        let made = match path.parent() {
            Some(parent) => self.make_dirs(parent, mint)?,
            None => Vec::new(),
        };
        Ok((made, self.nodes.get(path).map_or(Slot::Free, Slot::Taken)))
    }

    /// `from` and its subtree, moved under `to` with their identities. The caller found `to` free
    /// and outside `from`, so the moved paths are free and their parents folders.
    pub(super) fn move_to(&mut self, from: &Path, to: &Path) {
        for (path, node) in self.take(from) {
            let rest = path.strip_prefix(from).map(Path::components);
            let moved: PathBuf = to.components().chain(rest.into_iter().flatten()).collect();
            self.nodes.insert(moved, node);
        }
    }

    /// A node at `path`, which the caller found free under a folder: nothing is left to refuse.
    pub(super) fn store(&mut self, path: &Path, body: Body, (mtime, identity): Stamped) -> Stamped {
        let node = Node {
            mtime,
            identity,
            body,
        };
        self.nodes.insert(path.to_path_buf(), node);
        (mtime, identity)
    }

    /// `path` and everything under it, removed, in path order.
    pub(super) fn take(&mut self, path: &Path) -> Vec<(PathBuf, Node)> {
        let taken: Vec<PathBuf> = self
            .subtree(path)
            .map(|(path, _)| path.to_path_buf())
            .collect();
        taken
            .into_iter()
            .filter_map(|path| self.nodes.remove(&path).map(|node| (path, node)))
            .collect()
    }

    /// `mkdir -p dir`; the folders it made, nearest first. `/` is stored when absent, `""` never.
    pub(super) fn make_dirs(
        &mut self,
        dir: &Path,
        mut mint: impl FnMut() -> Stamped,
    ) -> Result<Vec<PathBuf>, ErrorKind> {
        let named = |path: &'_ Path| !path.as_os_str().is_empty();
        let mut missing = Vec::new();
        let mut next = Some(dir).filter(|path| named(path));
        while let Some(path) = next {
            match self.resolve(path) {
                Ok(Slot::Taken(Node {
                    body: Body::Dir, ..
                })) => break,
                // As std's `create_dir_all`: its `mkdir` of `dir` meets the file itself. A file
                // higher up never gets here: `dir` resolves through it as `NotADirectory`.
                Ok(Slot::Taken(_)) => return Err(ErrorKind::AlreadyExists),
                // Free: the parent is a folder, or the root not stored yet, which this stores too.
                Ok(Slot::Free) | Err(ErrorKind::NotFound) => missing.push(path.to_path_buf()),
                Err(kind) => return Err(kind),
            }
            next = path.parent().filter(|parent| named(parent));
        }
        for path in &missing {
            self.store(path, Body::Dir, mint());
        }
        Ok(missing)
    }

    /// `path` and the nodes under it: contiguous, since a path orders by its components.
    fn subtree<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = (&'a Path, &'a Node)> {
        self.nodes
            .range::<Path, _>((Bound::Included(path), Bound::Unbounded))
            .take_while(move |(stored, _)| stored.starts_with(path))
            .map(|(stored, node)| (stored.as_path(), node))
    }
}
