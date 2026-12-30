package com.streamviewer.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.LiveSummary
import com.streamviewer.app.data.VideoSummary
import com.streamviewer.app.data.formatDurationBadge
import com.streamviewer.app.data.formatUptimeShort
import com.streamviewer.app.data.formatViewers

private val GrayscaleFilter = ColorFilter.colorMatrix(ColorMatrix().apply { setToSaturation(0f) })

@Composable
fun CircularAvatar(
    url: String?,
    fallbackName: String,
    size: Dp,
    offline: Boolean = false,
    ringColor: Color? = null,
    onClick: (() -> Unit)? = null,
) {
    val baseMod = Modifier
        .size(size)
        .clip(CircleShape)
        .background(SvColors.BgSurface)
        .let { if (ringColor != null) it.border(1.5.dp, ringColor, CircleShape) else it }
        .let { if (onClick != null) it.clickable(onClick = onClick) else it }

    Box(modifier = baseMod, contentAlignment = Alignment.Center) {
        if (!url.isNullOrBlank()) {
            AsyncImage(
                model = url,
                contentDescription = fallbackName,
                contentScale = ContentScale.Crop,
                colorFilter = if (offline) GrayscaleFilter else null,
                modifier = Modifier
                    .fillMaxSize()
                    .alpha(if (offline) 0.52f else 1f),
            )
        } else {
            Text(
                text = fallbackName.firstOrNull()?.uppercase() ?: "?",
                color = if (offline) SvColors.TextMuted else SvColors.TextSecondary,
                fontSize = (size.value * 0.42f).coerceAtLeast(12f).sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
fun PillBadge(
    text: String,
    background: Color,
    foreground: Color,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(5.dp))
            .background(background)
            .padding(horizontal = 6.dp, vertical = 2.dp),
    ) {
        Text(
            text = text,
            color = foreground,
            fontSize = 12.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
        )
    }
}

@Composable
fun LiveCard(
    live: LiveSummary,
    onPlay: (String) -> Unit,
    onOpenChannel: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val ch = live.channel ?: return
    val chId = ch.channelId ?: return
    val chName = ch.channelName ?: "Unknown"
    val title = live.liveTitle ?: "제목 없음"
    val cat = live.liveCategoryValue.orEmpty()
    val viewers = live.concurrentUserCount ?: 0L
    val uptime = formatUptimeShort(live.openDate)

    Column(modifier = modifier.fillMaxWidth()) {
        // 16:9 Thumbnail -> plays live
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(10.dp))
                .background(SvColors.BgSurface)
                .clickable { onPlay(chId) },
        ) {
            AsyncImage(
                model = live.thumbnailUrl(480),
                contentDescription = title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            // Bottom scrim
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(40.dp)
                    .align(Alignment.BottomCenter)
                    .background(
                        Brush.verticalGradient(listOf(Color.Transparent, SvColors.BgOverlay)),
                    ),
            )
            Row(
                modifier = Modifier
                    .align(Alignment.TopStart)
                    .padding(SvSpacing.S2),
                horizontalArrangement = Arrangement.spacedBy(SvSpacing.S1),
            ) {
                PillBadge("LIVE", SvColors.LiveRed, Color.White)
                PillBadge(formatViewers(viewers), SvColors.BgOverlay, SvColors.TextPrimary)
                if (uptime != null) {
                    PillBadge(uptime, SvColors.BgOverlay, SvColors.TextSecondary)
                }
            }
            if (live.adult == true) {
                PillBadge(
                    "19",
                    SvColors.LiveRed.copy(alpha = 0.92f),
                    Color.White,
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(SvSpacing.S2),
                )
            }
        }

        Spacer(Modifier.height(SvSpacing.S2))

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.Top,
        ) {
            // Avatar -> Channel (VODs)
            CircularAvatar(
                url = ch.channelImageUrl,
                fallbackName = chName,
                size = 36.dp,
                onClick = { onOpenChannel(chId) },
            )
            Spacer(Modifier.width(SvSpacing.S2))
            Column(modifier = Modifier.weight(1f)) {
                // Title -> Live stream
                Text(
                    text = title,
                    color = SvColors.TextPrimary,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.clickable { onPlay(chId) },
                )
                Spacer(Modifier.height(2.dp))
                // Streamer name -> Channel (VODs)
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.clickable { onOpenChannel(chId) },
                ) {
                    Text(
                        text = chName,
                        color = SvColors.TextSecondary,
                        fontSize = 12.5.sp,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (ch.verifiedMark == true) {
                        Spacer(Modifier.width(4.dp))
                        Icon(
                            Icons.Rounded.CheckCircle,
                            contentDescription = "인증",
                            tint = SvColors.Accent,
                            modifier = Modifier.size(13.dp),
                        )
                    }
                }
                if (cat.isNotEmpty()) {
                    Text(
                        text = cat,
                        color = SvColors.Accent.copy(alpha = 0.9f),
                        fontSize = 12.sp,
                        fontWeight = FontWeight.Medium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
fun VodCard(
    video: VideoSummary,
    onClick: (Long) -> Unit,
    modifier: Modifier = Modifier,
) {
    val vno = video.videoNo ?: return
    val title = video.videoTitle ?: "제목 없음"
    val dur = formatDurationBadge(video.duration ?: 0L)
    val views = formatViewers(video.readCount ?: 0L)
    val date = video.publishDate?.substringBefore(' ').orEmpty()

    Column(
        modifier = modifier
            .fillMaxWidth()
            .clickable { onClick(vno) },
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(10.dp))
                .background(SvColors.BgSurface),
        ) {
            AsyncImage(
                model = video.thumbnailImageUrl,
                contentDescription = title,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
            if (dur.isNotEmpty()) {
                PillBadge(
                    dur,
                    SvColors.BgOverlay,
                    SvColors.TextPrimary,
                    modifier = Modifier
                        .align(Alignment.BottomEnd)
                        .padding(SvSpacing.S2),
                )
            }
        }
        Spacer(Modifier.height(SvSpacing.S2))
        Text(
            text = title,
            color = SvColors.TextPrimary,
            fontSize = 13.5.sp,
            fontWeight = FontWeight.SemiBold,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(2.dp))
        Text(
            text = if (date.isNotEmpty()) "조회 $views · $date" else "조회 $views",
            color = SvColors.TextMuted,
            fontSize = 12.sp,
            maxLines = 1,
        )
    }
}

@Composable
fun ErrorBanner(
    message: String,
    onRetry: (() -> Unit)? = null,
    onDismiss: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(8.dp))
            .background(SvColors.DangerSoft)
            .border(1.dp, SvColors.Danger.copy(alpha = 0.35f), RoundedCornerShape(8.dp))
            .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S2),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = message,
            color = SvColors.TextPrimary,
            fontSize = 12.5.sp,
            modifier = Modifier.weight(1f),
        )
        if (onRetry != null) {
            Text(
                text = "재시도",
                color = SvColors.Danger,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier
                    .clip(RoundedCornerShape(6.dp))
                    .clickable(onClick = onRetry)
                    .padding(horizontal = 8.dp, vertical = 4.dp),
            )
        }
        if (onDismiss != null) {
            IconButton(onClick = onDismiss, modifier = Modifier.size(28.dp)) {
                Icon(Icons.Rounded.Close, contentDescription = "닫기", tint = SvColors.TextMuted, modifier = Modifier.size(16.dp))
            }
        }
    }
}

@Composable
fun LiveCardSkeleton() {
    Column(modifier = Modifier.fillMaxWidth()) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(16f / 9f)
                .clip(RoundedCornerShape(10.dp))
                .background(SvColors.BgSurface),
        )
        Spacer(Modifier.height(SvSpacing.S2))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clip(CircleShape)
                    .background(SvColors.BgSurface),
            )
            Spacer(Modifier.width(SvSpacing.S2))
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(0.75f)
                        .height(14.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(SvColors.BgSurface),
                )
                Box(
                    modifier = Modifier
                        .fillMaxWidth(0.45f)
                        .height(12.dp)
                        .clip(RoundedCornerShape(4.dp))
                        .background(SvColors.BgSurface),
                )
            }
        }
    }
}

@Composable
fun SortChip(label: String, selected: Boolean, onClick: () -> Unit) {
    Box(
        modifier = Modifier
            .clip(RoundedCornerShape(8.dp))
            .background(if (selected) SvColors.AccentSoft else SvColors.BgSurface)
            .let {
                if (selected) it.border(1.dp, SvColors.Accent.copy(alpha = 0.5f), RoundedCornerShape(8.dp))
                else it
            }
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp),
    ) {
        Text(
            text = label,
            color = if (selected) SvColors.Accent else SvColors.TextSecondary,
            fontSize = 12.5.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
            maxLines = 1,
        )
    }
}
