use anyhow::{Context, Result, anyhow, bail};
use std::time::Duration;
use ureq::tls::{TlsConfig, TlsProvider};

use super::models::{
    ApiResponse, LiveDetail, LivePlayback, LiveSummary, LivesContent, ResolvedStream,
};

pub const CHZZK_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub struct ChzzkClient {
    agent: ureq::Agent,
}

impl ChzzkClient {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .build(),
            )
            .build();
        Self {
            agent: config.into(),
        }
    }

    /// Fetch popular live broadcasts for quick testing & home feed.
    pub fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>> {
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/lives?size={size}&sortType=POPULAR"
        );
        let resp: ApiResponse<LivesContent> = self
            .agent
            .get(&url)
            .header("User-Agent", CHZZK_USER_AGENT)
            .call()
            .context("Failed to request popular lives")?
            .body_mut()
            .read_json()
            .context("Failed to parse popular lives JSON")?;

        if resp.code != 200 {
            bail!(
                "CHZZK API error ({}): {}",
                resp.code,
                resp.message.unwrap_or_default()
            );
        }

        Ok(resp.content.map(|c| c.data).unwrap_or_default())
    }

    /// Resolve a channel ID or live URL into playable HLS/LL-HLS stream metadata.
    pub fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream> {
        let channel_id = parse_channel_id(input)?;
        let url = format!(
            "https://api.chzzk.naver.com/service/v2/channels/{channel_id}/live-detail"
        );

        let resp: ApiResponse<LiveDetail> = self
            .agent
            .get(&url)
            .header("User-Agent", CHZZK_USER_AGENT)
            .header("Referer", "https://chzzk.naver.com/")
            .call()
            .context("Failed to request live-detail")?
            .body_mut()
            .read_json()
            .context("Failed to parse live-detail JSON")?;

        if resp.code != 200 {
            bail!(
                "CHZZK API error ({}): {}",
                resp.code,
                resp.message.unwrap_or_default()
            );
        }

        let detail = resp
            .content
            .ok_or_else(|| anyhow!("No live detail found for channel {channel_id}"))?;

        if detail.status.as_deref() != Some("OPEN") {
            bail!("Stream is currently offline (status: {:?})", detail.status);
        }

        if detail.adult == Some(true) {
            bail!("Adult-restricted stream requires login cookies (Phase 2)");
        }

        let playback_raw = detail
            .live_playback_json
            .ok_or_else(|| anyhow!("livePlaybackJson is missing"))?;
        let playback: LivePlayback =
            serde_json::from_str(&playback_raw).context("Failed to parse livePlaybackJson")?;

        let mut hls_url: Option<String> = None;
        let mut llhls_url: Option<String> = None;

        for media in playback.media {
            if media.protocol.as_deref() != Some("HLS") {
                continue;
            }
            match media.media_id.as_deref() {
                Some("LLHLS") => llhls_url = media.path,
                Some("HLS") => hls_url = media.path,
                _ => {
                    if hls_url.is_none() {
                        hls_url = media.path;
                    }
                }
            }
        }

        let primary_hls = hls_url
            .or_else(|| llhls_url.clone())
            .ok_or_else(|| anyhow!("No HLS stream path available"))?;

        let channel_name = detail
            .channel
            .and_then(|c| c.channel_name)
            .unwrap_or_else(|| channel_id.clone());

        Ok(ResolvedStream {
            channel_id,
            channel_name,
            live_title: detail.live_title.unwrap_or_else(|| "Untitled".into()),
            category: detail.live_category_value.unwrap_or_default(),
            concurrent_users: detail.concurrent_user_count.unwrap_or(0),
            chat_channel_id: detail.chat_channel_id,
            hls_url: primary_hls,
            llhls_url,
        })
    }
}

/// Extract a 32-char channel ID from either a raw ID or a chzzk.naver.com URL.
pub fn parse_channel_id(input: &str) -> Result<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("Channel ID or URL is empty");
    }

    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let segments: Vec<&str> = without_query
        .trim_end_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();

    // Prefer a 32-char hex channel ID if present in URL segments (handles /<id>/live, /live/<id>, etc.).
    if let Some(hex_id) = segments
        .iter()
        .rev()
        .find(|s| s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return Ok((*hex_id).to_string());
    }

    let candidate = segments.last().copied().unwrap_or(without_query);
    if candidate.is_empty() {
        bail!("Invalid channel ID or URL: {input}");
    }

    Ok(candidate.to_string())
}

#[cfg(test)]
mod tests {
    use super::parse_channel_id;

    #[test]
    fn parses_raw_id_and_urls() {
        assert_eq!(
            parse_channel_id("c395b33989e330bce7aca90f8abcadbf").unwrap(),
            "c395b33989e330bce7aca90f8abcadbf"
        );
        assert_eq!(
            parse_channel_id("https://chzzk.naver.com/live/c395b33989e330bce7aca90f8abcadbf?ref=home")
                .unwrap(),
            "c395b33989e330bce7aca90f8abcadbf"
        );
        assert_eq!(
            parse_channel_id("https://chzzk.naver.com/c395b33989e330bce7aca90f8abcadbf/").unwrap(),
            "c395b33989e330bce7aca90f8abcadbf"
        );
        assert!(parse_channel_id("   ").is_err());
    }
}
