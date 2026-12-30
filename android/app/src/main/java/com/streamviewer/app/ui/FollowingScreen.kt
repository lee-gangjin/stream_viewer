package com.streamviewer.app.ui

import androidx.compose.foundation.background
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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Login
import androidx.compose.material.icons.rounded.Logout
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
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
import com.streamviewer.app.data.ChannelDetail
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.LiveSummary
import com.streamviewer.app.data.UserStatus
import com.streamviewer.app.data.formatViewers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch

@Composable
fun FollowingScreen(
    api: ChzzkApi,
    userStatus: UserStatus?,
    onLoginClick: () -> Unit,
    onLogoutClick: () -> Unit,
    onPlayLive: (String) -> Unit,
    onOpenChannel: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var liveFollows by remember { mutableStateOf<List<LiveSummary>>(emptyList()) }
    var allFollows by remember { mutableStateOf<List<ChannelDetail>>(emptyList()) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    val loggedIn = userStatus?.loggedIn == true

    fun refresh() {
        if (!loggedIn) return
        loading = true
        error = null
        scope.launch {
            val livesDef = async { runCatching { api.fetchFollowingLives() } }
            val allDef = async { runCatching { api.fetchFollowingChannels(505) } }
            val livesRes = livesDef.await()
            val allRes = allDef.await()
            livesRes.onSuccess { liveFollows = it }.onFailure { error = it.message }
            allRes.onSuccess { allFollows = it }.onFailure {
                if (error == null) error = it.message
            }
            loading = false
        }
    }

    LaunchedEffect(loggedIn) {
        if (loggedIn) refresh()
    }

    val liveIds = remember(liveFollows) {
        liveFollows.mapNotNull { it.channel?.channelId }.toSet()
    }
    val offlineFollows = remember(allFollows, liveIds) {
        allFollows.filter { ch ->
            val cid = ch.channelId.orEmpty()
            cid.isNotEmpty() && cid !in liveIds
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(SvColors.BgApp),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "팔로잉",
                color = SvColors.TextPrimary,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )
            if (loggedIn) {
                Text(
                    text = userStatus?.nickname ?: "로그인됨",
                    color = SvColors.Accent,
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.padding(end = 6.dp),
                )
                IconButton(onClick = { refresh() }, modifier = Modifier.size(36.dp)) {
                    Icon(Icons.Rounded.Refresh, contentDescription = "새로고침", tint = SvColors.TextSecondary)
                }
                IconButton(onClick = onLogoutClick, modifier = Modifier.size(36.dp)) {
                    Icon(Icons.Rounded.Logout, contentDescription = "로그아웃", tint = SvColors.TextSecondary)
                }
            }
        }

        if (!loggedIn) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(SvSpacing.S4)
                    .clip(RoundedCornerShape(12.dp))
                    .background(SvColors.BgSurface)
                    .padding(SvSpacing.S4),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Text(
                    text = "팔로잉 채널의 라이브 및 오프라인 목록을 보려면\n네이버 로그인이 필요합니다.",
                    color = SvColors.TextSecondary,
                    fontSize = 13.5.sp,
                )
                Spacer(Modifier.height(SvSpacing.S3))
                Button(
                    onClick = onLoginClick,
                    colors = ButtonDefaults.buttonColors(
                        containerColor = SvColors.Accent,
                        contentColor = SvColors.BgApp,
                    ),
                    shape = RoundedCornerShape(8.dp),
                ) {
                    Icon(Icons.Rounded.Login, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("네이버 로그인", fontWeight = FontWeight.Bold, fontSize = 13.5.sp)
                }
            }
            return
        }

        error?.let {
            ErrorBanner(
                message = it,
                onRetry = { refresh() },
                onDismiss = { error = null },
                modifier = Modifier.padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
            )
        }

        LazyColumn(
            contentPadding = PaddingValues(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
            verticalArrangement = Arrangement.spacedBy(SvSpacing.S2),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (liveFollows.isNotEmpty()) {
                item {
                    Text(
                        text = "라이브 (${liveFollows.size})",
                        color = SvColors.TextSecondary,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(vertical = 4.dp),
                    )
                }
                items(liveFollows, key = { "live_${it.channel?.channelId ?: it.hashCode()}" }) { live ->
                    val ch = live.channel ?: return@items
                    val chId = ch.channelId ?: return@items
                    val chName = ch.channelName ?: "Unknown"
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .background(SvColors.BgSurface)
                            .clickable { onPlayLive(chId) }
                            .padding(SvSpacing.S2),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        // Avatar -> Channel (VODs)
                        CircularAvatar(
                            url = ch.channelImageUrl,
                            fallbackName = chName,
                            size = 40.dp,
                            ringColor = SvColors.LiveRed,
                            onClick = { onOpenChannel(chId) },
                        )
                        Spacer(Modifier.width(SvSpacing.S3))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = chName,
                                color = SvColors.TextPrimary,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = live.liveCategoryValue?.takeIf { it.isNotBlank() }
                                    ?: live.liveTitle.orEmpty(),
                                color = SvColors.Accent.copy(alpha = 0.9f),
                                fontSize = 12.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(
                                modifier = Modifier
                                    .size(7.dp)
                                    .clip(CircleShape)
                                    .background(SvColors.LiveRed),
                            )
                            Spacer(Modifier.width(4.dp))
                            Text(
                                text = formatViewers(live.concurrentUserCount ?: 0L),
                                color = SvColors.TextPrimary,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
            }

            if (offlineFollows.isNotEmpty()) {
                item {
                    Text(
                        text = "오프라인 (${offlineFollows.size})",
                        color = SvColors.TextMuted,
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.padding(top = SvSpacing.S3, bottom = 4.dp),
                    )
                }
                items(offlineFollows, key = { "off_${it.channelId ?: it.hashCode()}" }) { ch ->
                    val chId = ch.channelId ?: return@items
                    val chName = ch.channelName ?: "Unknown"
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(10.dp))
                            .clickable { onOpenChannel(chId) }
                            .padding(SvSpacing.S2),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CircularAvatar(
                            url = ch.channelImageUrl,
                            fallbackName = chName,
                            size = 38.dp,
                            offline = true,
                        )
                        Spacer(Modifier.width(SvSpacing.S3))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(
                                text = chName,
                                color = SvColors.TextSecondary,
                                fontSize = 13.5.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "오프라인 · 채널/VOD 보기",
                                color = SvColors.TextMuted,
                                fontSize = 12.sp,
                            )
                        }
                    }
                }
            }

            if (!loading && liveFollows.isEmpty() && offlineFollows.isEmpty() && error == null) {
                item {
                    Text(
                        text = "팔로잉 중인 채널이 없습니다.",
                        color = SvColors.TextMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(vertical = SvSpacing.S6),
                    )
                }
            }
        }
    }
}
