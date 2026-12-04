//! The one map `MemFs` keeps: a tree of folders and files, resolved as the kernel resolves paths.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::ops::Bound;
use std::path::{Path, PathBuf};

use crate::fs::{FileIdentity, Mtime};

/// What one path holds: a folder or a file, never both.
#[derive(Clone)]
pub(super) struct Node {
    pub(super) mtime: Mtime,
    /// As given: a fixture may set any `device`.
    pub(super) identity: FileIdentity,
    pub(super) body: Body,
}

#[derive(Clone)]
pub(super) enum Body {
    Dir,
    File(Vec<u8>),
}

/// Every node's parent is a folder node or a path with no parent (the root, always a folder).
#[derive(Default)]
pub(super) struct Tree {
    nodes: BTreeMap<PathBuf, Node>,
}

pub(super) enum Slot<'a> {
    Taken(&'a Node),
    /// Nothing at the path, and its parent is a folder.
    Free,
}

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

    /// The one writer of one node: into a free slot, a file over a file, or a folder over a
    /// folder, which keeps its children and takes the new stamp.
    pub(super) fn put(&mut self, path: PathBuf, node: Node) -> Result<(), ErrorKind> {
        match (self.resolve(&path)?, &node.body) {
            (
                Slot::Taken(Node {
                    body: Body::File(_),
                    ..
                }),
                Body::Dir,
            ) => Err(ErrorKind::AlreadyExists),
            (
                Slot::Taken(Node {
                    body: Body::Dir, ..
                }),
                Body::File(_),
            ) => Err(ErrorKind::IsADirectory),
            _ => {
                self.nodes.insert(path, node);
                Ok(())
            }
        }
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
        mut mint: impl FnMut() -> (Mtime, FileIdentity),
    ) -> Result<Vec<PathBuf>, ErrorKind> {
        let mut missing = Vec::new();
        for ancestor in dir.ancestors() {
            if ancestor.as_os_str().is_empty() {
                break;
            }
            match self.nodes.get(ancestor).map(|node| &node.body) {
                Some(Body::Dir) => break,
                // As std's `create_dir_all`: its `mkdir` of `dir` meets the file itself.
                Some(Body::File(_)) if ancestor == dir => return Err(ErrorKind::AlreadyExists),
                Some(Body::File(_)) => return Err(ErrorKind::NotADirectory),
                None => missing.push(ancestor.to_path_buf()),
            }
        }
        for path in &missing {
            let (mtime, identity) = mint();
            let body = Body::Dir;
            self.nodes.insert(
                path.clone(),
                Node {
                    mtime,
                    identity,
                    body,
                },
            );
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
