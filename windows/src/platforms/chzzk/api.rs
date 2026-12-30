use anyhow::{Context, Result, anyhow, bail};
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use std::io::Read;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use super::auth::NaverCookies;
use crate::platforms::{PlatformKind, PlatformProvider};
use super::models::{
    ApiResponse, CategoriesContent, CategorySummary, ChannelDetail, ChannelPageData,
    ChannelVideosContent, ChannelsFollowingsContent, ChatAccessTokenContent, EmojiItem,
    EmojiPacksContent, FollowingLivesContent, LiveDetail, LivePlayback, LiveSummary, LivesContent,
    ResolvedStream, ResolvedVod, SearchChannelsContent, SearchLivesContent, UserStatus,
    VideoDetail, VideoSummary,
};

pub const CHZZK_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub struct ChzzkClient {
    agent: ureq::Agent,
    cookie_header: RwLock<Option<String>>,
}

impl ChzzkClient {
    pub fn new(initial_cookies: Option<&NaverCookies>) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build();
        Self {
            agent: config.into(),
            cookie_header: RwLock::new(initial_cookies.map(|c| c.cookie_header())),
        }
    }

    pub fn set_cookies(&self, cookies: Option<&NaverCookies>) {
        *self.cookie_header.write() = cookies.map(|c| c.cookie_header());
    }

    pub fn has_cookies(&self) -> bool {
        self.cookie_header.read().is_some()
    }

    pub fn cookie_header_cloned(&self) -> Option<String> {
        self.cookie_header.read().clone()
    }

    fn apply_common_headers<B>(&self, mut req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        req = req
            .header("User-Agent", CHZZK_USER_AGENT)
            .header("Origin", "https://chzzk.naver.com")
            .header("Referer", "https://chzzk.naver.com/")
            .header("Accept", "application/json, text/plain, */*")
            .header("Front-Client-Platform-Type", "PC")
            .header("Front-Client-Product-Type", "web");
        if let Some(cookie) = self.cookie_header.read().as_deref() {
            req = req.header("Cookie", cookie);
        }
        req
    }

    fn get_api<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let req = self.apply_common_headers(self.agent.get(url));
        let resp: ApiResponse<T> = req
            .call()
            .with_context(|| format!("Failed to request {url}"))?
            .body_mut()
            .read_json()
            .with_context(|| format!("Failed to parse JSON from {url}"))?;

        if resp.code != 200 {
            bail!(
                "CHZZK API error ({}): {}",
                resp.code,
                resp.message.unwrap_or_default()
            );
        }

        resp.content
            .ok_or_else(|| anyhow!("Empty API content from {url}"))
    }

    /// Check current Naver / CHZZK login session status.
    pub fn fetch_user_status(&self) -> Result<UserStatus> {
        self.get_api("https://comm-api.game.naver.com/nng_main/v1/user/getUserStatus")
    }

    /// Fetch popular or latest live broadcasts for home grid & sidebar.
    pub fn fetch_lives(&self, size: usize, sort_type: &str) -> Result<Vec<LiveSummary>> {
        let sort = percent_encode(sort_type);
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/lives?size={size}&sortType={sort}"
        );
        let content: LivesContent = self.get_api(&url)?;
        Ok(content.data)
    }

    /// Fetch popular live broadcasts for home grid & sidebar.
    pub fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>> {
        self.fetch_lives(size, "POPULAR")
    }

    /// Fetch all followed channels (including offline channels for sidebar display).
    pub fn fetch_following_channels(&self, size: usize) -> Result<Vec<ChannelDetail>> {
        if !self.has_cookies() {
            bail!("팔로우 목록을 보려면 로그인이 필요합니다.");
        }
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/channels/followings?page=0&size={size}&sortType=FOLLOW"
        );
        let content: ChannelsFollowingsContent = self.get_api(&url)?;
        Ok(content
            .following_list
            .into_iter()
            .filter_map(|item| {
                let mut ch = item.channel?;
                if ch.channel_id.is_none() {
                    ch.channel_id = item.channel_id;
                }
                if ch.open_live.is_none() {
                    // `liveInfo` is always present even for offline channels; live status lives in `streamer.openLive`.
                    ch.open_live = item.streamer.and_then(|s| s.open_live);
                }
                Some(ch)
            })
            .collect())
    }

    /// Fetch live broadcasts from channels the logged-in user follows.
    pub fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>> {
        if !self.has_cookies() {
            bail!("팔로우 목록을 보려면 로그인이 필요합니다.");
        }
        let content: FollowingLivesContent =
            self.get_api("https://api.chzzk.naver.com/service/v1/channels/followings/live")?;
        let items = if !content.data.is_empty() {
            content.data
        } else {
            content.following_list
        };
        Ok(items.into_iter().map(|i| i.into_summary()).collect())
    }

    /// Fetch top live categories for category filter chips.
    pub fn fetch_categories(&self, size: usize) -> Result<Vec<CategorySummary>> {
        let url = format!("https://api.chzzk.naver.com/service/v1/categories/live?size={size}");
        let content: CategoriesContent = self.get_api(&url)?;
        Ok(content.data)
    }

    /// Fetch live broadcasts for a specific category.
    pub fn fetch_category_lives(
        &self,
        category_type: &str,
        category_id: &str,
        size: usize,
        sort_type: &str,
    ) -> Result<Vec<LiveSummary>> {
        let cat_type = percent_encode(category_type);
        let cat_id = percent_encode(category_id);
        let sort = percent_encode(sort_type);
        let url = format!(
            "https://api.chzzk.naver.com/service/v2/categories/{cat_type}/{cat_id}/lives?size={size}&sortType={sort}"
        );
        let content: LivesContent = self.get_api(&url)?;
        Ok(content.data)
    }

    /// Search live broadcasts by keyword.
    pub fn search_lives(&self, keyword: &str, size: usize) -> Result<Vec<LiveSummary>> {
        let q = percent_encode(keyword.trim());
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/search/lives?keyword={q}&offset=0&size={size}"
        );
        let content: SearchLivesContent = self.get_api(&url)?;
        Ok(content
            .data
            .into_iter()
            .filter_map(|item| item.into_summary())
            .collect())
    }

    /// Search channels by keyword (includes offline channels for channel page & follow).
    pub fn search_channels(&self, keyword: &str, size: usize) -> Result<Vec<ChannelDetail>> {
        let q = percent_encode(keyword.trim());
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/search/channels?keyword={q}&offset=0&size={size}"
        );
        let content: SearchChannelsContent = self.get_api(&url)?;
        Ok(content
            .data
            .into_iter()
            .filter_map(|item| item.channel)
            .collect())
    }

    /// Fetch full channel page data (profile, current live status if open, recent VODs).
    pub fn fetch_channel_page(&self, channel_id: &str) -> Result<ChannelPageData> {
        let id = parse_channel_id(channel_id)?;
        let ch_url = format!("https://api.chzzk.naver.com/service/v1/channels/{id}");
        let detail: ChannelDetail = self.get_api(&ch_url)?;

        let live = if detail.open_live == Some(true) {
            let live_url =
                format!("https://api.chzzk.naver.com/service/v2/channels/{id}/live-detail");
            self.get_api::<LiveDetail>(&live_url).ok()
        } else {
            None
        };

        let (videos, videos_total_pages) = self
            .fetch_channel_videos(&id, "LATEST", 0, 12)
            .unwrap_or_else(|_| (Vec::new(), None));

        Ok(ChannelPageData {
            detail,
            live,
            videos,
            videos_total_pages,
        })
    }

    /// Fetch paginated VODs for a channel (`LATEST` or `POPULAR`), returning `(items, total_pages)`.
    pub fn fetch_channel_videos(
        &self,
        channel_id: &str,
        sort_type: &str,
        page: usize,
        size: usize,
    ) -> Result<(Vec<VideoSummary>, Option<u64>)> {
        let id = parse_channel_id(channel_id)?;
        let sort = percent_encode(sort_type);
        let vid_url = format!(
            "https://api.chzzk.naver.com/service/v1/channels/{id}/videos?sortType={sort}&pagingType=PAGE&page={page}&size={size}"
        );
        let content: ChannelVideosContent = self.get_api(&vid_url)?;
        Ok((content.data, content.total_pages))
    }

    /// Resolve a VOD number or video URL into a playable HLS / MP4 stream URL.
    pub fn resolve_vod_stream(
        &self,
        input: &str,
        preferred_height: Option<i64>,
    ) -> Result<ResolvedVod> {
        let video_no = parse_video_no(input)?;
        let url = format!("https://api.chzzk.naver.com/service/v3/videos/{video_no}");
        let detail: VideoDetail = self.get_api(&url)?;

        if detail.adult == Some(true) && !self.has_cookies() {
            bail!("성인 인증이 필요한 VOD입니다. 상단에서 네이버 로그인 후 시청할 수 있습니다.");
        }

        let stream_url = if let Some(rewind_raw) = detail.live_rewind_playback_json.as_deref()
            && let Ok(playback) = serde_json::from_str::<LivePlayback>(rewind_raw)
            && let Some(path) = playback
                .media
                .into_iter()
                .find(|m| m.protocol.as_deref() == Some("HLS") && m.path.is_some())
                .and_then(|m| m.path)
        {
            path
        } else if let (Some(video_id), Some(in_key)) = (
            detail.video_id.as_deref().filter(|s| !s.is_empty()),
            detail.in_key.as_deref().filter(|s| !s.is_empty()),
        ) {
            self.resolve_neonplayer_url(video_id, in_key, preferred_height)?
        } else if detail.adult == Some(true) {
            bail!("성인 인증이 완료되지 않았거나 재생 권한이 없는 VOD입니다.");
        } else {
            bail!("재생 가능한 VOD 스트림 주소를 찾지 못했습니다.");
        };

        let ch_id = detail
            .channel
            .as_ref()
            .and_then(|c| c.channel_id.clone())
            .unwrap_or_default();
        let ch_name = detail
            .channel
            .as_ref()
            .and_then(|c| c.channel_name.clone())
            .unwrap_or_else(|| "알 수 없음".into());
        let is_following = if !ch_id.is_empty() {
            self.fetch_channel_following(&ch_id)
        } else {
            None
        };

        Ok(ResolvedVod {
            video_no: detail.video_no.unwrap_or(video_no),
            channel_id: ch_id,
            channel_name: ch_name,
            title: detail.video_title.unwrap_or_else(|| "제목 없음".into()),
            category: detail.video_category_value.unwrap_or_default(),
            read_count: detail.read_count.unwrap_or(0),
            publish_date: detail.publish_date,
            duration_secs: detail.duration.unwrap_or(0),
            stream_url,
            http_referer: Some("https://chzzk.naver.com/".to_string()),
            http_origin: Some("https://chzzk.naver.com".to_string()),
            http_cookie: None,
            is_following,
        })
    }

    /// Fetch neonplayer JSON playback manifest and extract a directly playable HLS `.m3u8` (or `.mp4`) URL.
    fn resolve_neonplayer_url(
        &self,
        video_id: &str,
        in_key: &str,
        preferred_height: Option<i64>,
    ) -> Result<String> {
        let url = format!(
            "https://apis.naver.com/neonplayer/vodplay/v2/playback/{}?key={}",
            percent_encode(video_id),
            percent_encode(in_key)
        );
        let manifest: serde_json::Value = self
            .apply_common_headers(self.agent.get(&url))
            .call()
            .with_context(|| format!("Failed to request neonplayer manifest {url}"))?
            .body_mut()
            .read_json()
            .with_context(|| format!("Failed to parse neonplayer JSON from {url}"))?;

        pick_neonplayer_stream_url(&manifest, preferred_height)
            .ok_or_else(|| anyhow!("neonplayer 매니페스트에서 재생 가능한 HLS/MP4 주소를 찾지 못했습니다."))
    }

    /// Check whether the current logged-in user follows the channel.
    pub fn fetch_channel_following(&self, channel_id: &str) -> Option<bool> {
        if !self.has_cookies() {
            return None;
        }
        let url = format!("https://api.chzzk.naver.com/service/v1/channels/{channel_id}");
        let detail: ChannelDetail = self.get_api(&url).ok()?;
        detail
            .personal_data
            .and_then(|p| p.following)
            .and_then(|f| f.following)
    }

    /// Follow or unfollow a channel (requires login cookies) and verify actual server state.
    pub fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool> {
        if !self.has_cookies() {
            bail!("팔로우하려면 로그인이 필요합니다.");
        }
        let id = parse_channel_id(channel_id)?;
        let url = format!("https://api.chzzk.naver.com/service/v1/channels/{id}/follow");

        let mut http_resp = if follow {
            self.apply_common_headers(self.agent.post(&url))
                .config()
                .http_status_as_error(false)
                .build()
                .header("Content-Type", "application/json")
                .send_empty()
                .with_context(|| format!("팔로우 요청 전송 실패: {url}"))?
        } else {
            self.apply_common_headers(self.agent.delete(&url))
                .config()
                .http_status_as_error(false)
                .build()
                .call()
                .with_context(|| format!("언팔로우 요청 전송 실패: {url}"))?
        };

        let status = http_resp.status().as_u16();
        let body_text = http_resp.body_mut().read_to_string().unwrap_or_default();
        let parsed: Option<ApiResponse<serde_json::Value>> = serde_json::from_str(&body_text).ok();

        if status == 401 || status == 403 {
            let msg = parsed
                .and_then(|p| p.message)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "로그인 세션이 만료되었거나 권한이 없습니다.".into());
            bail!("팔로우 변경 실패 (HTTP {status}): {msg} — 네이버 로그인을 다시 진행해 주세요.");
        }

        if status >= 400 {
            let msg = parsed
                .and_then(|p| p.message)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| body_text.chars().take(180).collect());
            bail!("팔로우 변경 실패 (HTTP {status}): {msg}");
        }

        if let Some(api_resp) = parsed
            && api_resp.code != 200
        {
            bail!(
                "팔로우 변경 실패 ({}): {}",
                api_resp.code,
                api_resp.message.unwrap_or_default()
            );
        }

        // Re-query channel detail personalData to confirm the change persisted on the Naver account.
        match self.fetch_channel_following(&id) {
            Some(actual) if actual == follow => Ok(actual),
            Some(actual) => bail!(
                "서버가 팔로우 요청을 수락했으나 실제 계정 상태가 일치하지 않습니다 (기대: {}, 실제: {}). 네이버 재로그인 후 다시 시도해 주세요.",
                if follow { "팔로우" } else { "언팔로우" },
                if actual { "팔로우" } else { "언팔로우" }
            ),
            None => bail!(
                "팔로우 요청 후 계정 반영 여부를 확인할 수 없습니다. 로그인 세션이 만료되었을 수 있으니 재로그인해 주세요."
            ),
        }
    }

    /// Fetch short-lived access token required for CHZZK real-time chat WebSocket.
    pub fn fetch_chat_access_token(&self, chat_channel_id: &str) -> Result<ChatAccessTokenContent> {
        let cid = percent_encode(chat_channel_id.trim());
        let url = format!(
            "https://comm-api.game.naver.com/nng_main/v1/chats/access-token?channelId={cid}&chatType=STREAMING"
        );
        self.get_api(&url)
    }

    /// Fetch channel emoji packs (`{:emoji_id:}`) for chat rendering & emoji picker.
    pub fn fetch_emoji_packs(&self, channel_id: &str) -> Result<Vec<EmojiItem>> {
        let id = parse_channel_id(channel_id)?;
        let url = format!("https://api.chzzk.naver.com/service/v1/channels/{id}/emoji-packs");
        let content: EmojiPacksContent = self.get_api(&url)?;
        let mut items = Vec::new();
        for pack in content
            .emoji_packs
            .into_iter()
            .chain(content.subscription_emoji_packs)
        {
            items.extend(pack.emojis);
        }
        Ok(items)
    }

    /// Download raw image bytes (capped at 2 MiB to prevent memory spikes).
    #[allow(dead_code)]
    pub fn fetch_image_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let mut resp = self
            .apply_common_headers(self.agent.get(url))
            .call()
            .with_context(|| format!("Failed to fetch image {url}"))?;

        let mut buf = Vec::with_capacity(32 * 1024);
        resp.body_mut()
            .as_reader()
            .take(2 * 1024 * 1024)
            .read_to_end(&mut buf)?;
        Ok(buf)
    }

    /// Resolve a channel ID or live URL into playable HLS/LL-HLS stream metadata.
    pub fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream> {
        let channel_id = parse_channel_id(input)?;
        let url = format!(
            "https://api.chzzk.naver.com/service/v2/channels/{channel_id}/live-detail"
        );
        let detail: LiveDetail = self.get_api(&url)?;

        if detail.status.as_deref() != Some("OPEN") {
            bail!("방송이 오프라인 상태입니다 (status: {:?})", detail.status);
        }

        if detail.adult == Some(true) && !self.has_cookies() {
            bail!("성인 인증 방송입니다. 상단에서 네이버 로그인 후 시청할 수 있습니다.");
        }

        let playback_raw = detail.live_playback_json.ok_or_else(|| {
            if detail.adult == Some(true) {
                anyhow!("성인 인증이 완료되지 않았거나 재생 권한이 없는 방송입니다.")
            } else {
                anyhow!("livePlaybackJson is missing")
            }
        })?;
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
            .ok_or_else(|| anyhow!("재생 가능한 HLS 스트림 주소를 찾지 못했습니다."))?;

        let channel_name = detail
            .channel
            .and_then(|c| c.channel_name)
            .unwrap_or_else(|| channel_id.clone());

        let is_following = self.fetch_channel_following(&channel_id);

        Ok(ResolvedStream {
            platform: PlatformKind::Chzzk,
            channel_id,
            channel_name,
            live_title: detail.live_title.unwrap_or_else(|| "제목 없음".into()),
            category: detail.live_category_value.unwrap_or_default(),
            concurrent_users: detail.concurrent_user_count.unwrap_or(0),
            open_date: detail.open_date,
            chat_channel_id: detail.chat_channel_id,
            hls_url: primary_hls,
            llhls_url,
            http_referer: Some("https://chzzk.naver.com/".to_string()),
            http_origin: Some("https://chzzk.naver.com".to_string()),
            http_cookie: None,
            is_following,
        })
    }
}

/// Returns true if the input looks like a chzzk video URL (`chzzk.naver.com/video/{no}`).
pub fn looks_like_video_target(input: &str) -> bool {
    let trimmed = input.trim();
    trimmed.contains("chzzk.naver.com/video/")
}

/// Extract numeric video ID from a `chzzk.naver.com/video/{no}` URL or raw digits.
pub fn parse_video_no(input: &str) -> Result<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("VOD URL or ID is empty");
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    let segments: Vec<&str> = without_query
        .trim_end_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(num) = segments
        .iter()
        .rev()
        .find_map(|s| s.parse::<u64>().ok())
    {
        return Ok(num);
    }
    bail!("유효한 치지직 VOD 번호를 찾지 못했습니다: {input}")
}

/// Returns true if the input looks like a chzzk URL or 32-char hex channel ID.
pub fn looks_like_channel_target(input: &str) -> bool {
    let trimmed = input.trim();
    !looks_like_video_target(trimmed)
        && (trimmed.contains("chzzk.naver.com")
            || (trimmed.len() == 32 && trimmed.chars().all(|c| c.is_ascii_hexdigit())))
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

impl PlatformProvider for ChzzkClient {
    fn platform(&self) -> PlatformKind {
        PlatformKind::Chzzk
    }

    fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>> {
        self.fetch_popular_lives(size)
    }

    fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>> {
        self.fetch_following_lives()
    }

    fn search_lives(&self, keyword: &str, size: usize) -> Result<Vec<LiveSummary>> {
        self.search_lives(keyword, size)
    }

    fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream> {
        self.resolve_live_stream(input)
    }

    fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool> {
        self.set_follow(channel_id, follow)
    }
}

fn pick_neonplayer_stream_url(
    manifest: &serde_json::Value,
    preferred_height: Option<i64>,
) -> Option<String> {
    let mut hls_candidates: Vec<(i64, u64, String)> = Vec::new();
    let mut mp4_candidates: Vec<(i64, u64, String)> = Vec::new();

    for period in manifest.get("period").and_then(|v| v.as_array())? {
        let Some(sets) = period.get("adaptationSet").and_then(|v| v.as_array()) else {
            continue;
        };
        for set in sets {
            let mime = set.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            let Some(reps) = set.get("representation").and_then(|v| v.as_array()) else {
                continue;
            };
            for rep in reps {
                let height = rep
                    .get("height")
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0);
                let bw = rep
                    .get("bandwidth")
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0);

                if let Some(m3u) = rep
                    .get("otherAttributes")
                    .and_then(|o| o.get("m3u").or_else(|| o.get("{urn:naver:vod:2020}m3u")))
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    hls_candidates.push((height, bw, m3u.to_string()));
                }

                if mime.contains("mp4")
                    && let Some(mp4) = rep
                        .get("baseURL")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|item| item.get("value"))
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                {
                    mp4_candidates.push((height, bw, mp4.to_string()));
                }
            }
        }
    }

    let select_best = |list: Vec<(i64, u64, String)>| -> Option<String> {
        if list.is_empty() {
            return None;
        }
        if let Some(target_h) = preferred_height
            && let Some((_, _, url)) = list
                .iter()
                .filter(|(h, _, _)| *h > 0 && *h <= target_h)
                .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        {
            return Some(url.clone());
        }
        list.into_iter()
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, _, url)| url)
    };

    // Prefer direct signed MP4 (`baseURL`) because `otherAttributes.m3u` carries `_lsu_sa_` on the
    // playlist URL only, while relative `.ts` segment lines omit it and return HTTP 400 in libmpv/ExoPlayer.
    select_best(mp4_candidates).or_else(|| select_best(hls_candidates))
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push_str("%20"),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        looks_like_channel_target, looks_like_video_target, parse_channel_id, parse_video_no,
        percent_encode, pick_neonplayer_stream_url,
    };
    use crate::platforms::chzzk::models::{
        ApiResponse, CategoriesContent, ChannelDetail, ChannelVideosContent,
        ChatAccessTokenContent, EmojiPacksContent, FollowingLivesContent, LiveDetail, LivePlayback,
        LivesContent, SearchChannelsContent, SearchLivesContent, UserStatus,
    };

    #[test]
    fn parses_raw_id_and_urls() {
        let id = "c395b33989e330bce7aca90f8abcadbf";
        assert_eq!(parse_channel_id(id).unwrap(), id);
        assert_eq!(
            parse_channel_id("https://chzzk.naver.com/live/c395b33989e330bce7aca90f8abcadbf?ref=home")
                .unwrap(),
            id
        );
        assert_eq!(
            parse_channel_id("https://chzzk.naver.com/c395b33989e330bce7aca90f8abcadbf/live")
                .unwrap(),
            id
        );
        assert!(looks_like_channel_target(id));
        assert!(looks_like_channel_target("https://chzzk.naver.com/live/abc"));
        assert!(!looks_like_channel_target("풍월량"));
        assert!(!looks_like_channel_target("https://chzzk.naver.com/video/7663733"));
        assert!(looks_like_video_target("https://chzzk.naver.com/video/7663733"));
        assert_eq!(parse_video_no("https://chzzk.naver.com/video/7663733?changeSecond=12").unwrap(), 7663733);
        assert!(parse_channel_id("   ").is_err());
    }

    #[test]
    fn picks_neonplayer_hls_and_mp4_variants() {
        let sample = serde_json::json!({
            "period": [{
                "adaptationSet": [
                    {
                        "mimeType": "video/mp4",
                        "representation": [
                            { "height": 720, "bandwidth": 3000, "baseURL": [{ "value": "https://cdn/720.mp4" }] },
                            { "height": 1080, "bandwidth": 8000, "baseURL": [{ "value": "https://cdn/1080.mp4" }] }
                        ]
                    },
                    {
                        "mimeType": "video/mp2t",
                        "representation": [
                            { "height": 720, "bandwidth": 3000, "otherAttributes": { "m3u": "https://cdn/720.m3u8" } },
                            { "height": 1080, "bandwidth": 8000, "otherAttributes": { "m3u": "https://cdn/1080.m3u8" } }
                        ]
                    }
                ]
            }]
        });
        assert_eq!(
            pick_neonplayer_stream_url(&sample, None).as_deref(),
            Some("https://cdn/1080.mp4")
        );
        assert_eq!(
            pick_neonplayer_stream_url(&sample, Some(720)).as_deref(),
            Some("https://cdn/720.mp4")
        );

        let hls_only = serde_json::json!({
            "period": [{
                "adaptationSet": [{
                    "mimeType": "video/mp2t",
                    "representation": [
                        { "height": 720, "bandwidth": 3000, "otherAttributes": { "m3u": "https://cdn/720.m3u8" } }
                    ]
                }]
            }]
        });
        assert_eq!(
            pick_neonplayer_stream_url(&hls_only, None).as_deref(),
            Some("https://cdn/720.m3u8")
        );
    }

    #[test]
    fn percent_encodes_korean_keywords() {
        assert_eq!(percent_encode("롤 내전"), "%EB%A1%A4%20%EB%82%B4%EC%A0%84");
        assert_eq!(percent_encode("League_of_Legends"), "League_of_Legends");
    }

    #[test]
    fn deserializes_real_api_shapes() {
        let lives_json = r#"{
            "code": 200,
            "content": {
                "data": [{
                    "liveId": 22788977,
                    "liveTitle": "테스트 방송",
                    "liveImageUrl": "https://example.com/image_{type}.jpg",
                    "concurrentUserCount": 1234,
                    "liveCategoryValue": "talk",
                    "adult": false,
                    "channel": { "channelId": "8803cee946a9e610a76fbdee98d98c61", "channelName": "테스터" }
                }]
            }
        }"#;
        let lives: ApiResponse<LivesContent> = serde_json::from_str(lives_json).unwrap();
        let item = &lives.content.unwrap().data[0];
        assert_eq!(
            item.thumbnail_url(360).as_deref(),
            Some("https://example.com/image_360.jpg")
        );

        let search_json = r#"{
            "code": 200,
            "content": {
                "data": [{
                    "live": { "liveTitle": "검색 방송", "concurrentUserCount": 55 },
                    "channel": { "channelId": "de928087d93e11c7954b95375a8984ff", "channelName": "스트리머" }
                }]
            }
        }"#;
        let search: ApiResponse<SearchLivesContent> = serde_json::from_str(search_json).unwrap();
        let summary = search.content.unwrap().data.into_iter().next().unwrap().into_summary().unwrap();
        assert_eq!(summary.channel.unwrap().channel_name.as_deref(), Some("스트리머"));

        let sc_json = r#"{
            "code": 200,
            "content": {
                "data": [{
                    "channel": { "channelId": "7ce8032370ac5121dcabce7bad375ced", "channelName": "풍월량", "followerCount": 259190, "openLive": true }
                }]
            }
        }"#;
        let sc: ApiResponse<SearchChannelsContent> = serde_json::from_str(sc_json).unwrap();
        assert_eq!(
            sc.content.unwrap().data[0].channel.as_ref().unwrap().follower_count,
            Some(259190)
        );

        let cats_json = r#"{
            "code": 200,
            "content": {
                "data": [{ "categoryType": "GAME", "categoryId": "Minecraft", "categoryValue": "마인크래프트", "concurrentUserCount": 24000 }]
            }
        }"#;
        let cats: ApiResponse<CategoriesContent> = serde_json::from_str(cats_json).unwrap();
        assert_eq!(cats.content.unwrap().data[0].category_id, "Minecraft");

        let detail_json = r#"{
            "code": 200,
            "content": {
                "status": "OPEN",
                "adult": false,
                "chatChannelId": "N2vizL",
                "livePlaybackJson": "{\"media\":[{\"mediaId\":\"HLS\",\"protocol\":\"HLS\",\"path\":\"https://cdn/hls.m3u8\"},{\"mediaId\":\"LLHLS\",\"protocol\":\"HLS\",\"path\":\"https://cdn/llhls.m3u8\"}]}"
            }
        }"#;
        let detail: ApiResponse<LiveDetail> = serde_json::from_str(detail_json).unwrap();
        let pb: LivePlayback = serde_json::from_str(detail.content.unwrap().live_playback_json.as_deref().unwrap()).unwrap();
        assert_eq!(pb.media.len(), 2);

        let user_json = r#"{
            "code": 200,
            "content": {
                "loggedIn": true,
                "userIdHash": "abc123",
                "nickname": "테스터"
            }
        }"#;
        let user: ApiResponse<UserStatus> = serde_json::from_str(user_json).unwrap();
        assert!(user.content.unwrap().logged_in);

        // followings/live with nested liveInfo (real Chzzk web API shape)
        let follow_nested_json = r#"{
            "code": 200,
            "content": {
                "followingList": [{
                    "channel": { "channelId": "8803cee946a9e610a76fbdee98d98c61", "channelName": "한동숙" },
                    "liveInfo": {
                        "liveTitle": "팔로우 방송 제목",
                        "concurrentUserCount": 8800,
                        "liveCategoryValue": "전략적 팀 전투",
                        "liveImageUrl": "https://example.com/live_{type}.jpg"
                    }
                }]
            }
        }"#;
        let follow: ApiResponse<FollowingLivesContent> = serde_json::from_str(follow_nested_json).unwrap();
        let summary = follow.content.unwrap().following_list.into_iter().next().unwrap().into_summary();
        assert_eq!(summary.live_title.as_deref(), Some("팔로우 방송 제목"));
        assert_eq!(summary.concurrent_user_count, Some(8800));
        assert_eq!(summary.channel.unwrap().channel_name.as_deref(), Some("한동숙"));

        // `/service/v1/channels/followings` real shape: offline rows still contain a non-null `liveInfo` object
        let all_follow_json = r#"{
            "code": 200,
            "content": {
                "followingList": [
                    {
                        "channelId": "11111111111111111111111111111111",
                        "channel": { "channelId": "11111111111111111111111111111111", "channelName": "라이브채널" },
                        "streamer": { "openLive": true },
                        "liveInfo": { "liveTitle": "켜짐", "concurrentUserCount": 500, "liveCategoryValue": "talk" }
                    },
                    {
                        "channelId": "22222222222222222222222222222222",
                        "channel": { "channelId": "22222222222222222222222222222222", "channelName": "오프채널" },
                        "streamer": { "openLive": false },
                        "liveInfo": { "liveTitle": null, "concurrentUserCount": 0, "liveCategoryValue": "" }
                    }
                ]
            }
        }"#;
        let all_follow: ApiResponse<crate::platforms::chzzk::models::ChannelsFollowingsContent> =
            serde_json::from_str(all_follow_json).unwrap();
        let items = all_follow.content.unwrap().following_list;
        assert_eq!(items[0].streamer.as_ref().and_then(|s| s.open_live), Some(true));
        assert_eq!(items[1].streamer.as_ref().and_then(|s| s.open_live), Some(false));
        assert!(items[1].live_info.is_some());

        let ch_json = r#"{
            "code": 200,
            "content": {
                "channelId": "8803cee946a9e610a76fbdee98d98c61",
                "channelDescription": "소개",
                "personalData": { "following": { "following": true } }
            }
        }"#;
        let ch: ApiResponse<ChannelDetail> = serde_json::from_str(ch_json).unwrap();
        assert_eq!(
            ch.content.unwrap().personal_data.unwrap().following.unwrap().following,
            Some(true)
        );

        let vids_json = r#"{
            "code": 200,
            "content": {
                "data": [{ "videoNo": 16692285, "videoTitle": "다시보기", "duration": 37010, "readCount": 2823 }]
            }
        }"#;
        let vids: ApiResponse<ChannelVideosContent> = serde_json::from_str(vids_json).unwrap();
        assert_eq!(vids.content.unwrap().data[0].video_no, Some(16692285));

        let token_json = r#"{
            "code": 200,
            "content": {
                "accessToken": "tok_abc",
                "extraToken": "ext_xyz",
                "realNameAuth": true
            }
        }"#;
        let tok: ApiResponse<ChatAccessTokenContent> = serde_json::from_str(token_json).unwrap();
        let tok = tok.content.unwrap();
        assert_eq!(tok.access_token, "tok_abc");
        assert_eq!(tok.extra_token.as_deref(), Some("ext_xyz"));

        let emoji_json = r#"{
            "code": 200,
            "content": {
                "emojiPacks": [{ "emojis": [{ "emojiId": "e1", "imageUrl": "https://cdn/e1.png" }] }],
                "subscriptionEmojiPacks": [{ "emojis": [{ "emojiId": "s1", "imageUrl": "https://cdn/s1.png" }] }]
            }
        }"#;
        let ep: ApiResponse<EmojiPacksContent> = serde_json::from_str(emoji_json).unwrap();
        let ep = ep.content.unwrap();
        assert_eq!(ep.emoji_packs[0].emojis[0].emoji_id, "e1");
        assert_eq!(ep.subscription_emoji_packs[0].emojis[0].emoji_id, "s1");
    }
}
