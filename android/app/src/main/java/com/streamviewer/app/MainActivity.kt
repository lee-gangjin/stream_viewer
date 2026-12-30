package com.streamviewer.app

import android.os.Bundle
import android.webkit.CookieManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Home
import androidx.compose.material.icons.rounded.People
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.Prefs
import com.streamviewer.app.data.Updater
import com.streamviewer.app.data.UserStatus
import com.streamviewer.app.ui.AndroidUpdateState
import com.streamviewer.app.ui.ChannelScreen
import com.streamviewer.app.ui.FollowingScreen
import com.streamviewer.app.ui.HomeScreen
import com.streamviewer.app.ui.LoginScreen
import com.streamviewer.app.ui.PlayerScreen
import com.streamviewer.app.ui.PlayerTarget
import com.streamviewer.app.ui.SearchScreen
import com.streamviewer.app.ui.UpdateDialog
import kotlinx.coroutines.launch

private enum class RootTab(val label: String) {
    HOME("홈"),
    FOLLOWING("팔로잉"),
    SEARCH("검색"),
}

private sealed interface OverlayRoute {
    data class Channel(val channelId: String) : OverlayRoute
    data class Player(val target: PlayerTarget) : OverlayRoute
    data object Login : OverlayRoute
}

class MainActivity : ComponentActivity() {
    private var inPipState = mutableStateOf(false)

    override fun onPictureInPictureModeChanged(
        isInPictureInPictureMode: Boolean,
        newConfig: android.content.res.Configuration,
    ) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        inPipState.value = isInPictureInPictureMode
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        val prefs = Prefs(applicationContext)
        val api = ChzzkApi(prefs.cookieHeader())

        setContent {
            StreamViewerTheme {
                val scope = rememberCoroutineScope()
                var currentTab by remember { mutableStateOf(RootTab.HOME) }
                val overlayStack = remember { mutableStateListOf<OverlayRoute>() }
                var userStatus by remember { mutableStateOf<UserStatus?>(null) }
                var updateState by remember { mutableStateOf<AndroidUpdateState>(AndroidUpdateState.Idle) }
                var showUpdateDialog by remember { mutableStateOf(false) }
                var hasUpdateBadge by remember { mutableStateOf(false) }

                fun verifyUser() {
                    if (!prefs.hasCookies()) {
                        userStatus = null
                        return
                    }
                    scope.launch {
                        runCatching { api.fetchUserStatus() }
                            .onSuccess { st ->
                                if (st.loggedIn) {
                                    userStatus = st
                                } else {
                                    prefs.clearCookies()
                                    api.cookieHeader = null
                                    userStatus = null
                                }
                            }
                    }
                }

                fun checkUpdate(manual: Boolean) {
                    if (updateState is AndroidUpdateState.Checking || updateState is AndroidUpdateState.Downloading) {
                        if (manual) showUpdateDialog = true
                        return
                    }
                    updateState = AndroidUpdateState.Checking
                    if (manual) showUpdateDialog = true
                    scope.launch {
                        runCatching { Updater.checkForUpdate() }
                            .onSuccess { upd ->
                                if (upd != null) {
                                    hasUpdateBadge = true
                                    updateState = AndroidUpdateState.Available(upd)
                                    showUpdateDialog = true
                                } else {
                                    hasUpdateBadge = false
                                    updateState = AndroidUpdateState.UpToDate
                                    if (manual) showUpdateDialog = true
                                }
                            }
                            .onFailure { err ->
                                if (manual) {
                                    updateState = AndroidUpdateState.Error(err.message ?: "업데이트 확인 실패")
                                    showUpdateDialog = true
                                } else {
                                    updateState = AndroidUpdateState.Idle
                                }
                            }
                    }
                }

                LaunchedEffect(Unit) {
                    verifyUser()
                    checkUpdate(manual = false)
                }

                val topOverlay = overlayStack.lastOrNull()
                BackHandler(enabled = overlayStack.isNotEmpty()) {
                    overlayStack.removeAt(overlayStack.lastIndex)
                }

                Scaffold(
                    containerColor = SvColors.BgApp,
                    bottomBar = {
                        if (topOverlay == null) {
                            NavigationBar(containerColor = SvColors.BgPanel) {
                                listOf(
                                    RootTab.HOME to Icons.Rounded.Home,
                                    RootTab.FOLLOWING to Icons.Rounded.People,
                                    RootTab.SEARCH to Icons.Rounded.Search,
                                ).forEach { (tab, icon) ->
                                    NavigationBarItem(
                                        selected = currentTab == tab,
                                        onClick = { currentTab = tab },
                                        icon = { Icon(icon, contentDescription = tab.label) },
                                        label = { Text(tab.label) },
                                        colors = NavigationBarItemDefaults.colors(
                                            selectedIconColor = SvColors.Accent,
                                            selectedTextColor = SvColors.Accent,
                                            indicatorColor = SvColors.AccentSoft,
                                            unselectedIconColor = SvColors.TextSecondary,
                                            unselectedTextColor = SvColors.TextSecondary,
                                        ),
                                    )
                                }
                            }
                        }
                    },
                ) { innerPadding ->
                    Box(modifier = Modifier.padding(if (topOverlay is OverlayRoute.Player && inPipState.value) androidx.compose.foundation.layout.PaddingValues() else innerPadding)) {
                        when (topOverlay) {
                            is OverlayRoute.Login -> LoginScreen(
                                onCookiesCaptured = { aut, ses ->
                                    prefs.nidAut = aut
                                    prefs.nidSes = ses
                                    api.cookieHeader = prefs.cookieHeader()
                                    overlayStack.removeAt(overlayStack.lastIndex)
                                    verifyUser()
                                },
                                onClose = { overlayStack.removeAt(overlayStack.lastIndex) },
                            )

                            is OverlayRoute.Channel -> ChannelScreen(
                                channelId = topOverlay.channelId,
                                api = api,
                                loggedIn = userStatus?.loggedIn == true,
                                onBack = { overlayStack.removeAt(overlayStack.lastIndex) },
                                onLoginClick = { overlayStack.add(OverlayRoute.Login) },
                                onPlayLive = { cid -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Live(cid))) },
                                onPlayVod = { vno -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Vod(vno))) },
                            )

                            is OverlayRoute.Player -> PlayerScreen(
                                target = topOverlay.target,
                                api = api,
                                prefs = prefs,
                                loggedIn = userStatus?.loggedIn == true,
                                isInPip = inPipState.value,
                                onBack = { overlayStack.removeAt(overlayStack.lastIndex) },
                                onOpenChannel = { cid -> overlayStack.add(OverlayRoute.Channel(cid)) },
                            )

                            null -> when (currentTab) {
                                RootTab.HOME -> HomeScreen(
                                    api = api,
                                    hasUpdate = hasUpdateBadge,
                                    onCheckUpdate = { checkUpdate(manual = true) },
                                    onPlayLive = { cid -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Live(cid))) },
                                    onOpenChannel = { cid -> overlayStack.add(OverlayRoute.Channel(cid)) },
                                )

                                RootTab.FOLLOWING -> FollowingScreen(
                                    api = api,
                                    userStatus = userStatus,
                                    onLoginClick = { overlayStack.add(OverlayRoute.Login) },
                                    onLogoutClick = {
                                        prefs.clearCookies()
                                        api.cookieHeader = null
                                        userStatus = null
                                        CookieManager.getInstance().removeAllCookies(null)
                                    },
                                    onPlayLive = { cid -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Live(cid))) },
                                    onOpenChannel = { cid -> overlayStack.add(OverlayRoute.Channel(cid)) },
                                )

                                RootTab.SEARCH -> SearchScreen(
                                    api = api,
                                    prefs = prefs,
                                    onPlayLive = { cid -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Live(cid))) },
                                    onPlayVod = { vno -> overlayStack.add(OverlayRoute.Player(PlayerTarget.Vod(vno))) },
                                    onOpenChannel = { cid -> overlayStack.add(OverlayRoute.Channel(cid)) },
                                )
                            }
                        }
                    }
                }

                if (showUpdateDialog) {
                    UpdateDialog(
                        state = updateState,
                        onInstall = { upd ->
                            updateState = AndroidUpdateState.Downloading(0L, upd.pkg.size)
                            scope.launch {
                                runCatching {
                                    Updater.downloadAndVerifyApk(applicationContext, upd) { d, t ->
                                        updateState = AndroidUpdateState.Downloading(d, t)
                                    }
                                }.onSuccess { apk ->
                                    showUpdateDialog = false
                                    updateState = AndroidUpdateState.Available(upd)
                                    Updater.launchApkInstaller(applicationContext, apk)
                                }.onFailure { err ->
                                    updateState = AndroidUpdateState.Error(err.message ?: "업데이트 설치 실패")
                                }
                            }
                        },
                        onRetry = { checkUpdate(manual = true) },
                        onDismiss = { showUpdateDialog = false },
                    )
                }
            }
        }
    }
}
