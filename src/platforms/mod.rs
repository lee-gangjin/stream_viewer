pub mod chat_types;
pub mod chzzk;
pub mod soop;

use anyhow::Result;

use crate::platforms::chzzk::models::{LiveSummary, ResolvedStream};

/// Supported streaming platforms / feed filter modes inside Stream Viewer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PlatformKind {
    All,
    #[default]
    Chzzk,
    Soop,
}

impl PlatformKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "전체",
            Self::Chzzk => "치지직",
            Self::Soop => "숲",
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
