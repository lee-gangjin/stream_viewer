#![allow(dead_code)]

use serde::Deserialize;

use crate::platforms::PlatformKind;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiResponse<T> {
    pub code: i32,
    pub message: Option<String>,
    pub content: Option<T>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserStatus {
    #[serde(default)]
    pub logged_in: bool,
    pub user_id_hash: Option<String>,
    pub nickname: Option<String>,
    pub profile_image_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivesContent {
    #[serde(default)]
    pub data: Vec<LiveSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingLivesContent {
    #[serde(default)]
    pub data: Vec<FollowingLiveItem>,
    #[serde(default)]
    pub following_list: Vec<FollowingLiveItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingLiveItem {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub live_image_url: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub live_category_value: Option<String>,
    pub adult: Option<bool>,
    pub open_date: Option<String>,
    pub channel: Option<ChannelSummary>,
    pub live_info: Option<LiveInfoPayload>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveInfoPayload {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub live_image_url: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub live_category_value: Option<String>,
    pub adult: Option<bool>,
    pub open_date: Option<String>,
}

impl FollowingLiveItem {
    pub fn into_summary(self) -> LiveSummary {
        if let Some(info) = self.live_info {
            LiveSummary {
                platform: PlatformKind::Chzzk,
                stream_id: None,
                live_id: info.live_id.or(self.live_id),
                live_title: info.live_title.or(self.live_title),
                live_image_url: info.live_image_url.or(self.live_image_url),
                concurrent_user_count: info.concurrent_user_count.or(self.concurrent_user_count),
                live_category_value: info.live_category_value.or(self.live_category_value),
                adult: info.adult.or(self.adult),
                open_date: info.open_date.or(self.open_date),
                channel: self.channel,
            }
        } else {
            LiveSummary {
                platform: PlatformKind::Chzzk,
                stream_id: None,
                live_id: self.live_id,
                live_title: self.live_title,
                live_image_url: self.live_image_url,
                concurrent_user_count: self.concurrent_user_count,
                live_category_value: self.live_category_value,
                adult: self.adult,
                open_date: self.open_date,
                channel: self.channel,
            }
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSummary {
    #[serde(skip)]
    pub platform: PlatformKind,
    #[serde(skip)]
    pub stream_id: Option<String>,
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub live_image_url: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub live_category_value: Option<String>,
    pub adult: Option<bool>,
    pub open_date: Option<String>,
    pub channel: Option<ChannelSummary>,
}

impl LiveSummary {
    pub fn thumbnail_url(&self, size: u32) -> Option<String> {
        self.live_image_url
            .as_ref()
            .filter(|u| !u.is_empty())
            .map(|u| u.replace("{type}", &size.to_string()))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchLivesContent {
    #[serde(default)]
    pub data: Vec<SearchLiveItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchLiveItem {
    pub live: Option<LiveSummary>,
    pub channel: Option<ChannelSummary>,
}

impl SearchLiveItem {
    pub fn into_summary(self) -> Option<LiveSummary> {
        let mut live = self.live?;
        if live.channel.is_none() {
            live.channel = self.channel;
        }
        Some(live)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchChannelsContent {
    #[serde(default)]
    pub data: Vec<SearchChannelItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchChannelItem {
    pub channel: Option<ChannelDetail>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoriesContent {
    #[serde(default)]
    pub data: Vec<CategorySummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
    #[serde(skip)]
    pub platform: PlatformKind,
    pub category_type: String,
    pub category_id: String,
    pub category_value: String,
    pub concurrent_user_count: Option<u64>,
    pub open_live_count: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelSummary {
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    pub channel_image_url: Option<String>,
    pub verified_mark: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelDetail {
    #[serde(skip)]
    pub platform: PlatformKind,
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
    pub channel_image_url: Option<String>,
    pub verified_mark: Option<bool>,
    pub channel_description: Option<String>,
    pub follower_count: Option<u64>,
    pub open_live: Option<bool>,
    pub personal_data: Option<ChannelPersonalData>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelPersonalData {
    pub following: Option<FollowingState>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingState {
    pub following: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelsFollowingsContent {
    #[serde(default)]
    pub following_list: Vec<FollowingChannelItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingStreamerInfo {
    pub open_live: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowingChannelItem {
    pub channel_id: Option<String>,
    pub channel: Option<ChannelDetail>,
    pub streamer: Option<FollowingStreamerInfo>,
    pub live_info: Option<LiveInfoPayload>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelVideosContent {
    #[serde(default)]
    pub data: Vec<VideoSummary>,
    #[serde(default)]
    pub total_count: Option<u64>,
    #[serde(default)]
    pub total_pages: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSummary {
    pub video_no: Option<u64>,
    pub video_title: Option<String>,
    pub duration: Option<u64>,
    pub read_count: Option<u64>,
    pub publish_date: Option<String>,
    pub thumbnail_image_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChannelPageData {
    pub detail: ChannelDetail,
    pub live: Option<LiveDetail>,
    pub videos: Vec<VideoSummary>,
    pub videos_total_pages: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveDetail {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub live_image_url: Option<String>,
    pub status: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub adult: Option<bool>,
    pub open_date: Option<String>,
    pub chat_channel_id: Option<String>,
    pub live_category_value: Option<String>,
    pub live_playback_json: Option<String>,
    pub channel: Option<ChannelSummary>,
}

impl LiveDetail {
    pub fn thumbnail_url(&self, size: u32) -> Option<String> {
        self.live_image_url
            .as_ref()
            .filter(|u| !u.is_empty())
            .map(|u| u.replace("{type}", &size.to_string()))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayback {
    #[serde(default)]
    pub media: Vec<PlaybackMedia>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackMedia {
    pub media_id: Option<String>,
    pub protocol: Option<String>,
    pub path: Option<String>,
    #[serde(default)]
    pub encoding_track: Vec<EncodingTrack>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncodingTrack {
    pub encoding_track_id: Option<String>,
    pub video_height: Option<u32>,
    pub video_frame_rate: Option<String>,
    pub video_bit_rate: Option<u64>,
    pub audio_only: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoDetail {
    pub video_no: Option<u64>,
    pub video_id: Option<String>,
    pub video_title: Option<String>,
    pub in_key: Option<String>,
    pub duration: Option<u64>,
    pub read_count: Option<u64>,
    pub publish_date: Option<String>,
    pub video_category_value: Option<String>,
    pub adult: Option<bool>,
    pub vod_status: Option<String>,
    pub live_rewind_playback_json: Option<String>,
    pub channel: Option<ChannelSummary>,
}

#[derive(Debug, Clone)]
pub struct ResolvedVod {
    pub video_no: u64,
    pub channel_id: String,
    pub channel_name: String,
    pub title: String,
    pub category: String,
    pub read_count: u64,
    pub publish_date: Option<String>,
    pub duration_secs: u64,
    pub stream_url: String,
    pub http_referer: Option<String>,
    pub http_origin: Option<String>,
    pub http_cookie: Option<String>,
    pub is_following: Option<bool>,
}

#[derive(Debug, Clone)]
pub enum ResolvedMedia {
    Live(ResolvedStream),
    Vod(ResolvedVod),
}

impl ResolvedMedia {
    pub fn channel_id(&self) -> &str {
        match self {
            Self::Live(s) => &s.channel_id,
            Self::Vod(v) => &v.channel_id,
        }
    }

    pub fn channel_name(&self) -> &str {
        match self {
            Self::Live(s) => &s.channel_name,
            Self::Vod(v) => &v.channel_name,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Live(s) => &s.live_title,
            Self::Vod(v) => &v.title,
        }
    }

    pub fn category(&self) -> &str {
        match self {
            Self::Live(s) => &s.category,
            Self::Vod(v) => &v.category,
        }
    }

    pub fn is_vod(&self) -> bool {
        matches!(self, Self::Vod(_))
    }

    pub fn is_following(&self) -> Option<bool> {
        match self {
            Self::Live(s) => s.is_following,
            Self::Vod(v) => v.is_following,
        }
    }

    pub fn set_is_following(&mut self, val: Option<bool>) {
        match self {
            Self::Live(s) => s.is_following = val,
            Self::Vod(v) => v.is_following = val,
        }
    }

    pub fn web_url(&self) -> String {
        match self {
            Self::Live(s) => format!("https://chzzk.naver.com/live/{}", s.channel_id),
            Self::Vod(v) => format!("https://chzzk.naver.com/video/{}", v.video_no),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub platform: PlatformKind,
    pub channel_id: String,
    pub channel_name: String,
    pub live_title: String,
    pub category: String,
    pub concurrent_users: u64,
    pub open_date: Option<String>,
    pub chat_channel_id: Option<String>,
    pub hls_url: String,
    pub llhls_url: Option<String>,
    pub http_referer: Option<String>,
    pub http_origin: Option<String>,
    pub http_cookie: Option<String>,
    pub is_following: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatAccessTokenContent {
    pub access_token: String,
    pub extra_token: Option<String>,
    #[serde(default)]
    pub real_name_auth: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmojiItem {
    pub emoji_id: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmojiPack {
    #[serde(default)]
    pub emojis: Vec<EmojiItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmojiPacksContent {
    #[serde(default)]
    pub emoji_packs: Vec<EmojiPack>,
    #[serde(default)]
    pub subscription_emoji_packs: Vec<EmojiPack>,
}
