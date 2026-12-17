use anyhow::{Result, bail};

use crate::platforms::{PlatformKind, PlatformProvider};
use crate::platforms::chzzk::models::{LiveSummary, ResolvedStream};

/// Placeholder SOOP platform client wired to the shared `PlatformProvider` contract.
#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct SoopClient;

impl SoopClient {
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self
    }
}

impl PlatformProvider for SoopClient {
    fn platform(&self) -> PlatformKind {
        PlatformKind::Soop
    }

    fn fetch_popular_lives(&self, _size: usize) -> Result<Vec<LiveSummary>> {
        bail!("SOOP 생방송 목록 연동은 아직 구현 전입니다.")
    }

    fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>> {
        bail!("SOOP 팔로우 연동은 아직 구현 전입니다.")
    }

    fn search_lives(&self, _keyword: &str, _size: usize) -> Result<Vec<LiveSummary>> {
        bail!("SOOP 검색 연동은 아직 구현 전입니다.")
    }

    fn resolve_live_stream(&self, _input: &str) -> Result<ResolvedStream> {
        bail!("SOOP 스트림 재생 연동은 아직 구현 전입니다.")
    }

    fn set_follow(&self, _channel_id: &str, _follow: bool) -> Result<bool> {
        bail!("SOOP 팔로우 변경 연동은 아직 구현 전입니다.")
    }
}

#[cfg(test)]
mod tests {
    use super::SoopClient;
    use crate::platforms::{PlatformKind, PlatformProvider};

    #[test]
    fn reports_soop_platform_and_unimplemented_error() {
        let client = SoopClient::new();
        assert_eq!(client.platform(), PlatformKind::Soop);
        assert!(client.fetch_popular_lives(10).is_err());
    }
}
