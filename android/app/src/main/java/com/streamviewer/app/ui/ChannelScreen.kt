package com.streamviewer.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.ChannelPageData
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.VideoSummary
import com.streamviewer.app.data.VodSort
import com.streamviewer.app.data.formatUptimeShort
import com.streamviewer.app.data.formatViewers
import kotlinx.coroutines.launch

@Composable
fun ChannelScreen(
    channelId: String,
    api: ChzzkApi,
    loggedIn: Boolean,
    onBack: () -> Unit,
    onLoginClick: () -> Unit,
    onPlayLive: (String) -> Unit,
    onPlayVod: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var page by remember { mutableStateOf<ChannelPageData?>(null) }
    var videos by remember { mutableStateOf<List<VideoSummary>>(emptyList()) }
    var vodSort by remember { mutableStateOf(VodSort.LATEST) }
    var vodPage by remember { mutableStateOf(0) }
    var hasMore by remember { mutableStateOf(false) }
    var loadingMore by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var followBusy by remember { mutableStateOf(false) }
    var isFollowing by remember { mutableStateOf<Boolean?>(null) }

    fun loadChannel() {
        loading = true
        error = null
        scope.launch {
            runCatching { api.fetchChannelPage(channelId) }
                .onSuccess { data ->
                    page = data
                    videos = data.videos
                    vodSort = VodSort.LATEST
                    vodPage = 0
                    hasMore = data.videosTotalPages?.let { 1 < it } ?: (data.videos.size >= 12)
                    isFollowing = data.detail.personalData?.following?.following
                    loading = false
                }
                .onFailure {
                    error = it.message ?: "채널 정보를 불러오지 못했습니다."
                    loading = false
                }
        }
    }

    fun loadVideos(sort: VodSort, reset: Boolean) {
        if (loadingMore) return
        val nextPage = if (reset) 0 else vodPage + 1
        vodSort = sort
        loadingMore = true
        scope.launch {
            runCatching { api.fetchChannelVideos(channelId, sort, nextPage, 12) }
                .onSuccess { (list, totalPages) ->
                    vodPage = nextPage
                    videos = if (reset) list else videos + list
                    hasMore = totalPages?.let { (nextPage + 1L) < it } ?: (list.size >= 12)
                    loadingMore = false
                }
                .onFailure {
                    error = it.message
                    loadingMore = false
                }
        }
    }

    LaunchedEffect(channelId) { loadChannel() }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(SvColors.BgApp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = SvSpacing.S2, vertical = SvSpacing.S2),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onBack) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "뒤로", tint = SvColors.TextPrimary)
            }
            Text(
                text = page?.detail?.channelName ?: "채널",
                color = SvColors.TextPrimary,
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }

        error?.let {
            ErrorBanner(
                message = it,
                onRetry = { loadChannel() },
                onDismiss = { error = null },
                modifier = Modifier.padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S1),
            )
        }

        if (loading) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                CircularProgressIndicator(color = SvColors.Accent)
            }
            return
        }

        val data = page ?: return
        val detail = data.detail
        val isOpen = detail.openLive == true

        LazyColumn(
            contentPadding = PaddingValues(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
            verticalArrangement = Arrangement.spacedBy(SvSpacing.S4),
            modifier = Modifier.fillMaxSize(),
        ) {
            item {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(SvColors.BgSurface)
                        .padding(SvSpacing.S4),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        CircularAvatar(
                            url = detail.channelImageUrl,
                            fallbackName = detail.channelName ?: "?",
                            size = 60.dp,
                            ringColor = if (isOpen) SvColors.LiveRed else null,
                        )
                        Spacer(Modifier.width(SvSpacing.S3))
                        Column(modifier = Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(
                                    detail.channelName ?: "Unknown",
                                    color = SvColors.TextPrimary,
                                    fontSize = 18.sp,
                                    fontWeight = FontWeight.Bold,
                                )
                                if (detail.verifiedMark == true) {
                                    Spacer(Modifier.width(4.dp))
                                    Icon(Icons.Rounded.CheckCircle, contentDescription = "인증", tint = SvColors.Accent, modifier = Modifier.size(16.dp))
                                }
                                if (isOpen) {
                                    Spacer(Modifier.width(6.dp))
                                    PillBadge("LIVE", SvColors.LiveRed, Color.White)
                                }
                            }
                            Text(
                                "팔로워 ${formatViewers(detail.followerCount ?: 0L)}",
                                color = SvColors.TextSecondary,
                                fontSize = 12.5.sp,
                            )
                        }
                    }

                    if (!detail.channelDescription.isNullOrBlank()) {
                        Spacer(Modifier.height(SvSpacing.S2))
                        Text(
                            detail.channelDescription,
                            color = SvColors.TextMuted,
                            fontSize = 12.5.sp,
                            maxLines = 3,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    Spacer(Modifier.height(SvSpacing.S3))
                    Row(horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2)) {
                        if (isOpen) {
                            Button(
                                onClick = { onPlayLive(channelId) },
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = SvColors.Accent,
                                    contentColor = SvColors.BgApp,
                                ),
                                shape = RoundedCornerShape(8.dp),
                            ) {
                                Text("생방송 시청", fontWeight = FontWeight.Bold, fontSize = 13.sp)
                            }
                        }
                        if (loggedIn) {
                            val nowFol = isFollowing == true
                            Button(
                                onClick = {
                                    if (!followBusy) {
                                        followBusy = true
                                        scope.launch {
                                            runCatching { api.setFollow(channelId, !nowFol) }
                                                .onSuccess { isFollowing = it }
                                                .onFailure { error = it.message }
                                            followBusy = false
                                        }
                                    }
                                },
                                enabled = !followBusy,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = if (nowFol) SvColors.AccentSoft else SvColors.BgHover,
                                    contentColor = if (nowFol) SvColors.Accent else SvColors.TextPrimary,
                                ),
                                shape = RoundedCornerShape(8.dp),
                            ) {
                                Text(
                                    if (followBusy) "처리 중..." else if (nowFol) "팔로잉 ✓" else "+ 팔로우",
                                    fontSize = 13.sp,
                                )
                            }
                        } else {
                            Button(
                                onClick = onLoginClick,
                                colors = ButtonDefaults.buttonColors(
                                    containerColor = SvColors.BgHover,
                                    contentColor = SvColors.TextPrimary,
                                ),
                                shape = RoundedCornerShape(8.dp),
                            ) {
                                Text("로그인 후 팔로우", fontSize = 13.sp)
                            }
                        }
                    }
                }
            }

            data.live?.takeIf { it.status == "OPEN" }?.let { live ->
                item {
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(12.dp))
                            .background(SvColors.BgSurface)
                            .border(1.dp, SvColors.Accent.copy(alpha = 0.45f), RoundedCornerShape(12.dp))
                            .clickable { onPlayLive(channelId) }
                            .padding(SvSpacing.S3),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SvSpacing.S1)) {
                            PillBadge("LIVE", SvColors.LiveRed, Color.White)
                            Text(
                                "${formatViewers(live.concurrentUserCount ?: 0L)} 시청 중" +
                                    (formatUptimeShort(live.openDate)?.let { " · $it" } ?: ""),
                                color = SvColors.TextSecondary,
                                fontSize = 12.sp,
                            )
                        }
                        Spacer(Modifier.height(4.dp))
                        Text(
                            live.liveTitle ?: "제목 없음",
                            color = SvColors.TextPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            item {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        "동영상 (VOD)",
                        color = SvColors.TextPrimary,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.weight(1f),
                    )
                    SortChip("최신순", vodSort == VodSort.LATEST) {
                        if (vodSort != VodSort.LATEST) loadVideos(VodSort.LATEST, reset = true)
                    }
                    Spacer(Modifier.width(SvSpacing.S1))
                    SortChip("인기순", vodSort == VodSort.POPULAR) {
                        if (vodSort != VodSort.POPULAR) loadVideos(VodSort.POPULAR, reset = true)
                    }
                }
            }

            if (videos.isEmpty()) {
                item {
                    Text("등록된 동영상이 없습니다.", color = SvColors.TextMuted, fontSize = 13.sp)
                }
            } else {
                items(videos, key = { it.videoNo ?: it.hashCode() }) { vid ->
                    VodCard(video = vid, onClick = { vno -> onPlayVod(vno.toString()) })
                }
            }

            if (hasMore) {
                item {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = SvSpacing.S2),
                        contentAlignment = Alignment.Center,
                    ) {
                        Button(
                            onClick = { loadVideos(vodSort, reset = false) },
                            enabled = !loadingMore,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = SvColors.BgSurface,
                                contentColor = SvColors.TextPrimary,
                            ),
                            shape = RoundedCornerShape(8.dp),
                        ) {
                            Text(if (loadingMore) "불러오는 중..." else "더보기", fontSize = 13.sp)
                        }
                    }
                }
            }
        }
    }
}
