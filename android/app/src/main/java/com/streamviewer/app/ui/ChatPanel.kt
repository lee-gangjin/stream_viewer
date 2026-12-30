package com.streamviewer.app.ui

import android.content.Context
import android.os.Build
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
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.ImageLoader
import coil.compose.AsyncImage
import coil.decode.GifDecoder
import coil.decode.ImageDecoderDecoder
import coil.memory.MemoryCache
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.ChatConnState
import com.streamviewer.app.data.ChatMessage
import com.streamviewer.app.data.ChatSegment
import com.streamviewer.app.data.ChatUiState
import kotlinx.coroutines.launch

private val imageLoaderLock = Any()

@Volatile
private var cachedChatImageLoader: ImageLoader? = null

private fun getChatImageLoader(context: Context): ImageLoader {
    cachedChatImageLoader?.let { return it }
    return synchronized(imageLoaderLock) {
        cachedChatImageLoader ?: run {
            val appCtx = context.applicationContext
            ImageLoader.Builder(appCtx)
                .components {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                        add(ImageDecoderDecoder.Factory())
                    } else {
                        add(GifDecoder.Factory())
                    }
                }
                .memoryCache {
                    MemoryCache.Builder(appCtx)
                        .maxSizePercent(0.12)
                        .build()
                }
                .crossfade(false)
                .build()
                .also { cachedChatImageLoader = it }
        }
    }
}

@Composable
fun ChatPanel(
    state: ChatUiState,
    pausedForBattery: Boolean,
    onRetry: () -> Unit,
    onDismissNotice: () -> Unit,
    onHideChat: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val imageLoader = remember(context) { getChatImageLoader(context) }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    val isNearBottom by remember {
        derivedStateOf {
            val lastVisible = listState.layoutInfo.visibleItemsInfo.lastOrNull()?.index ?: -1
            val total = listState.layoutInfo.totalItemsCount
            total == 0 || lastVisible >= total - 3
        }
    }
    var userScrolledUp by remember { mutableStateOf(false) }

    LaunchedEffect(isNearBottom) {
        userScrolledUp = !isNearBottom
    }

    LaunchedEffect(state.messages.lastOrNull()?.id) {
        val lastIdx = state.messages.lastIndex
        if (lastIdx >= 0 && !userScrolledUp) {
            listState.scrollToItem(lastIdx)
        }
    }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(SvColors.BgPanel),
    ) {
        // Subtle top hairline divider
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(SvColors.BorderHairline),
        )

        // Compact header bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S1),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "채팅",
                color = SvColors.TextPrimary,
                fontSize = 13.5.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.width(SvSpacing.S2))
            ChatStatusChip(state.connState, pausedForBattery)
            Spacer(Modifier.weight(1f))
            IconButton(
                onClick = onHideChat,
                modifier = Modifier.size(32.dp),
            ) {
                Icon(
                    Icons.Rounded.VisibilityOff,
                    contentDescription = "채팅 숨기기",
                    tint = SvColors.TextMuted,
                    modifier = Modifier.size(18.dp),
                )
            }
        }

        // Pinned notice
        if (!state.noticeDismissed && !state.pinnedNotice.isNullOrBlank()) {
            var expanded by remember(state.pinnedNotice) { mutableStateOf(false) }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S1)
                    .clip(RoundedCornerShape(8.dp))
                    .background(SvColors.BgSurface)
                    .clickable { expanded = !expanded }
                    .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S2),
                verticalAlignment = Alignment.Top,
            ) {
                Icon(
                    Icons.Rounded.PushPin,
                    contentDescription = "공지",
                    tint = SvColors.Accent,
                    modifier = Modifier
                        .padding(top = 2.dp)
                        .size(14.dp),
                )
                Spacer(Modifier.width(SvSpacing.S2))
                Text(
                    text = state.pinnedNotice,
                    color = SvColors.TextPrimary,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                    maxLines = if (expanded) Int.MAX_VALUE else 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Spacer(Modifier.width(SvSpacing.S1))
                Icon(
                    Icons.Rounded.Close,
                    contentDescription = "공지 닫기",
                    tint = SvColors.TextMuted,
                    modifier = Modifier
                        .size(18.dp)
                        .clickable(onClick = onDismissNotice),
                )
            }
        }

        // Error banner near chat area
        if (!pausedForBattery && state.connState is ChatConnState.Error) {
            ErrorBanner(
                message = state.connState.message,
                onRetry = onRetry,
                modifier = Modifier.padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S1),
            )
        }

        // Main chat message area
        Box(modifier = Modifier.weight(1f).fillMaxWidth()) {
            when {
                pausedForBattery -> {
                    Box(
                        modifier = Modifier.fillMaxSize().padding(SvSpacing.S4),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "라디오 모드에서는 배터리 절약을 위해 채팅 연결을 일시 중지합니다.",
                            color = SvColors.TextMuted,
                            fontSize = 12.5.sp,
                        )
                    }
                }

                state.messages.isEmpty() && state.connState is ChatConnState.Connecting -> {
                    ChatSkeletonList()
                }

                state.messages.isEmpty() && state.connState !is ChatConnState.Error -> {
                    Box(
                        modifier = Modifier.fillMaxSize().padding(SvSpacing.S4),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = "아직 표시할 채팅이 없습니다.",
                            color = SvColors.TextMuted,
                            fontSize = 12.5.sp,
                        )
                    }
                }

                else -> {
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(horizontal = SvSpacing.S3, vertical = SvSpacing.S2),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        items(items = state.messages, key = { it.id }) { msg ->
                            ChatMessageRow(msg = msg, imageLoader = imageLoader)
                        }
                    }
                }
            }

            if (userScrolledUp && state.messages.isNotEmpty() && !pausedForBattery) {
                Row(
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .padding(bottom = SvSpacing.S3)
                        .clip(RoundedCornerShape(16.dp))
                        .background(SvColors.BgHover)
                        .border(1.dp, SvColors.Accent.copy(alpha = 0.5f), RoundedCornerShape(16.dp))
                        .clickable {
                            userScrolledUp = false
                            scope.launch { listState.scrollToItem(state.messages.lastIndex) }
                        }
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Icon(
                        Icons.Rounded.ArrowDownward,
                        contentDescription = null,
                        tint = SvColors.Accent,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = "새 메시지 보기",
                        color = SvColors.Accent,
                        fontSize = 12.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }
    }
}

@Composable
private fun ChatStatusChip(connState: ChatConnState, pausedForBattery: Boolean) {
    val (dotColor, label) = when {
        pausedForBattery -> SvColors.TextMuted to "절전 일시중지"
        connState is ChatConnState.Connected -> SvColors.Accent to "실시간"
        connState is ChatConnState.Connecting -> SvColors.TextMuted to "연결 중"
        connState is ChatConnState.Reconnecting -> Color(0xFFFACC80) to connState.reason
        connState is ChatConnState.Error -> SvColors.Danger to "오류"
        else -> SvColors.TextMuted to "대기"
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Text(
            text = label,
            color = SvColors.TextSecondary,
            fontSize = 12.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ChatMessageRow(
    msg: ChatMessage,
    imageLoader: ImageLoader,
) {
    val inlineContent = remember(msg.id, msg.badges, msg.segments) {
        val map = LinkedHashMap<String, InlineTextContent>()
        msg.badges.forEachIndexed { idx, url ->
            val key = "badge_$idx"
            map[key] = InlineTextContent(
                placeholder = Placeholder(
                    width = 15.sp,
                    height = 15.sp,
                    placeholderVerticalAlign = PlaceholderVerticalAlign.Center,
                ),
            ) {
                AsyncImage(
                    model = url,
                    contentDescription = null,
                    imageLoader = imageLoader,
                    contentScale = ContentScale.Fit,
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        msg.segments.forEach { seg ->
            if (seg is ChatSegment.Emoji) {
                val key = "emoji_${seg.id}"
                if (key !in map) {
                    map[key] = InlineTextContent(
                        placeholder = Placeholder(
                            width = 22.sp,
                            height = 22.sp,
                            placeholderVerticalAlign = PlaceholderVerticalAlign.Center,
                        ),
                    ) {
                        AsyncImage(
                            model = seg.url,
                            contentDescription = seg.id,
                            imageLoader = imageLoader,
                            contentScale = ContentScale.Fit,
                            modifier = Modifier.fillMaxSize(),
                        )
                    }
                }
            }
        }
        map
    }

    val text = remember(msg.id, msg.segments) {
        buildAnnotatedString {
            if (msg.isSystem) {
                withStyle(SpanStyle(color = SvColors.TextMuted, fontSize = 12.sp)) {
                    append(msg.rawText)
                }
                return@buildAnnotatedString
            }
            msg.badges.indices.forEach { idx ->
                appendInlineContent("badge_$idx", "[b]")
                append(" ")
            }
            withStyle(SpanStyle(color = msg.nicknameColor, fontWeight = FontWeight.SemiBold, fontSize = 13.sp)) {
                append(msg.nickname)
            }
            append("  ")
            msg.segments.forEach { seg ->
                when (seg) {
                    is ChatSegment.Text -> {
                        withStyle(SpanStyle(color = SvColors.TextPrimary, fontSize = 13.sp)) {
                            append(seg.value)
                        }
                    }
                    is ChatSegment.Emoji -> {
                        appendInlineContent("emoji_${seg.id}", "{:${seg.id}:}")
                    }
                }
            }
        }
    }

    Text(
        text = text,
        inlineContent = inlineContent,
        lineHeight = 22.sp,
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 2.dp, vertical = 1.dp),
    )
}

@Composable
private fun ChatSkeletonList() {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S2),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        listOf(0.65f, 0.85f, 0.5f, 0.78f, 0.6f, 0.9f, 0.55f).forEach { frac ->
            Box(
                modifier = Modifier
                    .fillMaxWidth(frac)
                    .height(14.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(SvColors.BgSurface),
            )
        }
    }
}
