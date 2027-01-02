use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::platforms::chzzk::api::CHZZK_USER_AGENT;

const MAX_CACHED_TEXTURES: usize = 384;
const MAX_IN_FLIGHT: usize = 6;
const MAX_IMAGE_DIM: u32 = 480;
const FAILED_RETRY_AFTER: Duration = Duration::from_secs(45);

struct LoadedThumb {
    url: String,
    image: Option<ColorImage>,
}

struct CachedTexture {
    handle: TextureHandle,
    last_used_frame: u64,
}

/// Bounded LRU-guarded thumbnail texture cache (never evicts textures drawn recently).
pub struct ThumbnailCache {
    agent: ureq::Agent,
    textures: HashMap<String, CachedTexture>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashMap<String, Instant>,
    frame: u64,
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
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build();
        Self {
            agent: config.into(),
            textures: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashMap::new(),
            frame: 0,
            tx,
            rx,
        }
    }

    /// Drain decoded thumbnails from background threads and upload to GPU.
    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame = self.frame.wrapping_add(1);
        while let Ok(item) = self.rx.try_recv() {
            self.in_flight.remove(&item.url);
            let Some(color_image) = item.image else {
                if self.failed.len() >= 256 {
                    self.failed.retain(|_, t| t.elapsed() < FAILED_RETRY_AFTER);
                }
                self.failed.insert(item.url, Instant::now());
                continue;
            };

            if self.textures.contains_key(&item.url) {
                continue;
            }

            self.evict_stale();

            let handle = ctx.load_texture(&item.url, color_image, TextureOptions::LINEAR);
            self.textures.insert(
                item.url.clone(),
                CachedTexture {
                    handle,
                    last_used_frame: self.frame,
                },
            );
            self.order.push_back(item.url);
        }
    }

    /// Evict oldest entries that were not drawn in recent frames (prevents visible flicker/re-fetch loops).
    fn evict_stale(&mut self) {
        let protect_since = self.frame.saturating_sub(2);
        let max_scan = self.order.len();
        let mut scanned = 0;
        while self.textures.len() >= MAX_CACHED_TEXTURES && scanned < max_scan {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            scanned += 1;
            let recent = self
                .textures
                .get(&oldest)
                .is_some_and(|e| e.last_used_frame >= protect_since);
            if recent {
                self.order.push_back(oldest);
            } else {
                self.textures.remove(&oldest);
            }
        }
    }

    pub fn get_or_request(&mut self, url: &str, ctx: &egui::Context) -> Option<&TextureHandle> {
        if let Some(entry) = self.textures.get_mut(url) {
            entry.last_used_frame = self.frame;
            return Some(&entry.handle);
        }
        if let Some(failed_at) = self.failed.get(url) {
            if failed_at.elapsed() < FAILED_RETRY_AFTER {
                return None;
            }
            self.failed.remove(url);
        }
        if self.in_flight.contains(url) || self.in_flight.len() >= MAX_IN_FLIGHT {
            return None;
        }

        self.in_flight.insert(url.to_string());
        let url_owned = url.to_string();
        let agent = self.agent.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        thread::spawn(move || {
            let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut resp = agent
                    .get(&url_owned)
                    .header("User-Agent", CHZZK_USER_AGENT)
                    .header("Referer", "https://chzzk.naver.com/")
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
