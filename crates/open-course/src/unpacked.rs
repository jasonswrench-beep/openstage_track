//! The temporary folder that a package is unpacked in.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Duration;

use tempfile::TempDir;

const PREFIX: &str = "openstage-track-";
/// A file that stays locked for as long as the folder is in use. The system
/// unlocks it when the program ends, however it ends.
const IN_USE: &str = "in-use";
/// How old a folder must be to count as left behind, so that one that another
/// Track is just making, and has not locked yet, is safe.
const SETTLED: Duration = Duration::from_secs(60);

/// A folder for one package, deleted when this is dropped.
pub struct Unpacked {
    // Fields drop in this order. Windows deletes no file that is open.
    _in_use: File,
    _folder: TempDir,
    course: PathBuf,
}

impl Unpacked {
    /// Makes an empty folder. The first one also clears away what a Track that
    /// ended abruptly left behind.
    pub fn new() -> io::Result<Self> {
        static CLEARED: Once = Once::new();
        CLEARED.call_once(|| {
            // Large courses take time to delete.
            std::thread::spawn(|| clear_left_behind(&std::env::temp_dir()));
        });

        let folder = tempfile::Builder::new().prefix(PREFIX).tempdir()?;
        let in_use = File::create(folder.path().join(IN_USE))?;
        in_use.lock()?;
        // Beside the locked file, so that the course never sees it.
        let course = folder.path().join("course");
        fs::create_dir(&course)?;
        Ok(Self {
            _in_use: in_use,
            _folder: folder,
            course,
        })
    }

    pub fn path(&self) -> &Path {
        &self.course
    }
}

/// Deletes Track's folders that no running Track uses. One that can't be deleted
/// is left for the next time.
fn clear_left_behind(temporary: &Path) {
    for entry in fs::read_dir(temporary).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(PREFIX)
            && entry.file_type().is_ok_and(|kind| kind.is_dir());
        if ours && is_left_behind(&entry.path().join(IN_USE)).unwrap_or(false) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn is_left_behind(in_use: &Path) -> io::Result<bool> {
    let file = File::open(in_use)?;
    let age = file.metadata()?.modified()?.elapsed().unwrap_or_default();
    Ok(age >= SETTLED && file.try_lock().is_ok())
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    #[test]
    fn only_old_folders_that_nobody_uses_are_cleared() {
        let temporary = tempfile::tempdir().unwrap();
        let make = |name: &str, age: Duration| {
            let folder = temporary.path().join(name);
            fs::create_dir_all(folder.join("course")).unwrap();
            fs::write(folder.join("course/index.html"), "").unwrap();
            let file = File::create(folder.join(IN_USE)).unwrap();
            file.set_modified(SystemTime::now() - age).unwrap();
            file
        };
        drop(make("openstage-track-left", SETTLED * 2));
        drop(make("openstage-track-new", Duration::ZERO));
        drop(make("another-program", SETTLED * 2));
        let used = make("openstage-track-used", SETTLED * 2);
        used.lock().unwrap();
        // Not made by this code, so there is no telling whether it is in use.
        fs::create_dir(temporary.path().join("openstage-track-unknown")).unwrap();

        clear_left_behind(temporary.path());

        let entries = fs::read_dir(temporary.path()).unwrap();
        let mut left: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(
            left,
            [
                "another-program",
                "openstage-track-new",
                "openstage-track-unknown",
                "openstage-track-used"
            ]
        );
    }
}
