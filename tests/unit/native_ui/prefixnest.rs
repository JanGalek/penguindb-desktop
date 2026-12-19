use super::*;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Cursor;
use tar::{Builder, Header};

fn release() -> GitHubRelease {
    let tag = "v1.2.3";
    let target = release_target().unwrap();
    let name = format!("prefixnest-{tag}-{target}.tar.gz");
    GitHubRelease {
        tag_name: tag.into(),
        draft: false,
        prerelease: false,
        assets: vec![GitHubAsset {
            name: name.clone(),
            browser_download_url: format!(
                "https://github.com/Penguin-DB/prefixnest/releases/download/{tag}/{name}"
            ),
            size: 1024,
            digest: Some(format!("sha256:{}", "a".repeat(64))),
        }],
    }
}

#[test]
fn configuration_uses_xdg_config_home_when_set() {
    let path = config_path_from(Some("/config".into()), Some("/home/user".into())).unwrap();
    assert_eq!(path, PathBuf::from("/config/prefixnest/config.json"));
}

#[test]
fn configuration_falls_back_to_home_config_directory() {
    let path = config_path_from(None, Some("/home/user".into())).unwrap();
    assert_eq!(
        path,
        PathBuf::from("/home/user/.config/prefixnest/config.json")
    );
}

#[test]
fn relative_xdg_config_home_is_rejected() {
    let error = config_path_from(Some("relative".into()), Some("/home/user".into())).unwrap_err();
    assert!(error.contains("XDG_CONFIG_HOME must be absolute"));
}

#[test]
fn captured_output_retains_only_the_most_recent_bytes() {
    let output = read_tail(Cursor::new(b"abcdef"), 3).unwrap();
    assert_eq!(output, b"def");
}

#[test]
fn release_metadata_requires_the_official_archive_and_digest() {
    let release = release_info(release()).unwrap();
    assert_eq!(release.version, Version::parse("1.2.3").unwrap());
    assert_eq!(release.sha256, "a".repeat(64));
}

#[test]
fn release_metadata_rejects_an_unexpected_download_host() {
    let mut release = release();
    release.assets[0].browser_download_url = "https://example.com/prefixnest.tar.gz".into();
    assert!(release_info(release)
        .unwrap_err()
        .contains("URL is unexpected"));
}

#[test]
fn release_metadata_rejects_missing_digests() {
    let mut release = release();
    release.assets[0].digest = None;
    assert!(release_info(release)
        .unwrap_err()
        .contains("no valid SHA-256 digest"));
}

#[test]
fn release_extraction_reads_only_the_expected_binary() {
    let release = release_info(release()).unwrap();
    let target = release_target().unwrap();
    let path = format!("prefixnest-{}-{target}/bin/prefixnest", release.tag);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut archive = Builder::new(&mut encoder);
        let contents = b"fixture executable";
        let mut header = Header::new_gnu();
        header.set_size(contents.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        archive
            .append_data(&mut header, path, &contents[..])
            .unwrap();
        archive.finish().unwrap();
    }
    let bytes = encoder.finish().unwrap();
    assert_eq!(
        extract_release_binary(bytes, &release).unwrap(),
        b"fixture executable"
    );
}

#[test]
fn temporary_executable_is_closed_before_version_check() {
    let mut temporary = tempfile::NamedTempFile::new().unwrap();
    temporary
        .write_all(b"#!/bin/sh\nprintf 'prefixnest 1.2.3\\n'\n")
        .unwrap();
    temporary
        .as_file()
        .set_permissions(std::fs::Permissions::from_mode(0o755))
        .unwrap();
    let temporary = temporary.into_temp_path();
    verify_executable(&temporary, &Version::parse("1.2.3").unwrap()).unwrap();
}

#[test]
fn runner_detection_finds_proton_and_wine_layouts_without_duplicates() {
    let temporary = tempfile::tempdir().unwrap();
    let proton_root = temporary.path().join("proton");
    let proton_binary = proton_root.join("GE-Proton9/proton");
    std::fs::create_dir_all(proton_binary.parent().unwrap()).unwrap();
    std::fs::write(&proton_binary, b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&proton_binary, std::fs::Permissions::from_mode(0o755)).unwrap();

    let wine_root = temporary.path().join("wine");
    let wine_binary = wine_root.join("Bottles/files/bin/wine64");
    std::fs::create_dir_all(wine_binary.parent().unwrap()).unwrap();
    std::fs::write(&wine_binary, b"#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&wine_binary, std::fs::Permissions::from_mode(0o755)).unwrap();

    let mut detections = Detections::default();
    let mut seen = HashSet::new();
    scan_runner_directory(&proton_root, "proton", &mut detections, &mut seen);
    scan_runner_directory(&proton_root, "proton", &mut detections, &mut seen);
    scan_runner_directory(&wine_root, "wine", &mut detections, &mut seen);

    assert_eq!(detections.runners.len(), 2);
    assert_eq!(detections.runners[0].executable, proton_binary);
    assert_eq!(detections.runners[1].executable, wine_binary);
}

#[test]
fn detected_runner_names_are_safe_prefixnest_names() {
    let runner = DetectedRunner {
        name: "Proton 9.0:GE".into(),
        kind: "proton",
        executable: PathBuf::from("/tmp/proton"),
    };
    assert_eq!(suggested_source_name(&runner), "proton-9-0-ge");

    let system_wine = DetectedRunner {
        name: "System Wine".into(),
        kind: "wine",
        executable: PathBuf::from("/usr/bin/wine"),
    };
    assert_eq!(suggested_source_name(&system_wine), "system-wine");
}
