use super::{BORDER, MUTED, PANEL};
use eframe::egui::{self, ColorImage, Context, CornerRadius, Frame, Margin, RichText, Stroke};
use futures_util::stream::{self, StreamExt};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const MAX_CACHED_TEXTURES: usize = 96;
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;
const MAX_COVER_DIMENSION: u32 = 2048;

struct LoadedCover {
    url: String,
    result: Result<(ColorImage, [usize; 2]), String>,
}

struct CachedTexture {
    handle: egui::TextureHandle,
    size: [usize; 2],
}

pub(super) struct CoverArt {
    textures: HashMap<String, CachedTexture>,
    texture_order: VecDeque<String>,
    failures: HashMap<String, String>,
    failure_order: VecDeque<String>,
    pending: HashSet<String>,
    tx: Sender<LoadedCover>,
    rx: Receiver<LoadedCover>,
}

impl Default for CoverArt {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            texture_order: VecDeque::new(),
            failures: HashMap::new(),
            failure_order: VecDeque::new(),
            pending: HashSet::new(),
            tx,
            rx,
        }
    }
}

impl CoverArt {
    pub(super) fn poll(&mut self, context: &Context) {
        while let Ok(loaded) = self.rx.try_recv() {
            self.pending.remove(&loaded.url);
            match loaded.result {
                Ok((image, size)) => {
                    self.failures.remove(&loaded.url);
                    self.failure_order.retain(|url| url != &loaded.url);
                    while self.textures.len() >= MAX_CACHED_TEXTURES {
                        if let Some(oldest) = self.texture_order.pop_front() {
                            self.textures.remove(&oldest);
                        } else {
                            break;
                        }
                    }
                    let handle = context.load_texture(
                        format!("cover:{}", loaded.url),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.texture_order.push_back(loaded.url.clone());
                    self.textures
                        .insert(loaded.url, CachedTexture { handle, size });
                }
                Err(error) => self.remember_failure(loaded.url, error),
            }
        }
    }

    pub(super) fn request_many(
        &mut self,
        context: &Context,
        urls: impl IntoIterator<Item = String>,
    ) {
        let mut seen = HashSet::new();
        let mut urls_to_fetch = Vec::new();
        for url in urls {
            if !seen.insert(url.clone())
                || self.textures.contains_key(&url)
                || self.pending.contains(&url)
                || self.failures.contains_key(&url)
            {
                continue;
            }
            match validate_cover_url(&url) {
                Ok(()) => {
                    self.pending.insert(url.clone());
                    urls_to_fetch.push(url);
                }
                Err(error) => self.remember_failure(url, error),
            }
        }
        if urls_to_fetch.is_empty() {
            return;
        }

        let sender = self.tx.clone();
        let context = context.clone();
        thread::spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    send_failures(
                        urls_to_fetch,
                        format!("Cannot start cover image requests: {error}"),
                        &sender,
                        &context,
                    );
                    return;
                }
            };
            runtime.block_on(async move {
                let client = match reqwest::Client::builder()
                    .timeout(Duration::from_secs(12))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                {
                    Ok(client) => client,
                    Err(error) => {
                        send_failures(
                            urls_to_fetch,
                            format!("Cannot create cover image client: {error}"),
                            &sender,
                            &context,
                        );
                        return;
                    }
                };

                let mut requests = stream::iter(urls_to_fetch.into_iter().map(|url| {
                    let client = client.clone();
                    async move {
                        let result = download_cover(&client, &url).await;
                        LoadedCover { url, result }
                    }
                }))
                .buffer_unordered(6);
                while let Some(loaded) = requests.next().await {
                    if sender.send(loaded).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            });
        });
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, url: Option<&str>, bounds: egui::Vec2) {
        let Some(url) = url else {
            self.show_placeholder(ui, bounds, "No cover", None);
            return;
        };
        if let Some(cached) = self.textures.get(url) {
            let texture = cached.handle.clone();
            let size = fit_size(cached.size, bounds);
            self.texture_order.retain(|item| item != url);
            self.texture_order.push_back(url.to_string());
            ui.allocate_ui_with_layout(
                bounds,
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.add(egui::Image::new(&texture).fit_to_exact_size(size));
                },
            );
            return;
        }

        if let Some(error) = self.failures.get(url).cloned() {
            self.show_placeholder(ui, bounds, "Cover unavailable", Some(error));
        } else {
            self.show_placeholder(ui, bounds, "Loading cover", None);
        }
    }

    fn show_placeholder(
        &self,
        ui: &mut egui::Ui,
        size: egui::Vec2,
        label: &str,
        error: Option<String>,
    ) {
        let response = Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                let content_size = size - egui::vec2(8.0, 8.0);
                ui.set_min_size(content_size);
                ui.set_max_size(content_size);
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(label).size(9.0).color(MUTED));
                });
            })
            .response;
        if let Some(error) = error {
            response.on_hover_text(error);
        }
    }

    fn remember_failure(&mut self, url: String, error: String) {
        if !self.failures.contains_key(&url) {
            self.failure_order.push_back(url.clone());
        }
        self.failures.insert(url, error);
        while self.failure_order.len() > MAX_CACHED_TEXTURES {
            if let Some(oldest) = self.failure_order.pop_front() {
                self.failures.remove(&oldest);
            }
        }
    }
}

async fn download_cover(
    client: &reqwest::Client,
    url: &str,
) -> Result<(ColorImage, [usize; 2]), String> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Cannot download cover: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Cover request failed with HTTP {}",
            response.status()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_COVER_BYTES)
    {
        return Err("Cover image exceeds the 4 MiB download limit".into());
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("Cannot read cover image: {error}"))?;
    if bytes.len() as u64 > MAX_COVER_BYTES {
        return Err("Cover image exceeds the 4 MiB download limit".into());
    }

    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("Cannot identify cover image format: {error}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_COVER_DIMENSION);
    limits.max_image_height = Some(MAX_COVER_DIMENSION);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|error| format!("Cannot decode cover image: {error}"))?
        .thumbnail(320, 400)
        .to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    Ok((image, size))
}

fn send_failures(
    urls: Vec<String>,
    error: String,
    sender: &Sender<LoadedCover>,
    context: &Context,
) {
    for url in urls {
        if sender
            .send(LoadedCover {
                url,
                result: Err(error.clone()),
            })
            .is_err()
        {
            return;
        }
    }
    context.request_repaint();
}

fn validate_cover_url(raw: &str) -> Result<(), String> {
    let url = reqwest::Url::parse(raw).map_err(|error| format!("Invalid cover URL: {error}"))?;
    if url.scheme() != "https" || url.port_or_known_default() != Some(443) {
        return Err("Cover images must use HTTPS on the standard port".into());
    }
    let valid_path = match url.host_str() {
        Some("images.igdb.com") => url.path().starts_with("/igdb/image/upload/"),
        Some(host) if host.ends_with(".steamstatic.com") => {
            url.path().starts_with("/store_item_assets/steam/apps/")
        }
        Some("steamcdn-a.akamaihd.net") => url.path().starts_with("/steam/apps/"),
        _ => false,
    };
    if !valid_path {
        return Err("Cover URL is not from a supported game-image CDN".into());
    }
    Ok(())
}

fn fit_size(image_size: [usize; 2], bounds: egui::Vec2) -> egui::Vec2 {
    let image_aspect = image_size[0] as f32 / image_size[1] as f32;
    let bounds_aspect = bounds.x / bounds.y;
    if image_aspect > bounds_aspect {
        egui::vec2(bounds.x, bounds.x / image_aspect)
    } else {
        egui::vec2(bounds.y * image_aspect, bounds.y)
    }
}

#[cfg(test)]
mod tests {
    use super::{fit_size, validate_cover_url};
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
    fn fits_landscape_and_portrait_covers_without_distortion() {
        let landscape = fit_size([460, 215], vec2(88.0, 104.0));
        assert!((landscape.x - 88.0).abs() < 0.01);
        assert!((landscape.y - 41.13).abs() < 0.01);

        let portrait = fit_size([264, 374], vec2(88.0, 104.0));
        assert!((portrait.x - 73.41).abs() < 0.01);
        assert!((portrait.y - 104.0).abs() < 0.01);
    }
}
