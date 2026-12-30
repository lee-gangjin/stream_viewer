package com.streamviewer.app.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.time.Duration
import java.time.LocalDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.concurrent.TimeUnit

const val CHZZK_USER_AGENT =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"

class ChzzkApi(@Volatile var cookieHeader: String? = null) {
    private val json = Json {
        ignoreUnknownKeys = true
        isLenient = true
        coerceInputValues = true
    }

    private val client = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(12, TimeUnit.SECONDS)
        .writeTimeout(10, TimeUnit.SECONDS)
        .build()

    private val wsClient: OkHttpClient by lazy {
        client.newBuilder()
            .readTimeout(0, TimeUnit.MILLISECONDS)
            .pingInterval(20, TimeUnit.SECONDS)
            .build()
    }

    fun chatWebSocketClient(): OkHttpClient = wsClient

    fun hasCookies(): Boolean = !cookieHeader.isNullOrBlank()

    private fun Request.Builder.commonHeaders(): Request.Builder = apply {
        header("User-Agent", CHZZK_USER_AGENT)
        header("Origin", "https://chzzk.naver.com")
        header("Referer", "https://chzzk.naver.com/")
        header("Accept", "application/json, text/plain, */*")
        header("Front-Client-Platform-Type", "PC")
        header("Front-Client-Product-Type", "web")
        cookieHeader?.takeIf { it.isNotBlank() }?.let { header("Cookie", it) }
    }

    private fun <T> getApi(url: String, serializer: KSerializer<T>): T {
        val req = Request.Builder().url(url).commonHeaders().get().build()
        client.newCall(req).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            if (!resp.isSuccessful) {
                error("요청 실패 (HTTP ${resp.code}): $url")
            }
            val parsed = json.decodeFromString(ApiResponse.serializer(serializer), body)
            if (parsed.code != 200) {
                error("CHZZK API 오류 (${parsed.code}): ${parsed.message.orEmpty()}")
            }
            return parsed.content ?: error("빈 응답 데이터: $url")
        }
    }

    suspend fun fetchUserStatus(): UserStatus = withContext(Dispatchers.IO) {
        getApi("https://comm-api.game.naver.com/nng_main/v1/user/getUserStatus", UserStatus.serializer())
    }

    suspend fun fetchLives(size: Int = 36, sort: LiveSort = LiveSort.POPULAR): List<LiveSummary> =
        withContext(Dispatchers.IO) {
            val url =
                "https://api.chzzk.naver.com/service/v1/lives?size=$size&sortType=${encode(sort.apiValue)}"
            getApi(url, LivesContent.serializer()).data
        }

    suspend fun fetchFollowingLives(): List<LiveSummary> = withContext(Dispatchers.IO) {
        if (!hasCookies()) error("팔로잉 목록을 보려면 네이버 로그인이 필요합니다.")
        val content = getApi(
            "https://api.chzzk.naver.com/service/v1/channels/followings/live",
            FollowingLivesContent.serializer(),
        )
        val items = content.data.ifEmpty { content.followingList }
        items.map { it.toSummary() }
    }

    /**
     * Fetch all followed channels (live + offline) matching real CHZZK web (`size=505`).
     * Live status resides in `streamer.openLive` (NOT `liveInfo != null`).
     */
    suspend fun fetchFollowingChannels(size: Int = 505): List<ChannelDetail> =
        withContext(Dispatchers.IO) {
            if (!hasCookies()) error("팔로잉 목록을 보려면 네이버 로그인이 필요합니다.")
            val url =
                "https://api.chzzk.naver.com/service/v1/channels/followings?page=0&size=$size&sortType=FOLLOW"
            val content = getApi(url, ChannelsFollowingsContent.serializer())
            content.followingList.mapNotNull { item ->
                val ch = item.channel ?: return@mapNotNull null
                ch.copy(
                    channelId = ch.channelId ?: item.channelId,
                    openLive = ch.openLive ?: item.streamer?.openLive,
                )
            }
        }

    suspend fun fetchCategories(size: Int = 14): List<CategorySummary> =
        withContext(Dispatchers.IO) {
            getApi(
                "https://api.chzzk.naver.com/service/v1/categories/live?size=$size",
                CategoriesContent.serializer(),
            ).data
        }

    suspend fun fetchCategoryLives(
        categoryType: String,
        categoryId: String,
        size: Int = 32,
        sort: LiveSort = LiveSort.POPULAR,
    ): List<LiveSummary> = withContext(Dispatchers.IO) {
        val url =
            "https://api.chzzk.naver.com/service/v2/categories/${encode(categoryType)}/${encode(categoryId)}/lives?size=$size&sortType=${encode(sort.apiValue)}"
        getApi(url, LivesContent.serializer()).data
    }

    suspend fun searchLives(keyword: String, size: Int = 24): List<LiveSummary> =
        withContext(Dispatchers.IO) {
            val url =
                "https://api.chzzk.naver.com/service/v1/search/lives?keyword=${encode(keyword.trim())}&offset=0&size=$size"
            getApi(url, SearchLivesContent.serializer()).data.mapNotNull { it.toSummary() }
        }

    suspend fun searchChannels(keyword: String, size: Int = 12): List<ChannelDetail> =
        withContext(Dispatchers.IO) {
            val url =
                "https://api.chzzk.naver.com/service/v1/search/channels?keyword=${encode(keyword.trim())}&offset=0&size=$size"
            getApi(url, SearchChannelsContent.serializer()).data.mapNotNull { it.channel }
        }

    suspend fun fetchChannelPage(channelId: String): ChannelPageData =
        withContext(Dispatchers.IO) {
            val id = parseChannelId(channelId)
            val detail = getApi(
                "https://api.chzzk.naver.com/service/v1/channels/$id",
                ChannelDetail.serializer(),
            )
            val live = if (detail.openLive == true) {
                runCatching {
                    getApi(
                        "https://api.chzzk.naver.com/service/v2/channels/$id/live-detail",
                        LiveDetail.serializer(),
                    )
                }.getOrNull()
            } else {
                null
            }
            val (videos, totalPages) = runCatching {
                fetchChannelVideosInternal(id, VodSort.LATEST, 0, 12)
            }.getOrDefault(emptyList<VideoSummary>() to null)
            ChannelPageData(detail = detail, live = live, videos = videos, videosTotalPages = totalPages)
        }

    suspend fun fetchChannelVideos(
        channelId: String,
        sort: VodSort,
        page: Int,
        size: Int = 12,
    ): Pair<List<VideoSummary>, Long?> = withContext(Dispatchers.IO) {
        fetchChannelVideosInternal(parseChannelId(channelId), sort, page, size)
    }

    private fun fetchChannelVideosInternal(
        channelId: String,
        sort: VodSort,
        page: Int,
        size: Int,
    ): Pair<List<VideoSummary>, Long?> {
        val url =
            "https://api.chzzk.naver.com/service/v1/channels/$channelId/videos?sortType=${encode(sort.apiValue)}&pagingType=PAGE&page=$page&size=$size"
        val content = getApi(url, ChannelVideosContent.serializer())
        return content.data to content.totalPages
    }

    private fun fetchChannelFollowing(channelId: String): Boolean? {
        if (!hasCookies() || channelId.isBlank()) return null
        return runCatching {
            val detail = getApi(
                "https://api.chzzk.naver.com/service/v1/channels/$channelId",
                ChannelDetail.serializer(),
            )
            detail.personalData?.following?.following
        }.getOrNull()
    }

    suspend fun setFollow(channelId: String, follow: Boolean): Boolean =
        withContext(Dispatchers.IO) {
            if (!hasCookies()) error("팔로우하려면 네이버 로그인이 필요합니다.")
            val id = parseChannelId(channelId)
            val url = "https://api.chzzk.naver.com/service/v1/channels/$id/follow"
            val builder = Request.Builder().url(url).commonHeaders()
            val req = if (follow) {
                builder.post("".toRequestBody("application/json".toMediaType())).build()
            } else {
                builder.delete().build()
            }
            client.newCall(req).execute().use { resp ->
                val body = resp.body?.string().orEmpty()
                if (resp.code == 401 || resp.code == 403) {
                    error("로그인 세션이 만료되었거나 권한이 없습니다. 다시 로그인해 주세요.")
                }
                if (!resp.isSuccessful) {
                    error("팔로우 변경 실패 (HTTP ${resp.code})")
                }
                val parsed = runCatching { json.decodeFromString<GenericAck>(body) }.getOrNull()
                if (parsed != null && parsed.code != 200) {
                    error("팔로우 변경 실패 (${parsed.code}): ${parsed.message.orEmpty()}")
                }
            }
            val actual = fetchChannelFollowing(id)
                ?: error("팔로우 변경 후 서버 상태를 확인하지 못했습니다.")
            if (actual != follow) {
                error("서버 팔로우 상태가 일치하지 않습니다. 재로그인 후 다시 시도해 주세요.")
            }
            actual
        }

    suspend fun resolveLiveStream(input: String): ResolvedMedia.Live =
        withContext(Dispatchers.IO) {
            val id = parseChannelId(input)
            val detail = getApi(
                "https://api.chzzk.naver.com/service/v2/channels/$id/live-detail",
                LiveDetail.serializer(),
            )
            if (detail.status != "OPEN") {
                error("방송이 오프라인 상태입니다.")
            }
            if (detail.adult == true && !hasCookies()) {
                error("성인 인증 방송입니다. 네이버 로그인 후 시청할 수 있습니다.")
            }
            val playbackRaw = detail.livePlaybackJson
                ?: error(
                    if (detail.adult == true) {
                        "성인 인증이 완료되지 않았거나 재생 권한이 없는 방송입니다."
                    } else {
                        "재생 정보(livePlaybackJson)가 없습니다."
                    },
                )
            val playback = json.decodeFromString<LivePlayback>(playbackRaw)
            var hlsUrl: String? = null
            var llhlsUrl: String? = null
            for (media in playback.media) {
                if (media.protocol != "HLS") continue
                when (media.mediaId) {
                    "LLHLS" -> llhlsUrl = media.path
                    "HLS" -> hlsUrl = media.path
                    else -> if (hlsUrl == null) hlsUrl = media.path
                }
            }
            val primaryHls = hlsUrl ?: llhlsUrl
                ?: error("재생 가능한 HLS 스트림 주소를 찾지 못했습니다.")

            ResolvedMedia.Live(
                channelId = id,
                channelName = detail.channel?.channelName ?: id,
                title = detail.liveTitle ?: "제목 없음",
                category = detail.liveCategoryValue.orEmpty(),
                concurrentUsers = detail.concurrentUserCount ?: 0L,
                openDate = detail.openDate,
                chatChannelId = detail.chatChannelId?.takeIf { it.isNotBlank() },
                hlsUrl = primaryHls,
                llhlsUrl = llhlsUrl,
                isFollowing = fetchChannelFollowing(id),
            )
        }

    suspend fun fetchChatAccessToken(chatChannelId: String): ChatAccessTokenContent =
        withContext(Dispatchers.IO) {
            val url =
                "https://comm-api.game.naver.com/nng_main/v1/chats/access-token?channelId=${encode(chatChannelId.trim())}&chatType=STREAMING"
            getApi(url, ChatAccessTokenContent.serializer())
        }

    suspend fun fetchEmojiPacks(channelId: String): List<EmojiItem> =
        withContext(Dispatchers.IO) {
            val id = parseChannelId(channelId)
            val content = getApi(
                "https://api.chzzk.naver.com/service/v1/channels/$id/emoji-packs",
                EmojiPacksContent.serializer(),
            )
            (content.emojiPacks + content.subscriptionEmojiPacks)
                .flatMap { it.emojis }
                .filter { it.emojiId.isNotBlank() && it.imageUrl.isNotBlank() }
        }

    suspend fun resolveVodStream(input: String, preferredHeight: Int): ResolvedMedia.Vod =
        withContext(Dispatchers.IO) {
            val videoNo = parseVideoNo(input)
            val detail = getApi(
                "https://api.chzzk.naver.com/service/v3/videos/$videoNo",
                VideoDetail.serializer(),
            )
            if (detail.adult == true && !hasCookies()) {
                error("성인 인증이 필요한 VOD입니다. 네이버 로그인 후 시청할 수 있습니다.")
            }

            val streamUrl = run {
                val rewind = detail.liveRewindPlaybackJson
                if (!rewind.isNullOrBlank()) {
                    val pb = runCatching { json.decodeFromString<LivePlayback>(rewind) }.getOrNull()
                    val hls = pb?.media?.firstOrNull { it.protocol == "HLS" && !it.path.isNullOrBlank() }?.path
                    if (hls != null) return@run hls
                }
                val vid = detail.videoId?.takeIf { it.isNotBlank() }
                val inKey = detail.inKey?.takeIf { it.isNotBlank() }
                if (vid != null && inKey != null) {
                    return@run resolveNeonplayerUrl(vid, inKey, preferredHeight)
                }
                if (detail.adult == true) {
                    error("성인 인증이 완료되지 않았거나 재생 권한이 없는 VOD입니다.")
                }
                error("재생 가능한 VOD 스트림 주소를 찾지 못했습니다.")
            }

            val chId = detail.channel?.channelId.orEmpty()
            ResolvedMedia.Vod(
                videoNo = detail.videoNo ?: videoNo,
                channelId = chId,
                channelName = detail.channel?.channelName ?: "알 수 없음",
                title = detail.videoTitle ?: "제목 없음",
                category = detail.videoCategoryValue.orEmpty(),
                readCount = detail.readCount ?: 0L,
                publishDate = detail.publishDate,
                durationSecs = detail.duration ?: 0L,
                streamUrl = streamUrl,
                isFollowing = if (chId.isNotEmpty()) fetchChannelFollowing(chId) else null,
            )
        }

    private fun resolveNeonplayerUrl(videoId: String, inKey: String, preferredHeight: Int): String {
        val url =
            "https://apis.naver.com/neonplayer/vodplay/v2/playback/${encode(videoId)}?key=${encode(inKey)}"
        val req = Request.Builder().url(url).commonHeaders().get().build()
        client.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) error("neonplayer 요청 실패 (HTTP ${resp.code})")
            val root = json.parseToJsonElement(resp.body?.string().orEmpty()).jsonObject
            return pickNeonplayerStreamUrl(root, preferredHeight)
                ?: error("neonplayer 매니페스트에서 재생 가능한 HLS/MP4 주소를 찾지 못했습니다.")
        }
    }

    private fun pickNeonplayerStreamUrl(root: JsonObject, preferredHeight: Int): String? {
        data class Candidate(val height: Int, val bw: Long, val url: String)

        val hls = mutableListOf<Candidate>()
        val mp4 = mutableListOf<Candidate>()
        val periods = root["period"] as? JsonArray ?: return null
        for (p in periods) {
            val sets = (p as? JsonObject)?.get("adaptationSet") as? JsonArray ?: continue
            for (s in sets) {
                val setObj = s as? JsonObject ?: continue
                val mime = setObj["mimeType"]?.jsonPrimitive?.contentOrNull.orEmpty()
                val reps = setObj["representation"] as? JsonArray ?: continue
                for (r in reps) {
                    val rep = r as? JsonObject ?: continue
                    val h = rep["height"]?.jsonPrimitive?.contentOrNull?.toIntOrNull() ?: 0
                    val bw = rep["bandwidth"]?.jsonPrimitive?.contentOrNull?.toLongOrNull() ?: 0L
                    val other = rep["otherAttributes"] as? JsonObject
                    val m3u = other?.get("m3u")?.jsonPrimitive?.contentOrNull
                        ?: other?.get("{urn:naver:vod:2020}m3u")?.jsonPrimitive?.contentOrNull
                    if (!m3u.isNullOrBlank()) {
                        hls.add(Candidate(h, bw, m3u))
                    }
                    if (mime.contains("mp4")) {
                        val base = (rep["baseURL"] as? JsonArray)?.firstOrNull() as? JsonObject
                        val mp4Url = base?.get("value")?.jsonPrimitive?.contentOrNull
                        if (!mp4Url.isNullOrBlank()) {
                            mp4.add(Candidate(h, bw, mp4Url))
                        }
                    }
                }
            }
        }

        fun pickBest(list: List<Candidate>): String? {
            if (list.isEmpty()) return null
            if (preferredHeight > 0) {
                val capped = list.filter { it.height in 1..preferredHeight }
                    .maxWithOrNull(compareBy<Candidate> { it.height }.thenBy { it.bw })
                if (capped != null) return capped.url
            }
            return list.maxWithOrNull(compareBy<Candidate> { it.height }.thenBy { it.bw })?.url
        }

        // Prefer direct signed MP4 (`baseURL`): `otherAttributes.m3u` carries `_lsu_sa_` only on the
        // playlist URL, while relative `.ts` segment lines omit it and return HTTP 400 in ExoPlayer.
        return pickBest(mp4) ?: pickBest(hls)
    }

    companion object {
        private fun encode(v: String): String =
            URLEncoder.encode(v, StandardCharsets.UTF_8.name()).replace("+", "%20")

        fun looksLikeVideoTarget(input: String): Boolean =
            input.trim().contains("chzzk.naver.com/video/")

        fun looksLikeChannelTarget(input: String): Boolean {
            val t = input.trim()
            return !looksLikeVideoTarget(t) && (
                t.contains("chzzk.naver.com") ||
                    (t.length == 32 && t.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' })
                )
        }

        fun parseChannelId(input: String): String {
            val trimmed = input.trim()
            require(trimmed.isNotEmpty()) { "채널 ID 또는 URL이 비어 있습니다." }
            val clean = trimmed.substringBefore('?').substringBefore('#').trimEnd('/')
            val segs = clean.split('/').filter { it.isNotEmpty() }
            return segs.asReversed().firstOrNull {
                it.length == 32 && it.all { c -> c in '0'..'9' || c in 'a'..'f' || c in 'A'..'F' }
            } ?: segs.lastOrNull() ?: clean
        }

        fun parseVideoNo(input: String): Long {
            val trimmed = input.trim()
            require(trimmed.isNotEmpty()) { "VOD URL 또는 번호가 비어 있습니다." }
            val clean = trimmed.substringBefore('?').substringBefore('#').trimEnd('/')
            return clean.split('/').filter { it.isNotEmpty() }.asReversed()
                .firstNotNullOfOrNull { it.toLongOrNull() }
                ?: error("유효한 치지직 VOD 번호를 찾지 못했습니다.")
        }
    }
}

fun formatViewers(count: Long): String =
    if (count >= 10_000L) String.format("%.1f만명", count / 10_000.0) else "${count}명"

fun formatClock(totalSecs: Long): String {
    val s = totalSecs.coerceAtLeast(0L)
    val h = s / 3600
    val m = (s % 3600) / 60
    val sec = s % 60
    return if (h > 0) String.format("%02d:%02d:%02d", h, m, sec)
    else String.format("%02d:%02d", m, sec)
}

fun formatDurationBadge(totalSecs: Long): String {
    if (totalSecs <= 0L) return ""
    val h = totalSecs / 3600
    val m = (totalSecs % 3600) / 60
    val s = totalSecs % 60
    return if (h > 0) String.format("%d:%02d:%02d", h, m, s) else String.format("%d:%02d", m, s)
}

fun formatUptimeShort(openDate: String?): String? {
    if (openDate.isNullOrBlank()) return null
    return runCatching {
        val norm = openDate.trim().replace('T', ' ').substringBefore('.').substringBefore('+').substringBefore('Z')
        val start = LocalDateTime.parse(norm, DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss"))
            .atZone(ZoneId.of("Asia/Seoul"))
            .toInstant()
        val mins = Duration.between(start, java.time.Instant.now()).toMinutes().coerceAtLeast(0)
        val h = mins / 60
        val m = mins % 60
        when {
            h > 0 -> "${h}시간 ${m}분째"
            mins > 0 -> "${mins}분째"
            else -> "방금 시작"
        }
    }.getOrNull()
}
