use crate::{runner_migration, vdf};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(super) const NAME: &str = "Proton-GE Latest";

#[derive(Debug)]
pub(crate) struct LatestUpdate {
    pub version: String,
    pub changed: bool,
    pub backup: Option<String>,
    pub warnings: Vec<String>,
}

struct Version {
    number: (u32, u32),
    tag: String,
    metadata: String,
}

fn version(path: &Path) -> Result<Option<Version>, String> {
    let file = path.join("version");
    let metadata = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot read {}: {error}", file.display())),
    };
    let tag = metadata
        .split_whitespace()
        .last()
        .ok_or_else(|| format!("Empty version file: {}", file.display()))?;
    let Some(number) = tag.strip_prefix("GE-Proton") else {
        return Ok(None);
    };
    let number = number
        .split_once('-')
        .and_then(|(major, minor)| Some((major.parse().ok()?, minor.parse().ok()?)))
        .ok_or_else(|| format!("Invalid GE-Proton version in {}.", file.display()))?;
    Ok(Some(Version {
        number,
        tag: tag.into(),
        metadata,
    }))
}

fn tools(tree: &mut Vec<(String, vdf::Node)>) -> Result<&mut Vec<(String, vdf::Node)>, String> {
    let root = vdf::child(tree, "compatibilitytools")?;
    let tools = vdf::child(root, "compat_tools")?;
    if tools.len() != 1 || tools[0].0.is_empty() || !matches!(tools[0].1, vdf::Node::Object(_)) {
        return Err("A GE-Proton alias requires exactly one Steam compatibility tool.".into());
    }
    Ok(tools)
}

fn manifest(path: &Path) -> Result<Vec<(String, vdf::Node)>, String> {
    let file = path.join("compatibilitytool.vdf");
    let text = fs::read_to_string(&file)
        .map_err(|error| format!("Cannot read {}: {error}", file.display()))?;
    vdf::parse(&text).map_err(|error| format!("Cannot parse {}: {error}", file.display()))
}

pub(super) fn update(root: &Path) -> Result<LatestUpdate, String> {
    let mut entries = fs::read_dir(root)
        .map_err(|error| format!("Cannot inspect {}: {error}", root.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    entries.sort_by_key(|entry| entry.file_name());
    let mut newest: Option<(PathBuf, Version)> = None;
    let mut ambiguous = false;
    let mut versions = Vec::new();
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == NAME || !entry.path().is_dir() {
            continue;
        }
        let Some(candidate) = version(&entry.path())? else {
            if name.starts_with("GE-Proton") {
                return Err(format!(
                    "Cannot identify GE-Proton runner {}.",
                    entry.path().display()
                ));
            }
            continue;
        };
        versions.push(entry.path());
        if let Some((_, current)) = &newest {
            if candidate.number == current.number && candidate.metadata != current.metadata {
                ambiguous = true;
            }
            if candidate.number <= current.number {
                continue;
            }
        }
        ambiguous = false;
        newest = Some((entry.path(), candidate));
    }
    let alias = root.join(NAME);
    let original = match fs::symlink_metadata(&alias) {
        Ok(metadata) if metadata.is_dir() || metadata.file_type().is_symlink() => Some(metadata),
        Ok(_) => return Err(format!("{} is not a runner directory.", alias.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Cannot inspect {}: {error}", alias.display())),
    };
    let mut identifier = NAME.to_string();
    if original.is_some() {
        let current = version(&alias)?
            .ok_or("The existing Latest alias is not an identifiable GE-Proton runner.")?;
        let mut old_manifest = manifest(&alias)?;
        identifier = tools(&mut old_manifest)?[0].0.clone();
        if newest.as_ref().is_none_or(|(_, newest)| {
            current.number > newest.number || (!ambiguous && current.metadata == newest.metadata)
        }) {
            return Ok(LatestUpdate {
                version: current.tag,
                changed: false,
                backup: None,
                warnings: Vec::new(),
            });
        }
    }
    let (source, newest) =
        newest.ok_or("No versioned GE-Proton runner is installed in this folder.")?;
    if ambiguous {
        return Err(format!(
            "Multiple builds of {} are installed; Latest cannot be selected reliably.",
            newest.tag
        ));
    }
    let mut new_manifest = manifest(&source)?;
    let tool = &mut tools(&mut new_manifest)?[0];
    for path in versions {
        let mut other = manifest(&path)?;
        if tools(&mut other)?[0].0 == identifier {
            return Err(format!("Steam tool identifier {identifier} also belongs to {}; Latest cannot be changed safely.", path.display()));
        }
    }
    tool.0 = identifier;
    let vdf::Node::Object(fields) = &mut tool.1 else {
        return Err("Invalid Steam compatibility tool object.".into());
    };
    vdf::set_value(fields, "install_path", ".");
    vdf::set_value(fields, "display_name", NAME);

    let scratch = runner_migration::unique_dir(root, ".penguindb-latest-backup")?;
    let result = (|| {
        runner_migration::copy_tree(&source, &scratch, &source, &mut |_| {})?;
        fs::set_permissions(
            &scratch,
            fs::metadata(&source)
                .map_err(|error| error.to_string())?
                .permissions(),
        )
        .map_err(|error| error.to_string())?;
        runner_migration::verify_tree(&source, &scratch, &mut |_| {})?;
        let file = scratch.join("compatibilitytool.vdf");
        if !fs::symlink_metadata(&file)
            .map_err(|error| error.to_string())?
            .is_file()
        {
            return Err("The GE-Proton compatibility manifest must be a regular file.".into());
        }
        fs::write(&file, vdf::serialize(&new_manifest))
            .map_err(|error| format!("Cannot write {}: {error}", file.display()))?;
        match &original {
            Some(original) => {
                let current = fs::symlink_metadata(&alias).map_err(|error| error.to_string())?;
                if current.dev() != original.dev() || current.ino() != original.ino() {
                    return Err(
                        "Latest changed during preparation; retry after closing launchers.".into(),
                    );
                }
                runner_migration::rename_atomic(&scratch, &alias, libc::RENAME_EXCHANGE)?;
            }
            None => runner_migration::rename_atomic(&scratch, &alias, libc::RENAME_NOREPLACE)?,
        }
        Ok(LatestUpdate {
            version: newest.tag,
            changed: true,
            backup: original.map(|_| scratch.display().to_string()),
            warnings: Vec::new(),
        })
    })();
    match result {
        Ok(update) => Ok(update),
        Err(error) => match fs::remove_dir_all(&scratch) {
            Ok(()) => Err(error),
            Err(cleanup) => Err(format!(
                "{error}; cannot clean {}: {cleanup}",
                scratch.display()
            )),
        },
    }
}

pub(super) fn link_shared(root: &Path, locations: &[super::Location]) -> Vec<String> {
    let alias = root.join(NAME);
    let mut warnings = Vec::new();
    let target = match fs::canonicalize(&alias) {
        Ok(target) => target,
        Err(error) => return vec![format!("Cannot resolve {}: {error}", alias.display())],
    };
    for location in locations {
        let link = location.path.join(NAME);
        match fs::symlink_metadata(&link) {
            Ok(_) => {
                match fs::canonicalize(&link) {
                    Ok(current) if current == target => {}
                    Ok(_) => warnings.push(format!("{}: existing Latest copy retained at {}; migrate it to shared runners to update it.", location.label, link.display())),
                    Err(error) => warnings.push(format!("Cannot resolve {}: {error}", link.display())),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                warnings.extend(super::link_runner(&alias, NAME, std::slice::from_ref(location)).warnings);
            }
            Err(error) => warnings.push(format!("Cannot inspect {}: {error}", link.display())),
        }
    }
    warnings
}

#[cfg(test)]
#[path = "../../tests/unit/runners/ge_latest.rs"]
mod tests;
