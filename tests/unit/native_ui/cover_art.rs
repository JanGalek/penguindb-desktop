use super::{fit_size, validate_cover_url, validate_local_cover_path};
use eframe::egui::vec2;

#[test]
fn accepts_https_igdb_and_steam_cover_urls() {
    assert!(validate_cover_url(
        "https://images.igdb.com/igdb/image/upload/t_cover_small_2x/co1.webp"
    )
    .is_ok());
    assert!(validate_cover_url(
        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/header.jpg"
    )
    .is_ok());
}

#[test]
fn rejects_non_https_and_untrusted_cover_urls() {
    assert!(validate_cover_url("http://images.igdb.com/igdb/image/upload/cover.webp").is_err());
    assert!(validate_cover_url("https://example.com/cover.jpg").is_err());
    assert!(validate_cover_url("https://127.0.0.1/cover.jpg").is_err());
}

#[test]
fn validates_local_cover_paths_without_allowing_relative_or_other_files() {
    assert!(validate_local_cover_path("/home/user/Steam/grid/cover.png").is_ok());
    assert!(validate_local_cover_path("cover.png").is_err());
    assert!(validate_local_cover_path("/home/user/.ssh/id_rsa").is_err());
}

#[test]
fn fits_landscape_and_portrait_covers_without_distortion() {
    let landscape = fit_size([460, 215], vec2(88.0, 104.0));
    assert!((landscape.x - 88.0).abs() < 0.01);
    assert!((landscape.y - 41.13).abs() < 0.01);

    let portrait = fit_size([264, 374], vec2(88.0, 104.0));
    assert!((portrait.x - 73.41).abs() < 0.01);
    assert!((portrait.y - 104.0).abs() < 0.01);
}
