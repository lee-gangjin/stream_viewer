pub mod chzzk;
pub mod soop;

use anyhow::Result;

use crate::platforms::chzzk::models::{LiveSummary, ResolvedStream};

/// Supported streaming platforms inside Stream Viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    Chzzk,
    Soop,
}

impl PlatformKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chzzk => "CHZZK",
            Self::Soop => "SOOP",
        }
    }
}

/// Shared contract implemented by each streaming platform module (CHZZK / SOOP).
#[allow(dead_code)]
pub trait PlatformProvider: Send + Sync {
    fn platform(&self) -> PlatformKind;
    fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>>;
    fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>>;
    fn search_lives(&self, keyword: &str, size: usize) -> Result<Vec<LiveSummary>>;
    fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream>;
    fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool>;
}
