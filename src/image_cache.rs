use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::platforms::chzzk::api::ChzzkClient;

const MAX_CACHED_TEXTURES: usize = 72;
const MAX_IN_FLIGHT: usize = 4;
const MAX_IMAGE_DIM: u32 = 480;

struct LoadedThumb {
    url: String,
    image: Option<ColorImage>,
}

/// Strict-capacity FIFO/LRU thumbnail texture cache (~11 MB max VRAM/RAM).
pub struct ThumbnailCache {
    textures: HashMap<String, TextureHandle>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<LoadedThumb>,
    rx: Receiver<LoadedThumb>,
}

impl ThumbnailCache {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Drain decoded thumbnails from background threads and upload to GPU.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(item) = self.rx.try_recv() {
            self.in_flight.remove(&item.url);
            let Some(color_image) = item.image else {
                self.failed.insert(item.url);
                continue;
            };

            if self.textures.contains_key(&item.url) {
                continue;
            }

            while self.order.len() >= MAX_CACHED_TEXTURES {
                if let Some(oldest) = self.order.pop_front() {
                    self.textures.remove(&oldest);
                }
            }

            let handle = ctx.load_texture(&item.url, color_image, TextureOptions::LINEAR);
            self.textures.insert(item.url.clone(), handle);
            self.order.push_back(item.url);
        }
    }

    pub fn get_or_request(
        &mut self,
        url: &str,
        client: &Arc<ChzzkClient>,
        ctx: &egui::Context,
    ) -> Option<&TextureHandle> {
        if self.textures.contains_key(url) {
            return self.textures.get(url);
        }
        if self.failed.contains(url)
            || self.in_flight.contains(url)
            || self.in_flight.len() >= MAX_IN_FLIGHT
        {
            return None;
        }

        self.in_flight.insert(url.to_string());
        let url_owned = url.to_string();
        let client = Arc::clone(client);
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let bytes = client.fetch_image_bytes(&url_owned).ok()?;
                let mut dyn_img = image::load_from_memory(&bytes).ok()?;
                if dyn_img.width() > MAX_IMAGE_DIM || dyn_img.height() > MAX_IMAGE_DIM {
                    dyn_img = dyn_img.thumbnail(MAX_IMAGE_DIM, MAX_IMAGE_DIM);
                }
                let rgba = dyn_img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
            }))
            .ok()
            .flatten();

            let _ = tx.send(LoadedThumb {
                url: url_owned,
                image: decoded,
            });
            ctx.request_repaint();
        });

        None
    }

    pub fn clear_failed(&mut self) {
        self.failed.clear();
    }
}
