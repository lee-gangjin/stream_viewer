package com.streamviewer.app.ui

import android.app.Activity
import android.content.Intent
import android.content.pm.ActivityInfo
import android.os.Build
import android.util.Rational
import android.view.WindowManager
import androidx.annotation.OptIn
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.Forward10
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.FullscreenExit
import androidx.compose.material.icons.rounded.Headphones
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PictureInPictureAlt
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Replay10
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.trackselection.DefaultTrackSelector
import androidx.media3.ui.PlayerView
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.CHZZK_USER_AGENT
import com.streamviewer.app.data.ChatUiState
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.ChzzkChatSession
import com.streamviewer.app.data.Prefs
import com.streamviewer.app.data.ResolvedMedia
import com.streamviewer.app.data.formatClock
import com.streamviewer.app.data.formatUptimeShort
import com.streamviewer.app.data.formatViewers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

sealed interface PlayerTarget {
    data class Live(val channelId: String) : PlayerTarget
    data class Vod(val videoNoOrUrl: String) : PlayerTarget
}

private val QualityOptions = listOf(0 to "자동", 1080 to "1080p", 720 to "720p", 480 to "480p", 360 to "360p")
private val SpeedOptions = listOf(0.5f, 0.75f, 1.0f, 1.25f, 1.5f, 2.0f)

@OptIn(UnstableApi::class)
@kotlin.OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun PlayerScreen(
    target: PlayerTarget,
    api: ChzzkApi,
    prefs: Prefs,
    loggedIn: Boolean,
    isInPip: Boolean,
    onBack: () -> Unit,
    onOpenChannel: (String) -> Unit,
) {
    val context = LocalContext.current
    val activity = context as? Activity
    val lifecycleOwner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()

    var media by remember { mutableStateOf<ResolvedMedia?>(null) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var followBusy by remember { mutableStateOf(false) }

    var isPlaying by remember { mutableStateOf(true) }
    var isBuffering by remember { mutableStateOf(true) }
    var posMs by remember { mutableLongStateOf(0L) }
    var durMs by remember { mutableLongStateOf(0L) }
    var seekDragFrac by remember { mutableStateOf<Float?>(null) }

    var preferredHeight by remember { mutableStateOf(prefs.preferredHeight) }
    var useLlhls by remember { mutableStateOf(prefs.useLlhls) }
    var showChat by remember { mutableStateOf(prefs.showChat) }
    var audioOnly by remember { mutableStateOf(false) }
    var speed by remember { mutableFloatStateOf(1.0f) }
    var isFullscreen by remember { mutableStateOf(false) }
    var isForeground by remember {
        mutableStateOf(lifecycleOwner.lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED))
    }
    var showControls by remember { mutableStateOf(true) }
    var showSettings by remember { mutableStateOf(false) }

    val trackSelector = remember {
        DefaultTrackSelector(context).apply {
            if (preferredHeight > 0) {
                setParameters(buildUponParameters().setMaxVideoSize(Int.MAX_VALUE, preferredHeight))
            }
        }
    }

    val httpFactory = remember {
        DefaultHttpDataSource.Factory()
            .setUserAgent(CHZZK_USER_AGENT)
            .setDefaultRequestProperties(
                mapOf(
                    "Origin" to "https://chzzk.naver.com",
                    "Referer" to "https://chzzk.naver.com/",
                ),
            )
            .setAllowCrossProtocolRedirects(true)
    }

    val exoPlayer = remember {
        ExoPlayer.Builder(context)
            .setTrackSelector(trackSelector)
            .setMediaSourceFactory(DefaultMediaSourceFactory(httpFactory))
            .build()
            .apply {
                playWhenReady = true
            }
    }

    // Apply quality & audio-only track preferences
    LaunchedEffect(preferredHeight, audioOnly) {
        val params = trackSelector.buildUponParameters()
            .setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, audioOnly)
        if (preferredHeight > 0) {
            params.setMaxVideoSize(Int.MAX_VALUE, preferredHeight)
        } else {
            params.clearVideoSizeConstraints()
        }
        trackSelector.setParameters(params)
    }

    LaunchedEffect(speed) {
        exoPlayer.setPlaybackSpeed(speed)
    }

    // Keep screen on only while actively watching video (saves battery when paused / radio mode)
    DisposableEffect(isPlaying, audioOnly) {
        val window = activity?.window
        if (isPlaying && !audioOnly) {
            window?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
        onDispose { window?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }

    // Fullscreen system bar & orientation handling
    DisposableEffect(isFullscreen) {
        if (activity != null) {
            val ctrl = WindowCompat.getInsetsController(activity.window, activity.window.decorView)
            if (isFullscreen) {
                activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                ctrl.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                ctrl.hide(WindowInsetsCompat.Type.systemBars())
            } else {
                activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                ctrl.show(WindowInsetsCompat.Type.systemBars())
            }
        }
        onDispose {
            if (activity != null) {
                activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
                WindowCompat.getInsetsController(activity.window, activity.window.decorView)
                    .show(WindowInsetsCompat.Type.systemBars())
            }
        }
    }

    // Player listener & lifecycle-aware release
    DisposableEffect(exoPlayer, lifecycleOwner) {
        val listener = object : Player.Listener {
            override fun onIsPlayingChanged(playing: Boolean) {
                isPlaying = playing
            }

            override fun onPlaybackStateChanged(state: Int) {
                isBuffering = state == Player.STATE_BUFFERING
            }

            override fun onPlayerError(err: PlaybackException) {
                error = "재생 오류: ${err.localizedMessage ?: err.errorCodeName}"
            }
        }
        exoPlayer.addListener(listener)

        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_START -> isForeground = true
                Lifecycle.Event.ON_STOP -> {
                    isForeground = false
                    if (!audioOnly && activity?.isInPictureInPictureMode != true) {
                        exoPlayer.pause()
                    }
                }
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)

        onDispose {
            lifecycleOwner.lifecycle.removeObserver(observer)
            exoPlayer.removeListener(listener)
            exoPlayer.release()
        }
    }

    // Resolve stream URL
    fun loadMedia(forceLlhls: Boolean = useLlhls) {
        loading = true
        error = null
        scope.launch {
            runCatching {
                when (target) {
                    is PlayerTarget.Live -> api.resolveLiveStream(target.channelId)
                    is PlayerTarget.Vod -> api.resolveVodStream(target.videoNoOrUrl, preferredHeight)
                }
            }.onSuccess { resolved ->
                media = resolved
                val url = when (resolved) {
                    is ResolvedMedia.Live -> if (forceLlhls) resolved.llhlsUrl ?: resolved.hlsUrl else resolved.hlsUrl
                    is ResolvedMedia.Vod -> resolved.streamUrl
                }
                exoPlayer.setMediaItem(MediaItem.fromUri(url))
                exoPlayer.prepare()
                exoPlayer.playWhenReady = true
                loading = false
            }.onFailure {
                error = it.message ?: "방송/VOD 정보를 불러오지 못했습니다."
                loading = false
            }
        }
    }

    LaunchedEffect(target) { loadMedia() }

    // Poll VOD progress only while playing (battery friendly)
    LaunchedEffect(isPlaying, media) {
        while (isPlaying) {
            posMs = exoPlayer.currentPosition.coerceAtLeast(0L)
            durMs = exoPlayer.duration.takeIf { it > 0L } ?: 0L
            delay(500L)
        }
    }

    // Auto-hide controls after 3s
    LaunchedEffect(showControls, isPlaying, showSettings) {
        if (showControls && isPlaying && !showSettings && seekDragFrac == null) {
            delay(3000L)
            showControls = false
        }
    }

    val isVod = media?.isVod == true
    val liveMedia = media as? ResolvedMedia.Live
    val chatChannelId = liveMedia?.chatChannelId
    val chatSession = remember(liveMedia?.channelId, chatChannelId) {
        if (liveMedia != null && !chatChannelId.isNullOrBlank()) {
            ChzzkChatSession(
                api = api,
                channelId = liveMedia.channelId,
                chatChannelId = chatChannelId,
                scope = scope,
            )
        } else {
            null
        }
    }
    val emptyChatState = remember { MutableStateFlow(ChatUiState()) }
    val chatState by (chatSession?.state ?: emptyChatState).collectAsState()
    val shouldConnectChat = chatSession != null && showChat && isForeground && !isFullscreen && !isInPip && !audioOnly

    DisposableEffect(chatSession, shouldConnectChat) {
        if (shouldConnectChat) {
            chatSession?.start()
        } else {
            chatSession?.stop()
        }
        onDispose { chatSession?.stop() }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(SvColors.BgApp),
    ) {
        // Video container
        Box(
            modifier = (if (isFullscreen || isInPip) Modifier.fillMaxSize() else Modifier.fillMaxWidth().aspectRatio(16f / 9f))
                .background(Color.Black)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                ) {
                    if (!isInPip) showControls = !showControls
                },
        ) {
            if (!audioOnly) {
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        PlayerView(ctx).apply {
                            player = exoPlayer
                            useController = false
                        }
                    },
                    update = { it.player = exoPlayer },
                )
            } else {
                Column(
                    modifier = Modifier.align(Alignment.Center),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Icon(Icons.Rounded.Headphones, contentDescription = null, tint = SvColors.Accent, modifier = Modifier.size(38.dp))
                    Spacer(Modifier.height(6.dp))
                    Text("라디오 모드 (오디오 전용)", color = SvColors.Accent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
                }
            }

            if (loading || (isBuffering && error == null)) {
                CircularProgressIndicator(
                    color = SvColors.Accent,
                    modifier = Modifier.align(Alignment.Center).size(36.dp),
                )
            }

            if (!isInPip && error != null) {
                ErrorBanner(
                    message = error.orEmpty(),
                    onRetry = { loadMedia() },
                    onDismiss = { error = null },
                    modifier = Modifier
                        .align(Alignment.Center)
                        .padding(SvSpacing.S4),
                )
            }

            // Live red badge top-right when controls are hidden
            if (!isInPip && !showControls && !isVod && media != null && error == null) {
                PillBadge(
                    "LIVE",
                    SvColors.LiveRed,
                    Color.White,
                    modifier = Modifier
                        .align(Alignment.TopEnd)
                        .padding(SvSpacing.S3),
                )
            }

            // Overlay controls
            androidx.compose.animation.AnimatedVisibility(
                visible = !isInPip && showControls,
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier.fillMaxSize(),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(
                            Brush.verticalGradient(
                                listOf(SvColors.BgOverlay.copy(alpha = 0.72f), Color.Transparent, SvColors.BgOverlay.copy(alpha = 0.85f)),
                            ),
                        ),
                ) {
                    // Top overlay bar
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.TopCenter)
                            .padding(horizontal = 4.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = { if (isFullscreen) isFullscreen = false else onBack() }) {
                            Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "뒤로", tint = Color.White)
                        }
                        if (isFullscreen) {
                            Text(
                                media?.title.orEmpty(),
                                color = Color.White,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                        } else {
                            Spacer(Modifier.weight(1f))
                        }
                        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && activity != null) {
                            IconButton(
                                onClick = {
                                    activity.enterPictureInPictureMode(
                                        android.app.PictureInPictureParams.Builder()
                                            .setAspectRatio(Rational(16, 9))
                                            .build(),
                                    )
                                },
                            ) {
                                Icon(Icons.Rounded.PictureInPictureAlt, contentDescription = "PiP", tint = Color.White)
                            }
                        }
                    }

                    // Center Play/Pause + VOD ±10s
                    Row(
                        modifier = Modifier.align(Alignment.Center),
                        horizontalArrangement = Arrangement.spacedBy(SvSpacing.S4),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (isVod) {
                            IconButton(onClick = { exoPlayer.seekTo((exoPlayer.currentPosition - 10_000L).coerceAtLeast(0L)) }) {
                                Icon(Icons.Rounded.Replay10, contentDescription = "10초 뒤로", tint = Color.White, modifier = Modifier.size(34.dp))
                            }
                        }
                        IconButton(
                            onClick = { if (exoPlayer.isPlaying) exoPlayer.pause() else exoPlayer.play() },
                            modifier = Modifier.size(56.dp),
                        ) {
                            Icon(
                                if (isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                contentDescription = if (isPlaying) "일시정지" else "재생",
                                tint = Color.White,
                                modifier = Modifier.size(44.dp),
                            )
                        }
                        if (isVod) {
                            IconButton(onClick = { exoPlayer.seekTo(exoPlayer.currentPosition + 10_000L) }) {
                                Icon(Icons.Rounded.Forward10, contentDescription = "10초 앞으로", tint = Color.White, modifier = Modifier.size(34.dp))
                            }
                        }
                    }

                    // Bottom bar: neon green seekbar + controls
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .align(Alignment.BottomCenter)
                            .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S1),
                    ) {
                        if (isVod && durMs > 0L) {
                            val currentFrac = seekDragFrac ?: (posMs.toFloat() / durMs.toFloat()).coerceIn(0f, 1f)
                            Slider(
                                value = currentFrac,
                                onValueChange = { seekDragFrac = it },
                                onValueChangeFinished = {
                                    seekDragFrac?.let { f -> exoPlayer.seekTo((f * durMs).toLong()) }
                                    seekDragFrac = null
                                },
                                colors = SliderDefaults.colors(
                                    thumbColor = SvColors.Accent,
                                    activeTrackColor = SvColors.Accent,
                                    inactiveTrackColor = Color.White.copy(alpha = 0.28f),
                                ),
                                modifier = Modifier.fillMaxWidth().height(20.dp),
                            )
                        } else {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(3.dp)
                                    .background(SvColors.Accent),
                            )
                        }

                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            if (isVod) {
                                val shownMs = seekDragFrac?.let { (it * durMs).toLong() } ?: posMs
                                Text(
                                    "${formatClock(shownMs / 1000)} / ${formatClock(durMs / 1000)}",
                                    color = SvColors.TextPrimary,
                                    fontSize = 12.sp,
                                )
                            } else {
                                Text(
                                    "● 실시간",
                                    color = SvColors.Accent,
                                    fontSize = 12.sp,
                                    fontWeight = FontWeight.Bold,
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(6.dp))
                                        .clickable { exoPlayer.seekToDefaultPosition(); exoPlayer.play() }
                                        .padding(horizontal = 6.dp, vertical = 4.dp),
                                )
                            }
                            Spacer(Modifier.weight(1f))
                            IconButton(onClick = { showSettings = true }, modifier = Modifier.size(34.dp)) {
                                Icon(Icons.Rounded.Settings, contentDescription = "설정", tint = Color.White)
                            }
                            IconButton(onClick = { isFullscreen = !isFullscreen }, modifier = Modifier.size(34.dp)) {
                                Icon(
                                    if (isFullscreen) Icons.Rounded.FullscreenExit else Icons.Rounded.Fullscreen,
                                    contentDescription = "전체화면",
                                    tint = Color.White,
                                )
                            }
                        }
                    }
                }
            }
        }

        // Portrait info section + read-only live chat below video (NO donations/send!)
        if (!isFullscreen && !isInPip && media != null) {
            val m = media!!
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S3),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2)) {
                    PillBadge(if (m.isVod) "VOD" else "LIVE", if (m.isVod) SvColors.BgSurface else SvColors.LiveRed, Color.White)
                    if (m.category.isNotEmpty()) {
                        PillBadge(m.category, SvColors.AccentSoft, SvColors.Accent)
                    }
                    Spacer(Modifier.weight(1f))
                    val metaText = when (m) {
                        is ResolvedMedia.Live -> "${formatViewers(m.concurrentUsers)} 시청 중" +
                            (formatUptimeShort(m.openDate)?.let { " · $it" } ?: "")
                        is ResolvedMedia.Vod -> "조회 ${formatViewers(m.readCount)}" +
                            (m.publishDate?.substringBefore(' ')?.let { " · $it" } ?: "")
                    }
                    Text(metaText, color = SvColors.TextSecondary, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.height(6.dp))
                Text(
                    text = m.title,
                    color = SvColors.TextPrimary,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )

                Spacer(Modifier.height(SvSpacing.S2))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .weight(1f)
                            .clickable { onOpenChannel(m.channelId) },
                    ) {
                        CircularAvatar(url = null, fallbackName = m.channelName, size = 34.dp)
                        Spacer(Modifier.width(SvSpacing.S2))
                        Text(
                            m.channelName,
                            color = SvColors.TextPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.SemiBold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    IconButton(
                        onClick = {
                            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                                type = "text/plain"
                                putExtra(Intent.EXTRA_TEXT, m.webUrl)
                            }
                            context.startActivity(Intent.createChooser(sendIntent, "링크 공유"))
                        },
                        modifier = Modifier.size(36.dp),
                    ) {
                        Icon(Icons.Rounded.Share, contentDescription = "링크 공유", tint = SvColors.TextSecondary, modifier = Modifier.size(20.dp))
                    }

                    if (loggedIn && m.isFollowing != null) {
                        val nowFol = m.isFollowing == true
                        Button(
                            onClick = {
                                if (!followBusy) {
                                    followBusy = true
                                    scope.launch {
                                        runCatching { api.setFollow(m.channelId, !nowFol) }
                                            .onSuccess { updated ->
                                                media = when (m) {
                                                    is ResolvedMedia.Live -> m.copy(isFollowing = updated)
                                                    is ResolvedMedia.Vod -> m.copy(isFollowing = updated)
                                                }
                                            }
                                            .onFailure { error = it.message }
                                        followBusy = false
                                    }
                                }
                            },
                            enabled = !followBusy,
                            colors = ButtonDefaults.buttonColors(
                                containerColor = if (nowFol) SvColors.AccentSoft else SvColors.Accent,
                                contentColor = if (nowFol) SvColors.Accent else SvColors.BgApp,
                            ),
                            shape = RoundedCornerShape(8.dp),
                        ) {
                            Text(if (nowFol) "팔로잉 ✓" else "+ 팔로우", fontSize = 12.sp, fontWeight = FontWeight.Bold)
                        }
                    }
                }
            }

            if (chatSession != null) {
                if (showChat) {
                    ChatPanel(
                        state = chatState,
                        pausedForBattery = audioOnly,
                        onRetry = { chatSession.retry() },
                        onDismissNotice = { chatSession.dismissNotice() },
                        onHideChat = {
                            showChat = false
                            prefs.showChat = false
                        },
                        modifier = Modifier.weight(1f).fillMaxWidth(),
                    )
                } else {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S1)
                            .clip(RoundedCornerShape(10.dp))
                            .background(SvColors.BgSurface)
                            .clickable {
                                showChat = true
                                prefs.showChat = true
                            }
                            .padding(horizontal = SvSpacing.S3, vertical = SvSpacing.S3),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            Icons.Rounded.ChatBubbleOutline,
                            contentDescription = null,
                            tint = SvColors.Accent,
                            modifier = Modifier.size(16.dp),
                        )
                        Spacer(Modifier.width(SvSpacing.S2))
                        Text(
                            "실시간 채팅 보기",
                            color = SvColors.TextPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                }
            }
        }
    }

    if (showSettings) {
        ModalBottomSheet(
            onDismissRequest = { showSettings = false },
            containerColor = SvColors.BgSurface,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
                verticalArrangement = Arrangement.spacedBy(SvSpacing.S3),
            ) {
                Text("재생 설정", color = SvColors.TextPrimary, fontSize = 16.sp, fontWeight = FontWeight.Bold)

                // Quality
                Text("화질 (기본 선호 저장)", color = SvColors.TextSecondary, fontSize = 12.5.sp)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2),
                    verticalArrangement = Arrangement.spacedBy(SvSpacing.S2),
                ) {
                    QualityOptions.forEach { (h, label) ->
                        SortChip(label, preferredHeight == h) {
                            preferredHeight = h
                            prefs.preferredHeight = h
                        }
                    }
                }

                // Latency (Live only)
                if (!isVod) {
                    Text("지연 모드", color = SvColors.TextSecondary, fontSize = 12.5.sp)
                    Row(horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2)) {
                        SortChip("저지연 LL-HLS", useLlhls) {
                            if (!useLlhls) {
                                useLlhls = true
                                prefs.useLlhls = true
                                loadMedia(forceLlhls = true)
                            }
                        }
                        SortChip("일반 HLS", !useLlhls) {
                            if (useLlhls) {
                                useLlhls = false
                                prefs.useLlhls = false
                                loadMedia(forceLlhls = false)
                            }
                        }
                    }
                }

                // Radio mode (battery saver!)
                Text("절전", color = SvColors.TextSecondary, fontSize = 12.5.sp)
                SortChip("라디오 모드 (오디오 전용)", audioOnly) { audioOnly = !audioOnly }

                // Speed (VOD only)
                if (isVod) {
                    Text("재생 속도", color = SvColors.TextSecondary, fontSize = 12.5.sp)
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2),
                        verticalArrangement = Arrangement.spacedBy(SvSpacing.S2),
                    ) {
                        SpeedOptions.forEach { spd ->
                            SortChip("${spd}x", kotlin.math.abs(speed - spd) < 0.05f) { speed = spd }
                        }
                    }
                }
                Spacer(Modifier.height(SvSpacing.S4))
            }
        }
    }
}
