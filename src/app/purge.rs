use std::io;
use std::path::Path;

/// Delete a single file.
///
/// Example: `package-lock.json` is removed; walk prints `Deleting file` first.
pub fn delete_file(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

/// Delete a directory tree.
///
/// Example: `node_modules/` is removed with everything inside.
pub fn delete_dir(path: &Path) -> io::Result<()> {
    std::fs::remove_dir_all(path)
}
