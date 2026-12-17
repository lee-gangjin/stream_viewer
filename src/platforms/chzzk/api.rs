use anyhow::{Context, Result, anyhow, bail};
use parking_lot::RwLock;
use serde::de::DeserializeOwned;
use std::io::Read;
use std::time::Duration;
use ureq::tls::{TlsConfig, TlsProvider};

use super::auth::NaverCookies;
use crate::platforms::{PlatformKind, PlatformProvider};
use super::models::{
    ApiResponse, CategoriesContent, CategorySummary, ChannelDetail, ChannelPageData,
    ChannelVideosContent, FollowingLivesContent, LiveDetail, LivePlayback, LiveSummary,
    LivesContent, ResolvedStream, SearchChannelsContent, SearchLivesContent, UserStatus,
    VideoSummary,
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

    fn apply_common_headers<B>(&self, mut req: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        req = req
            .header("User-Agent", CHZZK_USER_AGENT)
            .header("Referer", "https://chzzk.naver.com/");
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

    /// Fetch popular live broadcasts for home grid & sidebar.
    pub fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>> {
        let url = format!(
            "https://api.chzzk.naver.com/service/v1/lives?size={size}&sortType=POPULAR"
        );
        let content: LivesContent = self.get_api(&url)?;
        Ok(content.data)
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
    ) -> Result<Vec<LiveSummary>> {
        let cat_type = percent_encode(category_type);
        let cat_id = percent_encode(category_id);
        let url = format!(
            "https://api.chzzk.naver.com/service/v2/categories/{cat_type}/{cat_id}/lives?size={size}"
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

        let vid_url = format!(
            "https://api.chzzk.naver.com/service/v1/channels/{id}/videos?sortType=LATEST&pagingType=PAGE&page=0&size=12"
        );
        let videos: Vec<VideoSummary> = self
            .get_api::<ChannelVideosContent>(&vid_url)
            .map(|c| c.data)
            .unwrap_or_default();

        Ok(ChannelPageData {
            detail,
            live,
            videos,
        })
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

    /// Follow or unfollow a channel (requires login cookies).
    pub fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool> {
        if !self.has_cookies() {
            bail!("팔로우하려면 로그인이 필요합니다.");
        }
        let url = format!("https://api.chzzk.naver.com/service/v1/channels/{channel_id}/follow");
        let resp: ApiResponse<serde_json::Value> = if follow {
            self.apply_common_headers(self.agent.post(&url))
                .send_empty()
                .with_context(|| format!("Failed to POST {url}"))?
                .body_mut()
                .read_json()?
        } else {
            self.apply_common_headers(self.agent.delete(&url))
                .call()
                .with_context(|| format!("Failed to DELETE {url}"))?
                .body_mut()
                .read_json()?
        };

        if resp.code != 200 {
            bail!(
                "팔로우 변경 실패 ({}): {}",
                resp.code,
                resp.message.unwrap_or_default()
            );
        }
        Ok(follow)
    }

    /// Download raw image bytes (capped at 2 MiB to prevent memory spikes).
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
            channel_id,
            channel_name,
            live_title: detail.live_title.unwrap_or_else(|| "제목 없음".into()),
            category: detail.live_category_value.unwrap_or_default(),
            concurrent_users: detail.concurrent_user_count.unwrap_or(0),
            chat_channel_id: detail.chat_channel_id,
            hls_url: primary_hls,
            llhls_url,
            is_following,
        })
    }
}

/// Returns true if the input looks like a chzzk URL or 32-char hex channel ID.
pub fn looks_like_channel_target(input: &str) -> bool {
    let trimmed = input.trim();
    trimmed.contains("chzzk.naver.com")
        || (trimmed.len() == 32 && trimmed.chars().all(|c| c.is_ascii_hexdigit()))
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
    use super::{looks_like_channel_target, parse_channel_id, percent_encode};
    use crate::platforms::chzzk::models::{
        ApiResponse, CategoriesContent, ChannelDetail, ChannelVideosContent,
        FollowingLivesContent, LiveDetail, LivePlayback, LivesContent, SearchChannelsContent,
        SearchLivesContent, UserStatus,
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
        assert!(parse_channel_id("   ").is_err());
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
    }
}
