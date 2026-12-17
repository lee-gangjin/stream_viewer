use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use ureq::tls::{TlsConfig, TlsProvider};

use crate::platforms::chzzk::api::CHZZK_USER_AGENT;

const MAX_CACHED_TEXTURES: usize = 96;
const MAX_IN_FLIGHT: usize = 6;
const MAX_IMAGE_DIM: u32 = 480;

struct LoadedThumb {
    url: String,
    image: Option<ColorImage>,
}

/// Strict-capacity FIFO thumbnail texture cache shared across CHZZK & SOOP.
pub struct ThumbnailCache {
    agent: ureq::Agent,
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
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        Self {
            agent: config.into(),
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

    pub fn get_or_request(&mut self, url: &str, ctx: &egui::Context) -> Option<&TextureHandle> {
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
        let agent = self.agent.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let referer = if url_owned.contains("sooplive") || url_owned.contains("afreeca") {
                    "https://www.sooplive.co.kr/"
                } else {
                    "https://chzzk.naver.com/"
                };
                let mut resp = agent
                    .get(&url_owned)
                    .header("User-Agent", CHZZK_USER_AGENT)
                    .header("Referer", referer)
                    .call()
                    .ok()?;

                let mut bytes = Vec::with_capacity(32 * 1024);
                resp.body_mut()
                    .as_reader()
                    .take(2 * 1024 * 1024)
                    .read_to_end(&mut bytes)
                    .ok()?;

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
