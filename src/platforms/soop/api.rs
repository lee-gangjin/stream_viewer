use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use parking_lot::RwLock;
use serde_json::Value;
use ureq::tls::{TlsConfig, TlsProvider};

use crate::platforms::chzzk::api::CHZZK_USER_AGENT;
use crate::platforms::chzzk::models::{
    CategorySummary, ChannelDetail, ChannelPageData, LiveDetail, LiveSummary, ResolvedStream,
    SoopChatConnectInfo, UserStatus, VideoSummary,
};
use crate::platforms::{PlatformKind, PlatformProvider};

use super::auth::SoopCookies;
use super::models::{
    PlayerLiveApiResponse, StreamAssignResponse, normalize_https_url, parse_broad_list_items,
    parse_categories_value, parse_station_channel_detail, soop_avatar_url, soop_thumb_url,
    val_as_string, val_as_u64,
};

pub struct SoopClient {
    agent: ureq::Agent,
    cookies: RwLock<Option<SoopCookies>>,
}

impl Default for SoopClient {
    fn default() -> Self {
        Self::new(None)
    }
}

impl SoopClient {
    pub fn new(initial_cookies: Option<&SoopCookies>) -> Self {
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
            cookies: RwLock::new(initial_cookies.cloned()),
        }
    }

    pub fn set_cookies(&self, cookies: Option<&SoopCookies>) {
        *self.cookies.write() = cookies.cloned();
    }

    pub fn has_cookies(&self) -> bool {
        self.cookies.read().is_some()
    }

    pub fn auth_ticket(&self) -> Option<String> {
        self.cookies.read().as_ref().map(|c| c.auth_ticket.clone())
    }

    pub fn cookie_header_cloned(&self) -> Option<String> {
        self.cookies
            .read()
            .as_ref()
            .map(|c| c.cookie_header().to_string())
    }

    fn apply_headers<B>(
        &self,
        mut req: ureq::RequestBuilder<B>,
        referer: &str,
        origin: &str,
    ) -> ureq::RequestBuilder<B> {
        req = req
            .header("User-Agent", CHZZK_USER_AGENT)
            .header("Referer", referer)
            .header("Origin", origin)
            .header("Accept", "application/json, text/plain, */*");
        if let Some(c) = self.cookies.read().as_ref() {
            req = req.header("Cookie", c.cookie_header());
        }
        req
    }

    pub fn fetch_user_status(&self) -> Result<UserStatus> {
        let Some(c) = self.cookies.read().clone() else {
            return Ok(UserStatus {
                logged_in: false,
                user_id_hash: None,
                nickname: None,
                profile_image_url: None,
            });
        };

        let resp: Value = self
            .apply_headers(
                self.agent
                    .get("https://myapi.sooplive.co.kr/api/user/info"),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .config()
            .http_status_as_error(false)
            .build()
            .call()
            .context("SOOP 사용자 정보 조회 실패")?
            .body_mut()
            .read_json()
            .unwrap_or(Value::Null);

        let nick = val_as_string(resp.get("user_nick"))
            .or_else(|| val_as_string(resp.get("data").and_then(|d| d.get("user_nick"))));
        let uid = val_as_string(resp.get("user_id"))
            .or_else(|| val_as_string(resp.get("data").and_then(|d| d.get("user_id"))));

        if let Some(id) = uid {
            Ok(UserStatus {
                logged_in: true,
                user_id_hash: Some(id.clone()),
                nickname: nick.or(Some(id)),
                profile_image_url: None,
            })
        } else if !c.auth_ticket.is_empty() {
            // Cookie exists; treat as active session even if profile endpoint shape differs.
            Ok(UserStatus {
                logged_in: true,
                user_id_hash: None,
                nickname: Some("SOOP 회원".into()),
                profile_image_url: None,
            })
        } else {
            Ok(UserStatus {
                logged_in: false,
                user_id_hash: None,
                nickname: None,
                profile_image_url: None,
            })
        }
    }

    pub fn fetch_popular_lives(&self, size: usize) -> Result<Vec<LiveSummary>> {
        let url = "https://live.sooplive.co.kr/api/main_broad_list_api.php?selectType=action&selectValue=all&orderType=view_cnt&pageNo=1&lang=ko_KR";
        let root: Value = self
            .apply_headers(
                self.agent.get(url),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 인기 방송 목록 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 인기 방송 목록 JSON 파싱 실패")?;

        let arr = root
            .get("broad")
            .or_else(|| root.get("data"))
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);

        Ok(parse_broad_list_items(arr).into_iter().take(size).collect())
    }

    pub fn fetch_categories(&self, size: usize) -> Result<Vec<CategorySummary>> {
        let url = format!(
            "https://sch.sooplive.co.kr/api.php?m=categoryList&nPageNo=1&nListCnt={size}"
        );
        let root: Value = self
            .apply_headers(
                self.agent.get(&url),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 카테고리 목록 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 카테고리 JSON 파싱 실패")?;
        Ok(parse_categories_value(&root, size))
    }

    pub fn fetch_category_lives(
        &self,
        category_id: &str,
        size: usize,
    ) -> Result<Vec<LiveSummary>> {
        let url = format!(
            "https://live.sooplive.co.kr/api/main_broad_list_api.php?selectType=cate&selectValue={}&orderType=view_cnt&pageNo=1&lang=ko_KR",
            percent_encode(category_id)
        );
        let root: Value = self
            .apply_headers(
                self.agent.get(&url),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 카테고리 방송 목록 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 카테고리 방송 JSON 파싱 실패")?;

        let arr = root
            .get("broad")
            .or_else(|| root.get("data"))
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        Ok(parse_broad_list_items(arr).into_iter().take(size).collect())
    }

    pub fn fetch_following_lives(&self) -> Result<Vec<LiveSummary>> {
        if !self.has_cookies() {
            bail!("SOOP 즐겨찾기 생방송을 보려면 SOOP 로그인이 필요합니다.");
        }
        let root: Value = self
            .apply_headers(
                self.agent
                    .get("https://myapi.sooplive.co.kr/api/favorite/live"),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 즐겨찾기 생방송 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 즐겨찾기 JSON 파싱 실패")?;

        let arr = root
            .get("data")
            .or_else(|| root.get("broad"))
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        Ok(parse_broad_list_items(arr))
    }

    pub fn search_lives(&self, keyword: &str, size: usize) -> Result<Vec<LiveSummary>> {
        let q = percent_encode(keyword.trim());
        let url = format!(
            "https://sch.sooplive.co.kr/api.php?m=liveSearch&v=3.0&szType=json&szOrder=view_cnt&szKeyword={q}&nPageNo=1&nListCnt={size}"
        );
        let root: Value = self
            .apply_headers(
                self.agent.get(&url),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 검색 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 검색 JSON 파싱 실패")?;

        let arr = root
            .get("REAL_BROAD")
            .or_else(|| root.get("broad"))
            .or_else(|| root.get("data").and_then(|d| d.get("live_list")))
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);
        Ok(parse_broad_list_items(arr).into_iter().take(size).collect())
    }

    pub fn search_channels(&self, keyword: &str, size: usize) -> Result<Vec<ChannelDetail>> {
        let q = percent_encode(keyword.trim());
        let url = format!(
            "https://sch.sooplive.co.kr/api.php?m=liveSearch&v=3.0&szType=json&szKeyword={q}&nPageNo=1&nListCnt={size}"
        );
        let root: Value = self
            .apply_headers(
                self.agent.get(&url),
                "https://www.sooplive.co.kr/",
                "https://www.sooplive.co.kr",
            )
            .call()
            .context("SOOP 채널 검색 실패")?
            .body_mut()
            .read_json()
            .context("SOOP 채널 검색 JSON 파싱 실패")?;

        let arr = root
            .get("BJ")
            .or_else(|| root.get("data").and_then(|d| d.get("channel_list")))
            .and_then(|v| v.as_array())
            .map(|a| a.as_slice())
            .unwrap_or(&[]);

        Ok(arr
            .iter()
            .filter_map(|item| {
                let id = val_as_string(item.get("user_id"))?;
                let nick = val_as_string(item.get("user_nick")).unwrap_or_else(|| id.clone());
                let avatar = val_as_string(item.get("profile_img"))
                    .or_else(|| val_as_string(item.get("profile_image")))
                    .map(normalize_https_url)
                    .unwrap_or_else(|| soop_avatar_url(&id));
                let fans = val_as_u64(item.get("fan_count"))
                    .or_else(|| val_as_u64(item.get("bookmark_no")));
                let is_live = item
                    .get("broad_no")
                    .and_then(|v| val_as_string(Some(v)))
                    .is_some();
                Some(ChannelDetail {
                    platform: PlatformKind::Soop,
                    channel_id: Some(id),
                    channel_name: Some(nick),
                    channel_image_url: Some(avatar),
                    verified_mark: None,
                    channel_description: None,
                    follower_count: fans,
                    open_live: Some(is_live),
                    personal_data: None,
                })
            })
            .take(size)
            .collect())
    }

    pub fn fetch_channel_page(&self, input: &str) -> Result<ChannelPageData> {
        let (bj_id, _) = parse_soop_target(input)?;
        let url = format!("https://chapi.sooplive.co.kr/api/{bj_id}/station");
        let root: Value = self
            .apply_headers(
                self.agent.get(&url),
                &format!("https://ch.sooplive.co.kr/{bj_id}"),
                "https://ch.sooplive.co.kr",
            )
            .call()
            .with_context(|| format!("SOOP 채널 정보 요청 실패: {url}"))?
            .body_mut()
            .read_json()
            .context("SOOP 채널 JSON 파싱 실패")?;

        let detail = parse_station_channel_detail(&bj_id, &root);

        let live = root.get("broad").and_then(|b| {
            let bno = val_as_string(b.get("broad_no"))?;
            let viewers = val_as_u64(b.get("current_sum_viewer"))
                .or_else(|| val_as_u64(b.get("view_cnt")))
                .unwrap_or(0);
            Some(LiveDetail {
                live_id: bno.parse::<u64>().ok(),
                live_title: val_as_string(b.get("broad_title")),
                live_image_url: Some(soop_thumb_url(&bno)),
                status: Some("OPEN".to_string()),
                concurrent_user_count: Some(viewers),
                adult: Some(val_as_u64(b.get("broad_grade")).unwrap_or(0) >= 19),
                open_date: val_as_string(b.get("broad_start")),
                chat_channel_id: Some(bno),
                live_category_value: val_as_string(b.get("category_name"))
                    .or_else(|| val_as_string(b.get("category")))
                    .or_else(|| val_as_string(b.get("cate_name"))),
                live_playback_json: None,
                channel: None,
            })
        });

        let vods_url = format!(
            "https://chapi.sooplive.co.kr/api/{bj_id}/vods/all?page=1&per_page=12&orderby=reg_date"
        );
        let videos: Vec<VideoSummary> = self
            .apply_headers(
                self.agent.get(&vods_url),
                &format!("https://ch.sooplive.co.kr/{bj_id}"),
                "https://ch.sooplive.co.kr",
            )
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<Value>().ok())
            .and_then(|v| v.get("data").and_then(|d| d.as_array()).cloned())
            .unwrap_or_default()
            .into_iter()
            .map(|v| {
                let ucc = v.get("ucc");
                let count = v.get("count");
                VideoSummary {
                    video_no: val_as_u64(v.get("title_no")).or_else(|| val_as_u64(v.get("vod_no"))),
                    video_title: val_as_string(v.get("title_name"))
                        .or_else(|| val_as_string(v.get("title"))),
                    duration: val_as_u64(ucc.and_then(|u| u.get("total_file_duration")))
                        .or_else(|| val_as_u64(v.get("total_file_duration")))
                        .map(|ms| if ms > 100_000 { ms / 1000 } else { ms }),
                    read_count: val_as_u64(count.and_then(|c| c.get("read_cnt")))
                        .or_else(|| val_as_u64(v.get("view_cnt")))
                        .or_else(|| val_as_u64(v.get("read_cnt"))),
                    publish_date: val_as_string(v.get("reg_date")),
                    thumbnail_image_url: val_as_string(ucc.and_then(|u| u.get("thumb")))
                        .or_else(|| val_as_string(v.get("thumb")))
                        .map(normalize_https_url),
                }
            })
            .collect();

        Ok(ChannelPageData {
            detail,
            live,
            videos,
        })
    }

    pub fn set_follow(&self, channel_id: &str, follow: bool) -> Result<bool> {
        if !self.has_cookies() {
            bail!("SOOP 즐겨찾기를 변경하려면 SOOP 로그인이 필요합니다.");
        }
        let (bj_id, _) = parse_soop_target(channel_id)?;
        let url = format!("https://myapi.sooplive.co.kr/api/favorite/{bj_id}");
        let mut resp = if follow {
            self.apply_headers(
                self.agent.post(&url),
                &format!("https://ch.sooplive.co.kr/{bj_id}"),
                "https://ch.sooplive.co.kr",
            )
            .config()
            .http_status_as_error(false)
            .build()
            .send_empty()
            .context("SOOP 즐겨찾기 추가 요청 실패")?
        } else {
            self.apply_headers(
                self.agent.delete(&url),
                &format!("https://ch.sooplive.co.kr/{bj_id}"),
                "https://ch.sooplive.co.kr",
            )
            .config()
            .http_status_as_error(false)
            .build()
            .call()
            .context("SOOP 즐겨찾기 해제 요청 실패")?
        };
        let status = resp.status().as_u16();
        let body = resp.body_mut().read_to_string().unwrap_or_default();
        if status >= 400 {
            bail!("SOOP 즐겨찾기 변경 실패 (HTTP {status}): {}", body.chars().take(160).collect::<String>());
        }
        Ok(follow)
    }

    pub fn resolve_live_stream(&self, input: &str) -> Result<ResolvedStream> {
        let (bj_id, maybe_bno) = parse_soop_target(input)?;
        let station_page = self.fetch_channel_page(&bj_id).ok();
        let bno = match maybe_bno {
            Some(b) => b,
            None => station_page
                .as_ref()
                .and_then(|p| p.live.as_ref())
                .and_then(|l| l.live_id.map(|id| id.to_string()))
                .ok_or_else(|| anyhow!("SOOP 방송이 오프라인 상태입니다 ({bj_id})"))?,
        };
        let station_users = station_page
            .as_ref()
            .and_then(|p| p.live.as_ref())
            .and_then(|l| l.concurrent_user_count)
            .unwrap_or(0);
        let station_cat = station_page
            .as_ref()
            .and_then(|p| p.live.as_ref())
            .and_then(|l| l.live_category_value.clone())
            .unwrap_or_default();
        let station_open_date = station_page
            .as_ref()
            .and_then(|p| p.live.as_ref())
            .and_then(|l| l.open_date.clone());
        let station_following = station_page
            .as_ref()
            .and_then(|p| p.detail.personal_data.as_ref())
            .and_then(|pd| pd.following.as_ref())
            .and_then(|f| f.following);

        let play_referer = format!("https://play.sooplive.co.kr/{bj_id}/{bno}");
        let play_origin = "https://play.sooplive.co.kr";
        let api_url = format!(
            "https://live.sooplive.co.kr/afreeca/player_live_api.php?bjid={}",
            percent_encode(&bj_id)
        );

        let body_live = format!(
            "bid={}&bno={}&type=live&player_type=html5&stream_type=common&quality=master&mode=landing&from_api=0",
            percent_encode(&bj_id),
            percent_encode(&bno)
        );
        let live_res: PlayerLiveApiResponse = self
            .apply_headers(self.agent.post(&api_url), &play_referer, play_origin)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(body_live.as_bytes())
            .context("SOOP player_live_api(live) 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP player_live_api(live) JSON 파싱 실패")?;

        let ch = live_res
            .channel
            .ok_or_else(|| anyhow!("SOOP CHANNEL 응답이 비어 있습니다."))?;

        match ch.result.unwrap_or(0) {
            1 => {}
            -6 => bail!("SOOP 19세 성인 인증이 필요한 방송입니다. SOOP 로그인 후 시청해 주세요."),
            code => bail!("SOOP 방송 정보를 가져올 수 없습니다 (RESULT={code})."),
        }

        let rmd = ch
            .rmd
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("SOOP RMD 서버 주소를 찾지 못했습니다."))?;
        let cdn = ch.cdn.as_deref().unwrap_or("gs_cdn");
        let mapped_cdn = map_cdn_return_type(cdn);

        let body_aid = format!(
            "bid={}&bno={}&type=aid&player_type=html5&stream_type=common&quality=master&mode=landing&from_api=0",
            percent_encode(&bj_id),
            percent_encode(&bno)
        );
        let aid_res: PlayerLiveApiResponse = self
            .apply_headers(self.agent.post(&api_url), &play_referer, play_origin)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(body_aid.as_bytes())
            .context("SOOP player_live_api(aid) 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP player_live_api(aid) JSON 파싱 실패")?;

        let aid = aid_res
            .channel
            .and_then(|c| c.aid)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("SOOP 재생 인증 토큰(AID)을 발급받지 못했습니다."))?;

        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let assign_url = format!(
            "{}/broad_stream_assign.html?return_type={}&use_cors=false&cors_origin_url=play.sooplive.co.kr&broad_key={}-common-master-hls&time={ts}",
            rmd.trim_end_matches('/'),
            percent_encode(mapped_cdn),
            percent_encode(&bno),
        );
        let assign_res: StreamAssignResponse = self
            .apply_headers(self.agent.get(&assign_url), &play_referer, play_origin)
            .call()
            .context("SOOP broad_stream_assign 요청 실패")?
            .body_mut()
            .read_json()
            .context("SOOP broad_stream_assign JSON 파싱 실패")?;

        let view_url = assign_res
            .view_url
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("SOOP HLS view_url이 비어 있습니다."))?;
        let sep = if view_url.contains('?') { '&' } else { '?' };
        let hls_url = format!("{view_url}{sep}aid={}", percent_encode(&aid));

        let soop_chat = match (
            ch.chdomain.as_deref().filter(|s| !s.is_empty()),
            ch.chpt.as_ref().and_then(|v| val_as_u64(Some(v))),
            ch.chatno.as_ref().and_then(|v| val_as_string(Some(v))),
        ) {
            (Some(domain), Some(port), Some(chat_no)) => Some(SoopChatConnectInfo {
                bj_id: bj_id.clone(),
                broad_no: bno.clone(),
                chat_domain: domain.to_string(),
                chat_port: port as u16,
                chat_no,
                ftk: ch.ftk.unwrap_or_default(),
            }),
            _ => None,
        };

        let ch_name = ch.bjnick.filter(|s| !s.is_empty()).unwrap_or_else(|| bj_id.clone());
        let title = ch.title.filter(|s| !s.is_empty()).unwrap_or_else(|| "제목 없음".into());

        Ok(ResolvedStream {
            platform: PlatformKind::Soop,
            channel_id: bj_id,
            channel_name: ch_name,
            live_title: title,
            category: station_cat,
            concurrent_users: station_users,
            open_date: station_open_date,
            chat_channel_id: Some(bno),
            soop_chat,
            hls_url,
            llhls_url: None,
            http_referer: Some(play_referer),
            http_origin: Some(play_origin.to_string()),
            http_cookie: self.cookie_header_cloned(),
            is_following: station_following,
        })
    }
}

impl PlatformProvider for SoopClient {
    fn platform(&self) -> PlatformKind {
        PlatformKind::Soop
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

pub fn looks_like_soop_target(input: &str) -> bool {
    let t = input.trim();
    t.contains("sooplive.co.kr")
        || t.contains("afreecatv.com")
        || t.starts_with("soop:")
}

pub fn parse_soop_target(input: &str) -> Result<(String, Option<String>)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("SOOP 채널 ID 또는 URL이 비어 있습니다.");
    }
    if let Some(rest) = trimmed.strip_prefix("soop:") {
        let id = rest.trim();
        if id.is_empty() {
            bail!("SOOP 채널 ID가 비어 있습니다.");
        }
        return Ok((id.to_string(), None));
    }
    let without_query = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    if without_query.contains("sooplive.co.kr") || without_query.contains("afreecatv.com") {
        let parts: Vec<&str> = without_query
            .trim_end_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .collect();
        // e.g. https://play.sooplive.co.kr/{bj_id}/{bno} or https://ch.sooplive.co.kr/{bj_id}
        if let Some(host_idx) = parts.iter().position(|p| p.contains('.')) {
            let tail = &parts[host_idx + 1..];
            if let Some(bj) = tail.first() {
                let bno = tail
                    .get(1)
                    .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
                    .map(|s| (*s).to_string());
                return Ok(((*bj).to_string(), bno));
            }
        }
    }
    Ok((without_query.to_string(), None))
}

fn map_cdn_return_type(cdn: &str) -> &str {
    match cdn {
        "gs_cdn" => "gs_cdn_pc_web",
        "lg_cdn" => "lg_cdn_pc_web",
        "kt_cdn" => "kt_cdn_pc_web",
        other => other,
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
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_soop_urls_and_ids() {
        assert_eq!(
            parse_soop_target("https://play.sooplive.co.kr/tester1/278901234").unwrap(),
            ("tester1".into(), Some("278901234".into()))
        );
        assert_eq!(
            parse_soop_target("https://ch.sooplive.co.kr/tester1?tab=vod").unwrap(),
            ("tester1".into(), None)
        );
        assert_eq!(
            parse_soop_target("soop:bjname").unwrap(),
            ("bjname".into(), None)
        );
        assert!(looks_like_soop_target("https://play.sooplive.co.kr/abc"));
    }

    #[test]
    fn parses_soop_broad_list_and_station() {
        let arr = vec![json!({
            "broad_no": "12345",
            "user_id": "bj01",
            "user_nick": "숲스트리머",
            "broad_title": "테스트 방송",
            "broad_thumb": "//liveimg.sooplive.com/m/12345?100",
            "total_view_cnt": "4321",
            "category_name": "게임",
            "broad_grade": "0"
        })];
        let lives = parse_broad_list_items(&arr);
        assert_eq!(lives.len(), 1);
        assert_eq!(lives[0].platform, PlatformKind::Soop);
        assert_eq!(lives[0].concurrent_user_count, Some(4321));
        assert_eq!(
            lives[0].live_image_url.as_deref(),
            Some("https://liveimg.sooplive.com/m/12345?100")
        );
        assert_eq!(lives[0].live_category_value.as_deref(), Some("게임"));
        assert_eq!(
            lives[0].channel.as_ref().unwrap().channel_name.as_deref(),
            Some("숲스트리머")
        );

        let cats_json = json!({
            "result": 1,
            "data": {
                "list": [
                    { "category_no": "00130000", "category_name": "토크/캠방", "view_cnt": 31702 }
                ]
            }
        });
        let cats = parse_categories_value(&cats_json, 10);
        assert_eq!(cats.len(), 1);
        assert_eq!(cats[0].category_id, "00130000");
        assert_eq!(cats[0].category_value, "토크/캠방");

        let st = json!({
            "profile_image": "//profile.img.sooplive.co.kr/LOGO/bj/bj01/bj01.jpg",
            "station": {
                "user_nick": "숲스트리머",
                "upd": { "fan_cnt": 758412 },
                "station_introduce": "안녕하세요"
            },
            "broad": { "broad_no": 12345 }
        });
        let detail = parse_station_channel_detail("bj01", &st);
        assert_eq!(detail.open_live, Some(true));
        assert_eq!(detail.follower_count, Some(758412));
        assert_eq!(
            detail.channel_image_url.as_deref(),
            Some("https://profile.img.sooplive.co.kr/LOGO/bj/bj01/bj01.jpg")
        );
    }
}
