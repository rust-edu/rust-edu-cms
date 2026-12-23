use std::fs;
use std::io;
use std::path::Path;

/// Copies a site input or a whole fixture, without following symbolic links.
pub(super) fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_file() {
        fs::copy(from, to)?;
        return Ok(());
    }
    if !kind.is_dir() {
        return Err(io::Error::other(format!(
            "{} is not a regular file or directory",
            from.display()
        )));
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}
