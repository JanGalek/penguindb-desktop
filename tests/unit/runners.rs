use super::*;
use std::io::Write;

#[test]
fn verification_and_reinstall_preserve_the_original_backup() {
    let dir =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "inspection-test").unwrap();
    let original = dir.join("runner");
    let reference = dir.join("downloaded");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&reference).unwrap();
    fs::write(original.join("file"), b"original").unwrap();
    fs::write(reference.join("file"), b"original").unwrap();
    let meta = fs::symlink_metadata(&original).unwrap();
    let mut preserve = false;
    assert!(
        check_or_replace_runner(&original, &reference, &meta, false, &mut preserve)
            .unwrap()
            .matches
    );
    fs::write(reference.join("file"), b"new").unwrap();
    assert!(
        !check_or_replace_runner(&original, &reference, &meta, false, &mut preserve)
            .unwrap()
            .matches
    );
    let outcome =
        check_or_replace_runner(&original, &reference, &meta, true, &mut preserve).unwrap();
    assert_eq!(fs::read(original.join("file")).unwrap(), b"new");
    assert_eq!(
        fs::read(PathBuf::from(outcome.backup.unwrap()).join("file")).unwrap(),
        b"original"
    );
    assert!(!preserve);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn reinstall_rejects_replaced_runner_after_download() {
    let dir =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "inspection-race").unwrap();
    let original = dir.join("runner");
    let reference = dir.join("downloaded");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&reference).unwrap();
    let meta = fs::symlink_metadata(&original).unwrap();
    fs::rename(&original, dir.join("old")).unwrap();
    fs::create_dir(&original).unwrap();
    assert!(check_or_replace_runner(&original, &reference, &meta, true, &mut false).is_err());
    assert!(original.is_dir() && reference.is_dir() && dir.join("old").is_dir());
    fs::remove_dir_all(&dir).unwrap();
}

fn tar_bytes() -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    let data = b"hello";
    let mut header = tar::Header::new_gnu();
    header.set_size(data.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    builder
        .append_data(&mut header, "dxvk-9.9/x64/d3d11.dll", &data[..])
        .unwrap();
    builder.into_inner().unwrap()
}

fn roundtrip(ext: &str, compressed: Vec<u8>, rename: bool, expected: &str) {
    let dir = std::env::temp_dir().join(format!("pdb-extract-{}-{}", ext.replace('.', ""), rename));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let archive = dir.join("a.download");
    fs::write(&archive, compressed).unwrap();
    extract(
        &archive,
        &format!("https://x/y{ext}"),
        &dir,
        "v9.9",
        rename,
        false,
    )
    .unwrap();
    assert!(dir.join(expected).join("x64/d3d11.dll").is_file(), "{ext}");
    assert!(!dir.join(".v9.9.extract").exists());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn extracts_all_formats() {
    let tar = tar_bytes();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar).unwrap();
    roundtrip(".tar.gz", gz.finish().unwrap(), false, "dxvk-9.9");
    let mut xz = xz2::write::XzEncoder::new(Vec::new(), 1);
    xz.write_all(&tar).unwrap();
    roundtrip(".tar.xz", xz.finish().unwrap(), true, "v9.9");
    roundtrip(
        ".tar.zst",
        zstd::encode_all(&tar[..], 1).unwrap(),
        false,
        "dxvk-9.9",
    );
}

fn location(path: PathBuf, rename_to_tag: bool) -> Location {
    Location {
        launcher: "test",
        label: "Test",
        anchor: path.clone(),
        path,
        flatpak: false,
        kind: "dxvk",
        rename_to_tag,
    }
}

#[test]
fn shared_links_preserve_existing_files_and_remove_only_matching_links() {
    let dir = std::env::temp_dir().join(format!(
        "pdb-links-{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    let store = dir.join("shared");
    let runner = store.join("dxvk-9.9");
    fs::create_dir_all(&runner).unwrap();
    let first = dir.join("first");
    let second = dir.join("second");
    let conflict = dir.join("conflict");
    fs::create_dir_all(conflict.join("dxvk-9.9")).unwrap();
    let destinations = vec![
        location(first.clone(), false),
        location(second.clone(), true),
        location(conflict.clone(), false),
    ];
    let result = link_runner(&runner, "v9.9", &destinations);
    assert_eq!(result.linked, 2);
    assert_eq!(result.warnings.len(), 1);
    assert_eq!(fs::read_link(first.join("dxvk-9.9")).unwrap(), runner);
    assert_eq!(fs::read_link(second.join("v9.9")).unwrap(), runner);
    assert!(conflict.join("dxvk-9.9").is_dir());
    assert!(shared_link_in(
        &first.join("dxvk-9.9"),
        &[location(store, false)]
    ));
    fs::remove_file(first.join("dxvk-9.9")).unwrap();
    assert!(runner.is_dir());
    assert!(second.join("v9.9").is_dir());
    remove_shared_links(&fs::canonicalize(&runner).unwrap(), &destinations).unwrap();
    assert!(!second.join("v9.9").exists());
    assert!(runner.is_dir());
    assert!(conflict.join("dxvk-9.9").is_dir());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shared_link_is_recognized_through_old_storage_alias() {
    let dir =
        crate::runner_migration::unique_dir(&std::env::temp_dir(), "storage-alias-test").unwrap();
    let current = dir.join("new/proton");
    fs::create_dir_all(current.join("GE")).unwrap();
    symlink(dir.join("new"), dir.join("old")).unwrap();
    let link = dir.join("launcher-link");
    symlink(dir.join("old/proton/GE"), &link).unwrap();
    assert!(shared_link_in(&link, &[location(current, false)]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn shared_extraction_wraps_multiple_top_level_entries() {
    let dir = std::env::temp_dir().join(format!(
        "pdb-archive-{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    let mut builder = tar::Builder::new(Vec::new());
    for name in ["one/file", "two/file"] {
        let mut header = tar::Header::new_gnu();
        header.set_size(1);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, name, &b"x"[..]).unwrap();
    }
    let tar = builder.into_inner().unwrap();
    let archive = dir.join("download");
    fs::write(&archive, zstd::encode_all(&tar[..], 1).unwrap()).unwrap();
    let installed = extract(
        &archive,
        "https://example.test/a.tar.zst",
        &dir,
        "v1",
        false,
        true,
    )
    .unwrap();
    assert_eq!(installed, vec![dir.join("v1")]);
    assert!(dir.join("v1/one/file").is_file());
    assert!(dir.join("v1/two/file").is_file());
    assert!(!dir.join("one").exists());
    assert!(!dir.join("two").exists());
    fs::remove_dir_all(&dir).unwrap();
}
