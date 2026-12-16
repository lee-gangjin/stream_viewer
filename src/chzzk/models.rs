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
pub struct LivesContent {
    #[serde(default)]
    pub data: Vec<LiveSummary>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSummary {
    pub live_id: Option<u64>,
    pub live_title: Option<String>,
    pub concurrent_user_count: Option<u64>,
    pub live_category_value: Option<String>,
    pub adult: Option<bool>,
    pub channel: Option<ChannelSummary>,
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
}
