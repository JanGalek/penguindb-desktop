use super::{BORDER, MUTED, PANEL};
use eframe::egui::{self, ColorImage, Context, CornerRadius, Frame, Margin, RichText, Stroke};
use futures_util::stream::{self, StreamExt};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const MAX_CACHED_TEXTURES: usize = 96;
const MAX_COVER_BYTES: u64 = 4 * 1024 * 1024;
const MAX_COVER_DIMENSION: u32 = 2048;

struct LoadedCover {
    url: String,
    result: Result<DecodedCover, String>,
}

struct DecodedCover {
    image: ColorImage,
    backdrop: ColorImage,
    size: [usize; 2],
}

struct CachedTexture {
    handle: egui::TextureHandle,
    size: [usize; 2],
    backdrop: Option<egui::TextureHandle>,
}

pub(super) struct CoverArt {
    full_resolution: bool,
    textures: HashMap<String, CachedTexture>,
    texture_order: VecDeque<String>,
    failures: HashMap<String, String>,
    failure_order: VecDeque<String>,
    pending: HashSet<String>,
    visible_requests: Vec<String>,
    placeholder: Option<egui::TextureHandle>,
    tx: Sender<LoadedCover>,
    rx: Receiver<LoadedCover>,
}

impl Default for CoverArt {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            full_resolution: false,
            textures: HashMap::new(),
            texture_order: VecDeque::new(),
            failures: HashMap::new(),
            failure_order: VecDeque::new(),
            pending: HashSet::new(),
            visible_requests: Vec::new(),
            placeholder: None,
            tx,
            rx,
        }
    }
}

impl CoverArt {
    pub(super) fn load_visible(&mut self, context: &Context) {
        let sources = std::mem::take(&mut self.visible_requests);
        self.request_library_many(context, sources);
    }

    fn queue_visible(&mut self, ui: &egui::Ui, url: &str, bounds: egui::Vec2) -> bool {
        let visible =
            ui.is_rect_visible(egui::Rect::from_min_size(ui.next_widget_position(), bounds));
        if visible
            && !self.textures.contains_key(url)
            && !self.pending.contains(url)
            && !self.failures.contains_key(url)
            && !self.visible_requests.iter().any(|source| source == url)
        {
            let validation = if Path::new(url).is_absolute() {
                validate_local_cover_path(url)
            } else {
                validate_cover_url(url)
            };
            match validation {
                Ok(()) => self.visible_requests.push(url.to_string()),
                Err(error) => self.remember_failure(url.to_string(), error),
            }
        }
        visible
    }

    pub(super) fn gallery() -> Self {
        Self {
            full_resolution: true,
            ..Default::default()
        }
    }

    pub(super) fn request_library_many(
        &mut self,
        context: &Context,
        sources: impl IntoIterator<Item = String>,
    ) {
        let (paths, urls): (Vec<_>, Vec<_>) = sources
            .into_iter()
            .partition(|source| Path::new(source).is_absolute());
        self.request_local_many(context, paths);
        self.request_many(context, urls);
    }

    pub(super) fn needs_fallback(&self, source: Option<&str>) -> bool {
        source.is_none_or(|source| self.failures.contains_key(source))
    }

    pub(super) fn preferred_url<'a>(
        &self,
        source: Option<&'a str>,
        fallback: Option<&'a str>,
    ) -> Option<&'a str> {
        if self.needs_fallback(source) {
            fallback.or(source)
        } else {
            source
        }
    }

    pub(super) fn show_pending(&mut self, ui: &mut egui::Ui, bounds: egui::Vec2) {
        self.show_placeholder(ui, bounds, "Loading cover", None, true);
    }

    pub(super) fn poll(&mut self, context: &Context) {
        while let Ok(loaded) = self.rx.try_recv() {
            self.pending.remove(&loaded.url);
            match loaded.result {
                Ok(DecodedCover {
                    image,
                    backdrop,
                    size,
                }) => {
                    self.failures.remove(&loaded.url);
                    self.failure_order.retain(|url| url != &loaded.url);
                    let cache_limit = if self.full_resolution {
                        2
                    } else {
                        MAX_CACHED_TEXTURES
                    };
                    while self.textures.len() >= cache_limit {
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
                    let backdrop = context.load_texture(
                        format!("cover-backdrop:{}", loaded.url),
                        backdrop,
                        egui::TextureOptions::LINEAR,
                    );
                    self.texture_order.push_back(loaded.url.clone());
                    self.textures.insert(
                        loaded.url,
                        CachedTexture {
                            handle,
                            size,
                            backdrop: Some(backdrop),
                        },
                    );
                }
                Err(error) => self.remember_failure(loaded.url, error),
            }
        }
    }

    pub(super) fn backdrop_shape(
        &self,
        url: Option<&str>,
        rect: egui::Rect,
    ) -> Option<egui::Shape> {
        let texture = self.textures.get(url?)?;
        let backdrop = texture.backdrop.as_ref()?;
        let aspect = texture.size[0] as f32 / texture.size[1] as f32;
        let target = rect.width() / rect.height().max(1.0);
        let uv_size = if aspect < target {
            egui::vec2(1.0, aspect / target)
        } else {
            egui::vec2(target / aspect, 1.0)
        };
        Some(egui::Shape::Rect(
            egui::epaint::RectShape::filled(rect, 20, egui::Color32::from_white_alpha(42))
                .with_texture(
                    backdrop.id(),
                    egui::Rect::from_center_size(egui::pos2(0.5, 0.5), uv_size),
                ),
        ))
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
        let full_resolution = self.full_resolution;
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
                        let result = download_cover(&client, &url, full_resolution).await;
                        LoadedCover { url, result }
                    }
                }))
                .buffer_unordered(if full_resolution { 1 } else { 6 });
                while let Some(loaded) = requests.next().await {
                    if sender.send(loaded).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            });
        });
    }

    pub(super) fn request_local_many(
        &mut self,
        context: &Context,
        paths: impl IntoIterator<Item = String>,
    ) {
        let mut seen = HashSet::new();
        let mut paths_to_load = Vec::new();
        for path in paths {
            if !seen.insert(path.clone())
                || self.textures.contains_key(&path)
                || self.pending.contains(&path)
                || self.failures.contains_key(&path)
            {
                continue;
            }
            match validate_local_cover_path(&path) {
                Ok(()) => {
                    self.pending.insert(path.clone());
                    paths_to_load.push(path);
                }
                Err(error) => self.remember_failure(path, error),
            }
        }
        if paths_to_load.is_empty() {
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
                        paths_to_load,
                        format!("Cannot start local image requests: {error}"),
                        &sender,
                        &context,
                    );
                    return;
                }
            };
            runtime.block_on(async {
                let mut requests =
                    stream::iter(paths_to_load.into_iter().map(load_local_cover_async))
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
            self.show_placeholder(ui, bounds, "No cover", None, false);
            return;
        };
        let visible = self.queue_visible(ui, url, bounds);
        if let Some(cached) = self.textures.get(url) {
            let texture = cached.handle.clone();
            let size = cached.size;
            if visible {
                self.texture_order.retain(|item| item != url);
                self.texture_order.push_back(url.to_string());
            }
            show_texture(ui, &texture, size, bounds);
            return;
        }

        if let Some(error) = self.failures.get(url).cloned() {
            self.show_placeholder(ui, bounds, "Cover unavailable", Some(error), false);
        } else {
            self.show_placeholder(ui, bounds, "Loading cover", None, true);
        }
    }

    pub(super) fn show_preview(
        &mut self,
        ui: &mut egui::Ui,
        url: Option<&str>,
        bounds: egui::Vec2,
    ) -> egui::Response {
        let visible = url.is_some_and(|url| self.queue_visible(ui, url, bounds));
        if let Some(texture) = url.and_then(|url| self.textures.get(url)) {
            if visible {
                let url = url.expect("A cached preview has a URL");
                self.texture_order.retain(|item| item != url);
                self.texture_order.push_back(url.to_string());
            }
            return show_texture(ui, &texture.handle, texture.size, bounds);
        }
        let failure = url.and_then(|url| self.failures.get(url));
        let pending = url.is_some_and(|url| {
            self.pending.contains(url) || self.visible_requests.iter().any(|source| source == url)
        });
        let response = Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_min_size(bounds);
                ui.set_max_size(bounds);
                ui.centered_and_justified(|ui| {
                    if pending {
                        super::components::loading_message(ui, "Loading preview…");
                    } else {
                        ui.label(super::components::WebIcon::Image.label(
                            ui.style(),
                            if failure.is_some() {
                                "Preview unavailable"
                            } else {
                                "Open media"
                            },
                            13.0,
                            MUTED,
                        ));
                    }
                });
            })
            .response;
        if let Some(error) = failure {
            response.on_hover_text(error)
        } else {
            response
        }
    }

    fn show_placeholder(
        &mut self,
        ui: &mut egui::Ui,
        size: egui::Vec2,
        label: &str,
        error: Option<String>,
        loading: bool,
    ) {
        if !loading {
            self.show_missing_cover(ui, size, error.as_deref().unwrap_or(label));
            return;
        }
        let frame = Frame::new()
            .fill(PANEL)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(4));
        let response = frame
            .show(ui, |ui| {
                let content_size = (size - frame.total_margin().sum()).max(egui::Vec2::ZERO);
                ui.set_min_size(content_size);
                ui.set_max_size(content_size);
                ui.centered_and_justified(|ui| {
                    let text = RichText::new(label).size(9.0).color(MUTED);
                    super::components::loading_message(ui, text);
                });
            })
            .response;
        if let Some(error) = error {
            response.on_hover_text(error);
        }
    }

    fn show_missing_cover(&mut self, ui: &mut egui::Ui, bounds: egui::Vec2, tooltip: &str) {
        let texture = self
            .placeholder
            .get_or_insert_with(|| {
                ui.ctx().load_texture(
                    "missing-cover",
                    missing_cover_image(),
                    egui::TextureOptions::LINEAR,
                )
            })
            .clone();
        let response = show_texture(ui, &texture, [128, 192], bounds);
        let icon = egui::Rect::from_center_size(
            response.rect.center(),
            egui::vec2(
                response.rect.width().min(32.0),
                response.rect.height().min(24.0),
            ),
        );
        let painter = ui
            .painter()
            .with_clip_rect(response.rect.intersect(ui.clip_rect()));
        super::paint_page_icon(
            &painter,
            icon,
            super::Page::Games,
            egui::Color32::from_rgba_unmultiplied(216, 180, 254, 178),
        );
        response.on_hover_text(tooltip);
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

fn show_texture(
    ui: &mut egui::Ui,
    texture: &egui::TextureHandle,
    size: [usize; 2],
    bounds: egui::Vec2,
) -> egui::Response {
    ui.allocate_ui_with_layout(
        bounds,
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.add(
                egui::Image::new(texture)
                    .fit_to_exact_size(fit_size(size, bounds))
                    .corner_radius(CornerRadius::same(8)),
            )
        },
    )
    .inner
}

fn missing_cover_image() -> ColorImage {
    let size = [128, 192];
    let mut image = ColorImage::filled(size, egui::Color32::TRANSPARENT);
    // Web fallback: purple-900/60 -> slate-800 -> fuchsia-900/40 over slate-900.
    for y in 0..size[1] {
        for x in 0..size[0] {
            let position =
                (x as f32 / (size[0] - 1) as f32 + y as f32 / (size[1] - 1) as f32) * 0.5;
            let (from, to, progress) = if position <= 0.5 {
                ([59_u8, 26, 98], [30_u8, 41, 59], position * 2.0)
            } else {
                ([30_u8, 41, 59], [54_u8, 24, 72], (position - 0.5) * 2.0)
            };
            let rgb: [u8; 3] = std::array::from_fn(|channel| {
                (from[channel] as f32 + (to[channel] as f32 - from[channel] as f32) * progress)
                    .round() as u8
            });
            image[(x, y)] = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
        }
    }
    image
}

async fn download_cover(
    client: &reqwest::Client,
    url: &str,
    full_resolution: bool,
) -> Result<DecodedCover, String> {
    let paths = super::image_cache::Paths::resolve()?;
    download_cover_cached(client, url, full_resolution, &paths).await
}

async fn download_cover_cached(
    client: &reqwest::Client,
    url: &str,
    full_resolution: bool,
    paths: &super::image_cache::Paths,
) -> Result<DecodedCover, String> {
    let max_bytes = if full_resolution {
        16 * 1024 * 1024
    } else {
        MAX_COVER_BYTES
    };
    let cached_paths = paths.clone();
    let cached_url = url.to_string();
    let (cached, generation) = tokio::task::spawn_blocking(move || {
        let cached = cached_paths.lookup(&cached_url, full_resolution, max_bytes)?;
        let image = cached
            .bytes
            .map(|bytes| {
                decode_image(bytes, full_resolution).map_err(|error| {
                    format!("Cached image is invalid; clear the image cache: {error}")
                })
            })
            .transpose()?;
        Ok::<_, String>((image, cached.generation))
    })
    .await
    .map_err(|error| format!("Cannot prepare cached image: {error}"))??;
    if let Some(image) = cached {
        return Ok(image);
    }
    let mut response = client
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
        .is_some_and(|length| length > max_bytes)
    {
        return Err(format!(
            "Image exceeds the {} MiB download limit",
            max_bytes / 1024 / 1024
        ));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("Cannot read cover image: {error}"))?
    {
        if bytes.len() as u64 + chunk.len() as u64 > max_bytes {
            return Err(format!(
                "Image exceeds the {} MiB download limit",
                max_bytes / 1024 / 1024
            ));
        }
        bytes.extend_from_slice(&chunk);
    }

    let paths = paths.clone();
    let url = url.to_string();
    tokio::task::spawn_blocking(move || {
        let image = decode_image(bytes.as_slice(), full_resolution)?;
        paths.store(&url, full_resolution, &bytes, generation)?;
        Ok(image)
    })
    .await
    .map_err(|error| format!("Cannot prepare downloaded image: {error}"))?
}

fn load_local_cover(path: &str) -> Result<DecodedCover, String> {
    let file = std::fs::File::open(path)
        .map_err(|error| format!("Cannot open local cover image: {error}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_COVER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Cannot read local cover image: {error}"))?;
    if bytes.len() as u64 > MAX_COVER_BYTES {
        return Err("Cover image exceeds the 4 MiB limit".into());
    }
    decode_cover(bytes)
}

async fn load_local_cover_async(path: String) -> LoadedCover {
    let file = path.clone();
    let result = tokio::task::spawn_blocking(move || load_local_cover(&file))
        .await
        .map_err(|error| format!("Cannot prepare local image: {error}"))
        .and_then(std::convert::identity);
    LoadedCover { url: path, result }
}

fn decode_cover(bytes: impl Into<Vec<u8>>) -> Result<DecodedCover, String> {
    decode_image(bytes, false)
}

fn decode_image(bytes: impl Into<Vec<u8>>, full_resolution: bool) -> Result<DecodedCover, String> {
    Ok(prepare_cover(decode_pixels(bytes, full_resolution)?))
}

fn decode_pixels(
    bytes: impl Into<Vec<u8>>,
    full_resolution: bool,
) -> Result<image::RgbaImage, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes.into()))
        .with_guessed_format()
        .map_err(|error| format!("Cannot identify cover image format: {error}"))?;
    let mut limits = image::Limits::default();
    let dimension = if full_resolution {
        4096
    } else {
        MAX_COVER_DIMENSION
    };
    limits.max_image_width = Some(dimension);
    limits.max_image_height = Some(dimension);
    limits.max_alloc = Some(if full_resolution {
        128 * 1024 * 1024
    } else {
        16 * 1024 * 1024
    });
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|error| format!("Cannot decode cover image: {error}"))?;
    let decoded = if full_resolution {
        decoded
    } else {
        decoded.thumbnail(320, 400)
    }
    .to_rgba8();
    Ok(decoded)
}

fn prepare_cover(decoded: image::RgbaImage) -> DecodedCover {
    let size = [decoded.width() as usize, decoded.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    let blurred = image::imageops::blur(&image::imageops::thumbnail(&decoded, 96, 96), 8.0);
    let backdrop = ColorImage::from_rgba_unmultiplied(
        [blurred.width() as usize, blurred.height() as usize],
        blurred.as_raw(),
    );
    DecodedCover {
        image,
        backdrop,
        size,
    }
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
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Image URLs must not contain credentials".into());
    }
    let app_cover = url
        .path()
        .strip_prefix("/post-cover/")
        .or_else(|| url.path().strip_prefix("/guide-cover/"))
        .or_else(|| url.path().strip_prefix("/game-client-covers/"))
        .is_some_and(|id| !id.is_empty() && !id.contains('/'));
    if app_cover && url.username().is_empty() && url.password().is_none() {
        let base = reqwest::Url::parse(crate::api::BASE_URL)
            .map_err(|error| format!("Invalid API image origin: {error}"))?;
        if url.origin() == base.origin()
            || (url.scheme() == "https"
                && url.host_str() == Some("penguindb.jangalek.dev")
                && url.port_or_known_default() == Some(443))
        {
            return Ok(());
        }
    }
    if url.scheme() != "https" || url.port_or_known_default() != Some(443) {
        return Err("Cover images must use HTTPS on the standard port".into());
    }
    let valid_path = match url.host_str() {
        Some("images.igdb.com") => url.path().starts_with("/igdb/image/upload/"),
        Some(host) if host.ends_with(".steamstatic.com") => {
            url.path().starts_with("/store_item_assets/steam/apps/")
                || url.path().starts_with("/steam/apps/")
        }
        Some("steamcdn-a.akamaihd.net") => url.path().starts_with("/steam/apps/"),
        Some("i.ytimg.com") => {
            url.path().starts_with("/vi/") || url.path().starts_with("/vi_webp/")
        }
        Some("wow.zamimg.com") => url.path().starts_with("/uploads/blog/images/"),
        _ => false,
    };
    if !valid_path {
        return Err("Cover URL is not from a supported game-image CDN".into());
    }
    Ok(())
}

fn validate_local_cover_path(raw: &str) -> Result<(), String> {
    let path = Path::new(raw);
    if !path.is_absolute() {
        return Err("Local cover paths must be absolute".into());
    }
    let supported_extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "jpg" | "jpeg" | "png" | "webp"
            )
        });
    if !supported_extension {
        return Err("Local cover must be a JPEG, PNG or WebP image".into());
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
#[path = "../../tests/unit/native_ui/cover_art.rs"]
mod tests;
