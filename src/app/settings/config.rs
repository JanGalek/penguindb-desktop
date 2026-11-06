use directories::ProjectDirs;
use std::fs::{create_dir_all};
use std::path::PathBuf;

const QUALIFIER: &str = env!("APP_QUALIFIER");
const ORGANIZATION: &str = env!("APP_ORGANIZATION");
const APPLICATION: &str = env!("CARGO_PKG_NAME");

pub fn get_path() -> Option<PathBuf> {
    if let Some(proj_dirs) = ProjectDirs::from(QUALIFIER, ORGANIZATION, APPLICATION) {
        let config_dir = proj_dirs.config_dir();

        if create_dir_all(config_dir).is_ok() {
            return Some(config_dir.join("setting.json"));
        }
    }
    None
}