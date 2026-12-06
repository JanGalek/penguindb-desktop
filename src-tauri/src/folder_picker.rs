use crate::launchers::home;
use serde::Serialize;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Serialize)]
pub struct FolderListing {
    path: String,
    parent: Option<String>,
    folders: Vec<String>,
    files: Vec<String>,
    warnings: Vec<String>,
}

fn path_string(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Path is not valid UTF-8: {}", path.display()))
}

fn list_folders(path: &Path, include_files: bool) -> Result<FolderListing, String> {
    if !path.is_absolute() {
        return Err("Choose an absolute folder path.".into());
    }
    let path =
        fs::canonicalize(path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let entries =
        fs::read_dir(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let mut warnings = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("Cannot list {}: {e}", path.display()))?;
        let kind = entry
            .file_type()
            .map_err(|e| format!("Cannot inspect {}: {e}", entry.path().display()))?;
        let (is_directory, is_file) = if kind.is_symlink() {
            match fs::metadata(entry.path()) {
                Ok(meta) => (meta.is_dir(), meta.is_file()),
                Err(e) => {
                    warnings.push(format!(
                        "Cannot inspect link {}: {e}",
                        entry.path().display()
                    ));
                    (false, false)
                }
            }
        } else {
            (kind.is_dir(), kind.is_file())
        };
        if is_directory || (include_files && is_file) {
            match entry.file_name().into_string() {
                Ok(name) if is_directory => folders.push(name),
                Ok(name) => files.push(name),
                Err(name) => warnings.push(format!(
                    "Skipped non-UTF-8 name: {}",
                    name.to_string_lossy()
                )),
            }
        }
    }
    folders.sort_by_key(|name| (name.to_lowercase(), name.clone()));
    files.sort_by_key(|name| (name.to_lowercase(), name.clone()));
    Ok(FolderListing {
        path: path_string(&path)?,
        parent: path.parent().map(path_string).transpose()?,
        folders,
        files,
        warnings,
    })
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn browse_runner_folders(
    path: Option<String>,
    include_files: Option<bool>,
) -> Result<FolderListing, String> {
    tokio::task::spawn_blocking(move || {
        let path = path
            .map(|path| {
                if path == "~" {
                    home()
                } else if let Some(rest) = path.strip_prefix("~/") {
                    home().join(rest)
                } else {
                    PathBuf::from(path)
                }
            })
            .unwrap_or_else(home);
        let path = if path.is_file() {
            path.parent().unwrap_or(&path).to_path_buf()
        } else {
            path
        };
        list_folders(&path, include_files.unwrap_or(false))
    })
    .await
    .map_err(|e| format!("Folder browsing failed: {e}"))?
}

fn create_folder(parent: &Path, name: &str) -> Result<String, String> {
    if !parent.is_absolute() {
        return Err("Choose an absolute parent folder.".into());
    }
    let mut components = Path::new(name).components();
    if !matches!(components.next(), Some(Component::Normal(_)))
        || components.next().is_some()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.is_empty()
    {
        return Err("Enter a single folder name, without slashes.".into());
    }
    let parent =
        fs::canonicalize(parent).map_err(|e| format!("Cannot open {}: {e}", parent.display()))?;
    let path = parent.join(name);
    let display = path_string(&path)?;
    fs::create_dir(&path).map_err(|e| format!("Cannot create {}: {e}", path.display()))?;
    Ok(display)
}

#[cfg_attr(feature = "tauri-app", tauri::command)]
pub async fn create_runner_folder(parent: String, name: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || create_folder(Path::new(&parent), &name))
        .await
        .map_err(|e| format!("Folder creation failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn lists_and_creates_folders_without_overwriting() {
        let root = crate::runner_migration::unique_dir(&std::env::temp_dir(), "folder-picker-test")
            .unwrap();
        fs::create_dir(root.join(".hidden")).unwrap();
        fs::create_dir(root.join("Games")).unwrap();
        fs::write(root.join("file"), b"keep").unwrap();
        symlink(root.join("Games"), root.join("link")).unwrap();
        symlink(root.join("file"), root.join("file-link")).unwrap();
        let listing = list_folders(&root, true).unwrap();
        assert_eq!(listing.folders, [".hidden", "Games", "link"]);
        assert_eq!(listing.files, ["file", "file-link"]);
        assert!(list_folders(&root, false).unwrap().files.is_empty());
        assert_eq!(
            create_folder(&root, "New").unwrap(),
            path_string(&root.join("New")).unwrap()
        );
        assert!(create_folder(&root, "New").is_err());
        assert!(create_folder(&root, "../outside").is_err());
        assert_eq!(fs::read(root.join("file")).unwrap(), b"keep");
        fs::remove_dir_all(&root).unwrap();
    }
}
