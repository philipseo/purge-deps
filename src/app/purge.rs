use std::io;
use std::path::Path;

/// Delete a single file and log the path.
///
/// Example: `package-lock.json` → `Deleting file: package-lock.json`.
/// Dry-run never calls this; walk prints `Would delete file` instead.
pub fn delete_file(path: &Path) -> io::Result<()> {
    println!("Deleting file: {}", super::show(path));
    std::fs::remove_file(path)
}

/// Delete a directory tree and log the path.
///
/// Example: `node_modules/` → `Deleting folder: node_modules`.
pub fn delete_dir(path: &Path) -> io::Result<()> {
    println!("Deleting folder: {}", super::show(path));
    std::fs::remove_dir_all(path)
}
