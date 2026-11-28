// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the harness may write: never inside the repository (its output is
//! derived from EA's program, docs/capture.md 1), and never over its own
//! input.

use std::path::{Path, PathBuf};

/// The repository this crate was built from (two folders up from the
/// crate), canonical.
pub fn repo_root() -> Option<PathBuf> {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .ok()
}

/// `path` made absolute and canonical as far as it exists: the deepest
/// existing ancestor canonicalized, the rest appended. So a file or folder
/// not yet made still compares with real ones.
pub fn resolved(path: &Path) -> std::io::Result<PathBuf> {
    let abs = std::path::absolute(path)?;
    let mut rest = Vec::new();
    let mut at = abs.as_path();
    loop {
        if let Ok(c) = at.canonicalize() {
            let mut out = c;
            for part in rest.iter().rev() {
                out.push(part);
            }
            return Ok(out);
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                at = parent;
            }
            _ => return Ok(abs),
        }
    }
}

/// Refuses an output path inside `root`. (The canonical form is only for
/// comparing: on Windows it is a verbatim path, which VICE may not take.)
pub fn outside(path: &Path, root: &Path) -> Result<(), String> {
    let p = resolved(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if p.starts_with(root) {
        return Err(format!(
            "{}: inside the repository ({}); capture output goes outside it (docs/capture.md 1)",
            path.display(),
            root.display()
        ));
    }
    Ok(())
}

/// Refuses an output path inside the repository this was built from.
pub fn outside_repo(path: &Path) -> Result<(), String> {
    match repo_root() {
        Some(root) => outside(path, &root),
        None => Ok(()),
    }
}

/// `path` made absolute (against the current folder), for handing to VICE
/// and to later steps that may resolve relative paths elsewhere.
pub fn absolute(path: &Path) -> Result<PathBuf, String> {
    std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Whether two paths name the same file (both resolved as far as they exist).
pub fn same_file(a: &Path, b: &Path) -> bool {
    matches!((resolved(a), resolved(b)), (Ok(x), Ok(y)) if x == y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_inside_the_root_are_refused() {
        let root = std::env::temp_dir().join(format!("acs-capture-paths-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let inner = root.join("sub");
        std::fs::create_dir_all(&inner).unwrap();
        assert!(outside(&inner.join("not-yet/disk.d64"), &root).is_err());
        assert!(outside(&inner.join("../x.d64"), &root).is_err());
        assert!(outside(&root.join("../elsewhere.d64"), &root).is_ok());
        assert!(same_file(&inner.join("../sub/a.d64"), &root.join("sub/a.d64")));
        assert!(!same_file(&root.join("a.d64"), &root.join("b.d64")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_repository_itself_is_refused() {
        let root = repo_root().unwrap();
        assert!(outside_repo(&root.join("target/scratch.d64")).is_err());
        assert!(outside_repo(Path::new(env!("CARGO_MANIFEST_DIR"))).is_err());
    }
}
