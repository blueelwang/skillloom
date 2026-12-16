use std::fs::File;
use std::io;
use std::path::Path;

use zip::ZipArchive;

use crate::error::LifecycleError;

/// Safely extract a `.zip` or `.skill` archive into `dest_dir`, blocking Zip Slip traversal.
pub fn extract_archive(archive_path: &Path, dest_dir: &Path) -> Result<(), LifecycleError> {
    let file =
        File::open(archive_path).map_err(|source| LifecycleError::io(archive_path, source))?;
    let mut archive = ZipArchive::new(file).map_err(|e| LifecycleError::Archive {
        path: archive_path.to_path_buf(),
        message: e.to_string(),
    })?;

    std::fs::create_dir_all(dest_dir).map_err(|source| LifecycleError::io(dest_dir, source))?;

    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|e| LifecycleError::Archive {
            path: archive_path.to_path_buf(),
            message: e.to_string(),
        })?;

        let raw_name = entry.name().to_string();
        let Some(rel_path) = entry.enclosed_name() else {
            return Err(LifecycleError::UnsafeArchivePath {
                archive: archive_path.to_path_buf(),
                entry: raw_name,
            });
        };

        // Block symlink entries inside untrusted zip archives.
        if entry.is_symlink() {
            return Err(LifecycleError::UnsafeArchivePath {
                archive: archive_path.to_path_buf(),
                entry: raw_name,
            });
        }

        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|source| LifecycleError::io(&out_path, source))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|source| LifecycleError::io(parent, source))?;
            }
            let mut out_file =
                File::create(&out_path).map_err(|source| LifecycleError::io(&out_path, source))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|source| LifecycleError::io(&out_path, source))?;

            #[cfg(unix)]
            if let Some(mode) = entry.unix_mode() {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(
                    &out_path,
                    std::fs::Permissions::from_mode(mode & 0o777),
                );
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use tempfile::TempDir;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    use super::*;

    #[test]
    fn extracts_valid_skill_zip_cleanly() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let zip_path = tmp.path().join("demo.skill");
        let file = File::create(&zip_path).unwrap_or_else(|e| panic!("{e}"));
        let mut writer = ZipWriter::new(file);
        writer
            .start_file("demo/SKILL.md", SimpleFileOptions::default())
            .unwrap_or_else(|e| panic!("{e}"));
        writer
            .write_all(b"---\nname: demo\n---\n# Demo\n")
            .unwrap_or_else(|e| panic!("{e}"));
        writer.finish().unwrap_or_else(|e| panic!("{e}"));

        let dest = tmp.path().join("out");
        extract_archive(&zip_path, &dest).unwrap_or_else(|e| panic!("{e}"));
        assert!(dest.join("demo/SKILL.md").exists());
    }

    #[test]
    fn blocks_zip_slip_traversal_entries() {
        let tmp = TempDir::new().unwrap_or_else(|e| panic!("{e}"));
        let zip_path = tmp.path().join("evil.zip");
        let file = File::create(&zip_path).unwrap_or_else(|e| panic!("{e}"));
        let mut writer = ZipWriter::new(file);
        writer
            .start_file("../../escaped.txt", SimpleFileOptions::default())
            .unwrap_or_else(|e| panic!("{e}"));
        writer.write_all(b"pwned").unwrap_or_else(|e| panic!("{e}"));
        writer.finish().unwrap_or_else(|e| panic!("{e}"));

        let dest = tmp.path().join("staging/out");
        let err = extract_archive(&zip_path, &dest);
        assert!(matches!(err, Err(LifecycleError::UnsafeArchivePath { .. })));
        assert!(!tmp.path().join("escaped.txt").exists());
    }
}
