pub mod chat_types;
pub mod chzzk;

use anyhow::Result;

use crate::platforms::chzzk::models::{LiveSummary, ResolvedStream};

/// Supported streaming platform inside Stream Viewer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum PlatformKind {
    #[default]
    Chzzk,
}

impl PlatformKind {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Chzzk => "치지직",
        }
    }
}

/// Shared contract implemented by the streaming platform module.
#[allow(dead_code)]
pub trait PlatformProvider: Send + Sync {
    fn platform(&self) -> PlatformKind;
    fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>>;
    fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>>;
    fn search_lives(&self, keyword: &str, size: usize) -> Result<Vec<LiveSummary>>;
    fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream>;
    fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool>;
}
