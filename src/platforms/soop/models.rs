#![allow(dead_code)]

use serde::Deserialize;
use serde_json::Value;

use crate::platforms::PlatformKind;
use crate::platforms::chzzk::models::{
    CategorySummary, ChannelDetail, ChannelPersonalData, ChannelSummary, FollowingState,
    LiveSummary,
};

pub fn soop_avatar_url(bj_id: &str) -> String {
    let lower = bj_id.trim().to_ascii_lowercase();
    let prefix: String = lower.chars().take(2).collect();
    if prefix.is_empty() {
        String::new()
    } else {
        format!("https://profile.img.sooplive.co.kr/LOGO/{prefix}/{lower}/{lower}.jpg")
    }
}

pub fn soop_thumb_url(broad_no: &str) -> String {
    format!("https://liveimg.sooplive.co.kr/m/{broad_no}")
}

pub fn val_as_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn val_as_u64(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().replace(',', "").parse::<u64>().ok(),
        _ => None,
    }
}

pub fn parse_broad_list_items(arr: &[Value]) -> Vec<LiveSummary> {
    arr.iter()
        .filter_map(|item| {
            let bj_id = val_as_string(item.get("user_id"))?;
            let broad_no = val_as_string(item.get("broad_no"));
            let nick = val_as_string(item.get("user_nick")).unwrap_or_else(|| bj_id.clone());
            let title = val_as_string(item.get("broad_title")).unwrap_or_else(|| "제목 없음".into());
            let thumb = val_as_string(item.get("broad_thumb"))
                .or_else(|| broad_no.as_deref().map(soop_thumb_url));
            let viewers = val_as_u64(item.get("total_view_cnt"))
                .or_else(|| val_as_u64(item.get("current_sum_viewer")))
                .or_else(|| val_as_u64(item.get("current_view_cnt")))
                .unwrap_or(0);
            let cat = val_as_string(item.get("broad_cate_name"))
                .or_else(|| val_as_string(item.get("cate_name")));
            let grade = val_as_u64(item.get("broad_grade")).unwrap_or(0);
            let adult = grade >= 19 || item.get("is_adult").and_then(|v| v.as_u64()) == Some(1);
            let avatar = val_as_string(item.get("profile_image"))
                .unwrap_or_else(|| soop_avatar_url(&bj_id));

            Some(LiveSummary {
                platform: PlatformKind::Soop,
                stream_id: broad_no.clone(),
                live_id: broad_no.as_deref().and_then(|b| b.parse::<u64>().ok()),
                live_title: Some(title),
                live_image_url: thumb,
                concurrent_user_count: Some(viewers),
                live_category_value: cat,
                adult: Some(adult),
                channel: Some(ChannelSummary {
                    channel_id: Some(bj_id),
                    channel_name: Some(nick),
                    channel_image_url: Some(avatar),
                    verified_mark: None,
                }),
            })
        })
        .collect()
}

pub fn parse_categories_value(root: &Value, limit: usize) -> Vec<CategorySummary> {
    let Some(arr) = root.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(children) = item.get("child").and_then(|c| c.as_array()) {
            for ch in children {
                if let (Some(id), Some(name)) = (
                    val_as_string(ch.get("cate_no")),
                    val_as_string(ch.get("cate_name")),
                ) {
                    out.push(CategorySummary {
                        platform: PlatformKind::Soop,
                        category_type: "SOOP".to_string(),
                        category_id: id,
                        category_value: name,
                        concurrent_user_count: val_as_u64(ch.get("total_view_cnt"))
                            .or_else(|| val_as_u64(ch.get("current_view_cnt"))),
                        open_live_count: None,
                    });
                }
                if out.len() >= limit {
                    return out;
                }
            }
        } else if let (Some(id), Some(name)) = (
            val_as_string(item.get("cate_no")),
            val_as_string(item.get("cate_name")),
        ) {
            out.push(CategorySummary {
                platform: PlatformKind::Soop,
                category_type: "SOOP".to_string(),
                category_id: id,
                category_value: name,
                concurrent_user_count: val_as_u64(item.get("total_view_cnt")),
                open_live_count: None,
            });
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

pub fn parse_station_channel_detail(bj_id: &str, root: &Value) -> ChannelDetail {
    let st = root.get("station");
    let br = root.get("broad");

    let nick = val_as_string(st.and_then(|s| s.get("user_nick")))
        .or_else(|| val_as_string(root.get("user_nick")))
        .unwrap_or_else(|| bj_id.to_string());
    let avatar = val_as_string(st.and_then(|s| s.get("profile_image")))
        .or_else(|| val_as_string(root.get("profile_image")))
        .unwrap_or_else(|| soop_avatar_url(bj_id));
    let desc = val_as_string(st.and_then(|s| s.get("station_introduce")))
        .or_else(|| val_as_string(st.and_then(|s| s.get("station_title"))));
    let fans = val_as_u64(st.and_then(|s| s.get("fan_count")))
        .or_else(|| val_as_u64(st.and_then(|s| s.get("bookmark_no"))));
    let is_live = br
        .and_then(|b| b.get("broad_no"))
        .and_then(|v| val_as_string(Some(v)))
        .is_some();
    let is_fav = root
        .get("is_favorite")
        .or_else(|| st.and_then(|s| s.get("is_favorite")))
        .and_then(|v| v.as_bool());

    ChannelDetail {
        platform: PlatformKind::Soop,
        channel_id: Some(bj_id.to_string()),
        channel_name: Some(nick),
        channel_image_url: Some(avatar),
        verified_mark: None,
        channel_description: desc,
        follower_count: fans,
        open_live: Some(is_live),
        personal_data: is_fav.map(|f| ChannelPersonalData {
            following: Some(FollowingState { following: Some(f) }),
        }),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerLiveApiResponse {
    #[serde(rename = "CHANNEL")]
    pub channel: Option<PlayerChannelPayload>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlayerChannelPayload {
    #[serde(rename = "RESULT")]
    pub result: Option<i64>,
    #[serde(rename = "BNO")]
    pub bno: Option<Value>,
    #[serde(rename = "BJID")]
    pub bjid: Option<String>,
    #[serde(rename = "BJNICK")]
    pub bjnick: Option<String>,
    #[serde(rename = "TITLE")]
    pub title: Option<String>,
    #[serde(rename = "CATE")]
    pub cate: Option<Value>,
    #[serde(rename = "CDN")]
    pub cdn: Option<String>,
    #[serde(rename = "RMD")]
    pub rmd: Option<String>,
    #[serde(rename = "AID")]
    pub aid: Option<String>,
    #[serde(rename = "CHDOMAIN")]
    pub chdomain: Option<String>,
    #[serde(rename = "CHPT")]
    pub chpt: Option<Value>,
    #[serde(rename = "CHATNO")]
    pub chatno: Option<Value>,
    #[serde(rename = "FTK")]
    pub ftk: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StreamAssignResponse {
    pub view_url: Option<String>,
}
