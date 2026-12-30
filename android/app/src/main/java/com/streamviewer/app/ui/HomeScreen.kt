package com.streamviewer.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.SystemUpdate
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.CategorySummary
import com.streamviewer.app.data.ChzzkApi
import com.streamviewer.app.data.LiveSort
import com.streamviewer.app.data.LiveSummary
import kotlinx.coroutines.launch

@Composable
fun HomeScreen(
    api: ChzzkApi,
    hasUpdate: Boolean,
    onCheckUpdate: () -> Unit,
    onPlayLive: (String) -> Unit,
    onOpenChannel: (String) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var sort by remember { mutableStateOf(LiveSort.POPULAR) }
    var selectedCategory by remember { mutableStateOf<CategorySummary?>(null) }
    var categories by remember { mutableStateOf<List<CategorySummary>>(emptyList()) }
    var lives by remember { mutableStateOf<List<LiveSummary>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var error by remember { mutableStateOf<String?>(null) }
    var reqSeq by remember { mutableStateOf(0) }

    fun loadFeed(targetSort: LiveSort = sort, targetCat: CategorySummary? = selectedCategory) {
        val mySeq = ++reqSeq
        loading = true
        error = null
        scope.launch {
            runCatching {
                if (targetCat == null) {
                    api.fetchLives(size = 36, sort = targetSort)
                } else {
                    api.fetchCategoryLives(targetCat.categoryType, targetCat.categoryId, 32, targetSort)
                }
            }.onSuccess {
                if (mySeq == reqSeq) {
                    lives = it
                    loading = false
                }
            }.onFailure {
                if (mySeq == reqSeq) {
                    error = it.message ?: "방송 목록을 불러오지 못했습니다."
                    loading = false
                }
            }
        }
    }

    LaunchedEffect(Unit) {
        loadFeed()
        runCatching { api.fetchCategories(14) }.onSuccess { categories = it }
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
                text = selectedCategory?.let { "${it.categoryValue} 생방송" } ?: "STREAM",
                color = if (selectedCategory == null) SvColors.Accent else SvColors.TextPrimary,
                fontSize = 20.sp,
                fontWeight = FontWeight.Bold,
                modifier = Modifier.weight(1f),
            )
            SortChip("인기순", sort == LiveSort.POPULAR) {
                if (sort != LiveSort.POPULAR) {
                    sort = LiveSort.POPULAR
                    loadFeed(targetSort = LiveSort.POPULAR)
                }
            }
            Spacer(Modifier.width(SvSpacing.S1))
            SortChip("최신순", sort == LiveSort.LATEST) {
                if (sort != LiveSort.LATEST) {
                    sort = LiveSort.LATEST
                    loadFeed(targetSort = LiveSort.LATEST)
                }
            }
            IconButton(onClick = onCheckUpdate, modifier = Modifier.size(36.dp)) {
                Icon(
                    Icons.Rounded.SystemUpdate,
                    contentDescription = "업데이트 확인",
                    tint = if (hasUpdate) SvColors.Accent else SvColors.TextSecondary,
                )
            }
            IconButton(onClick = { loadFeed() }, modifier = Modifier.size(36.dp)) {
                Icon(Icons.Rounded.Refresh, contentDescription = "새로고침", tint = SvColors.TextSecondary)
            }
        }

        LazyRow(
            contentPadding = PaddingValues(horizontal = SvSpacing.S4),
            horizontalArrangement = Arrangement.spacedBy(SvSpacing.S2),
            modifier = Modifier.padding(bottom = SvSpacing.S3),
        ) {
            item {
                SortChip("전체", selectedCategory == null) {
                    selectedCategory = null
                    loadFeed(targetCat = null)
                }
            }
            items(categories, key = { "${it.categoryType}_${it.categoryId}" }) { cat ->
                SortChip(cat.categoryValue, selectedCategory?.categoryId == cat.categoryId) {
                    selectedCategory = cat
                    loadFeed(targetCat = cat)
                }
            }
        }

        error?.let {
            ErrorBanner(
                message = it,
                onRetry = { loadFeed() },
                onDismiss = { error = null },
                modifier = Modifier.padding(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
            )
        }

        LazyColumn(
            contentPadding = PaddingValues(horizontal = SvSpacing.S4, vertical = SvSpacing.S2),
            verticalArrangement = Arrangement.spacedBy(SvSpacing.S4),
            modifier = Modifier.fillMaxSize(),
        ) {
            if (loading && lives.isEmpty()) {
                items(4) { LiveCardSkeleton() }
            } else if (lives.isEmpty() && error == null) {
                item {
                    Text(
                        text = "표시할 생방송이 없습니다.",
                        color = SvColors.TextMuted,
                        fontSize = 13.sp,
                        modifier = Modifier.padding(vertical = SvSpacing.S6),
                    )
                }
            } else {
                items(lives, key = { it.channel?.channelId ?: it.liveId ?: it.hashCode() }) { live ->
                    LiveCard(
                        live = live,
                        onPlay = onPlayLive,
                        onOpenChannel = onOpenChannel,
                    )
                }
            }
        }
    }
}
