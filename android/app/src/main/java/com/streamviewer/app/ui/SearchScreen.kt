package com.streamviewer.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.ChannelDetail
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.LiveSummary
import com.streamviewer.app.data.Prefs
import com.streamviewer.app.data.formatViewers
import kotlinx.coroutines.async
import kotlinx.coroutines.launch

@Composable
fun SearchScreen(
    api: ChzzkApi,
    prefs: Prefs,
    onPlayLive: (String) -> Unit,
    onPlayVod: (String) -> Unit,
    onOpenChannel: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    var recents by remember { mutableStateOf(prefs.loadRecentSearches()) }
    var channels by remember { mutableStateOf<List<ChannelDetail>>(emptyList()) }
    var lives by remember { mutableStateOf<List<LiveSummary>>(emptyList()) }
    var searched by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun submit(raw: String) {
        val trimmed = raw.trim()
        if (trimmed.isEmpty()) return
        query = trimmed
        when {
            ChzzkApi.looksLikeVideoTarget(trimmed) -> onPlayVod(trimmed)
            ChzzkApi.looksLikeChannelTarget(trimmed) -> onPlayLive(trimmed)
            else -> {
                recents = prefs.addRecentSearch(trimmed)
                loading = true
                error = null
                searched = true
                scope.launch {
                    val lDef = async { runCatching { api.searchLives(trimmed, 24) } }
                    val cDef = async { runCatching { api.searchChannels(trimmed, 12) } }
                    lDef.await().onSuccess { lives = it }.onFailure { error = it.message }
                    cDef.await().onSuccess { channels = it }
                    loading = false
                }
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(SvColors.BgApp)
            .padding(horizontal = SvSpacing.S4),
    ) {
        Spacer(Modifier.height(SvSpacing.S3))
        OutlinedTextField(
            value = query,
            onValueChange = { query = it },
            singleLine = true,
            placeholder = {
                Text("채널, 라이브 검색 또는 URL 입력", color = SvColors.TextMuted, fontSize = 13.5.sp)
            },
            leadingIcon = {
                Icon(Icons.Rounded.Search, contentDescription = "검색", tint = SvColors.TextMuted)
            },
            trailingIcon = {
                if (query.isNotEmpty()) {
                    IconButton(onClick = { query = "" }) {
                        Icon(Icons.Rounded.Close, contentDescription = "지우기", tint = SvColors.TextMuted)
                    }
                }
            },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
            keyboardActions = KeyboardActions(onSearch = { submit(query) }),
            shape = RoundedCornerShape(24.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedContainerColor = SvColors.BgSurface,
                unfocusedContainerColor = SvColors.BgSurface,
                focusedBorderColor = SvColors.Accent,
                unfocusedBorderColor = Color.Transparent,
                focusedTextColor = SvColors.TextPrimary,
                unfocusedTextColor = SvColors.TextPrimary,
                cursorColor = SvColors.Accent,
            ),
            modifier = Modifier.fillMaxWidth(),
        )

        Spacer(Modifier.height(SvSpacing.S3))

        if (!searched && recents.isNotEmpty()) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "최근 검색어",
                    color = SvColors.TextSecondary,
                    fontSize = 12.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    "전체 삭제",
                    color = SvColors.TextMuted,
                    fontSize = 12.sp,
                    modifier = Modifier
                        .clickable {
                            prefs.clearRecentSearches()
                            recents = emptyList()
                        }
                        .padding(4.dp),
                )
            }
            LazyColumn {
                items(recents, key = { it }) { item ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { submit(item) }
                            .padding(vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Icons.Rounded.Search, contentDescription = null, tint = SvColors.TextMuted, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(SvSpacing.S2))
                        Text(item, color = SvColors.TextPrimary, fontSize = 13.5.sp, modifier = Modifier.weight(1f))
                        IconButton(
                            onClick = { recents = prefs.removeRecentSearch(item) },
                            modifier = Modifier.size(28.dp),
                        ) {
                            Icon(Icons.Rounded.Close, contentDescription = "삭제", tint = SvColors.TextMuted, modifier = Modifier.size(16.dp))
                        }
                    }
                }
            }
            return
        }

        error?.let {
            ErrorBanner(message = it, onRetry = { submit(query) }, onDismiss = { error = null })
            Spacer(Modifier.height(SvSpacing.S2))
        }

        LazyColumn(
            contentPadding = PaddingValues(vertical = SvSpacing.S2),
            verticalArrangement = Arrangement.spacedBy(SvSpacing.S3),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (channels.isNotEmpty()) {
                item {
                    Text("채널", color = SvColors.TextPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.height(SvSpacing.S2))
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2)) {
                        items(channels, key = { it.channelId ?: it.hashCode() }) { ch ->
                            val cid = ch.channelId ?: return@items
                            Row(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(10.dp))
                                    .background(SvColors.BgSurface)
                                    .clickable { onOpenChannel(cid) }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                CircularAvatar(
                                    url = ch.channelImageUrl,
                                    fallbackName = ch.channelName ?: "?",
                                    size = 34.dp,
                                    ringColor = if (ch.openLive == true) SvColors.LiveRed else null,
                                )
                                Spacer(Modifier.width(SvSpacing.S2))
                                Column {
                                    Text(
                                        ch.channelName ?: "Unknown",
                                        color = SvColors.TextPrimary,
                                        fontSize = 13.sp,
                                        fontWeight = FontWeight.SemiBold,
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    Text(
                                        "팔로워 ${formatViewers(ch.followerCount ?: 0L)}",
                                        color = SvColors.TextMuted,
                                        fontSize = 12.sp,
                                    )
                                }
                            }
                        }
                    }
                }
            }

            if (loading) {
                items(3) { LiveCardSkeleton() }
            } else if (lives.isNotEmpty()) {
                item {
                    Text("생방송", color = SvColors.TextPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                }
                items(lives, key = { it.channel?.channelId ?: it.hashCode() }) { live ->
                    LiveCard(live = live, onPlay = onPlayLive, onOpenChannel = onOpenChannel)
                }
            } else if (searched && channels.isEmpty() && error == null) {
                item {
                    Text("검색 결과가 없습니다.", color = SvColors.TextMuted, fontSize = 13.sp)
                }
            }
        }
    }
}
