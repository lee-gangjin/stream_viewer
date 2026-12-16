#![allow(dead_code)]

use serde::Deserialize;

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
    pub data: Vec<LiveSummary>,
    #[serde(default)]
    pub following_list: Vec<LiveSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSummary {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub live_image_url: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub live_category_value: Option<String>,
    pub adult: Option<bool>,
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
pub struct CategoriesContent {
    #[serde(default)]
    pub data: Vec<CategorySummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySummary {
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
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelDetail {
    pub channel_id: Option<String>,
    pub channel_name: Option<String>,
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
pub struct LiveDetail {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub status: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub adult: Option<bool>,
    pub chat_channel_id: Option<String>,
    pub live_category_value: Option<String>,
    pub live_playback_json: Option<String>,
    pub channel: Option<ChannelSummary>,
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

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub channel_id: String,
    pub channel_name: String,
    pub live_title: String,
    pub category: String,
    pub concurrent_users: u64,
    pub chat_channel_id: Option<String>,
    pub hls_url: String,
    pub llhls_url: Option<String>,
    pub is_following: Option<bool>,
}
