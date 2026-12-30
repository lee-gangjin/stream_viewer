package com.streamviewer.app.data

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonElement

@Serializable
data class ApiResponse<T>(
    val code: Int,
    val message: String? = null,
    val content: T? = null,
)

@Serializable
data class UserStatus(
    val loggedIn: Boolean = false,
    val userIdHash: String? = null,
    val nickname: String? = null,
    val profileImageUrl: String? = null,
)

@Serializable
data class LivesContent(
    val data: List<LiveSummary> = emptyList(),
)

@Serializable
data class FollowingLivesContent(
    val data: List<FollowingLiveItem> = emptyList(),
    val followingList: List<FollowingLiveItem> = emptyList(),
)

@Serializable
data class LiveInfoPayload(
    val liveId: Long? = null,
    val liveTitle: String? = null,
    val liveImageUrl: String? = null,
    val concurrentUserCount: Long? = null,
    val liveCategoryValue: String? = null,
    val adult: Boolean? = null,
    val openDate: String? = null,
)

@Serializable
data class FollowingLiveItem(
    val liveId: Long? = null,
    val liveTitle: String? = null,
    val liveImageUrl: String? = null,
    val concurrentUserCount: Long? = null,
    val liveCategoryValue: String? = null,
    val adult: Boolean? = null,
    val openDate: String? = null,
    val channel: ChannelSummary? = null,
    val liveInfo: LiveInfoPayload? = null,
) {
    fun toSummary(): LiveSummary {
        val info = liveInfo
        return if (info != null) {
            LiveSummary(
                liveId = info.liveId ?: liveId,
                liveTitle = info.liveTitle ?: liveTitle,
                liveImageUrl = info.liveImageUrl ?: liveImageUrl,
                concurrentUserCount = info.concurrentUserCount ?: concurrentUserCount,
                liveCategoryValue = info.liveCategoryValue ?: liveCategoryValue,
                adult = info.adult ?: adult,
                openDate = info.openDate ?: openDate,
                channel = channel,
            )
        } else {
            LiveSummary(
                liveId = liveId,
                liveTitle = liveTitle,
                liveImageUrl = liveImageUrl,
                concurrentUserCount = concurrentUserCount,
                liveCategoryValue = liveCategoryValue,
                adult = adult,
                openDate = openDate,
                channel = channel,
            )
        }
    }
}

@Serializable
data class LiveSummary(
    val liveId: Long? = null,
    val liveTitle: String? = null,
    val liveImageUrl: String? = null,
    val concurrentUserCount: Long? = null,
    val liveCategoryValue: String? = null,
    val adult: Boolean? = null,
    val openDate: String? = null,
    val channel: ChannelSummary? = null,
) {
    fun thumbnailUrl(size: Int = 480): String? =
        liveImageUrl?.takeIf { it.isNotBlank() }?.replace("{type}", size.toString())
}

@Serializable
data class SearchLivesContent(
    val data: List<SearchLiveItem> = emptyList(),
)

@Serializable
data class SearchLiveItem(
    val live: LiveSummary? = null,
    val channel: ChannelSummary? = null,
) {
    fun toSummary(): LiveSummary? {
        val l = live ?: return null
        return if (l.channel == null) l.copy(channel = channel) else l
    }
}

@Serializable
data class SearchChannelsContent(
    val data: List<SearchChannelItem> = emptyList(),
)

@Serializable
data class SearchChannelItem(
    val channel: ChannelDetail? = null,
)

@Serializable
data class CategoriesContent(
    val data: List<CategorySummary> = emptyList(),
)

@Serializable
data class CategorySummary(
    val categoryType: String = "",
    val categoryId: String = "",
    val categoryValue: String = "",
    val concurrentUserCount: Long? = null,
    val openLiveCount: Long? = null,
)

@Serializable
data class ChannelSummary(
    val channelId: String? = null,
    val channelName: String? = null,
    val channelImageUrl: String? = null,
    val verifiedMark: Boolean? = null,
)

@Serializable
data class ChannelDetail(
    val channelId: String? = null,
    val channelName: String? = null,
    val channelImageUrl: String? = null,
    val verifiedMark: Boolean? = null,
    val channelDescription: String? = null,
    val followerCount: Long? = null,
    val openLive: Boolean? = null,
    val personalData: ChannelPersonalData? = null,
)

@Serializable
data class ChannelPersonalData(
    val following: FollowingState? = null,
)

@Serializable
data class FollowingState(
    val following: Boolean? = null,
)

@Serializable
data class ChannelsFollowingsContent(
    val totalCount: Long? = null,
    val totalPage: Long? = null,
    val followingList: List<FollowingChannelItem> = emptyList(),
)

@Serializable
data class FollowingStreamerInfo(
    val openLive: Boolean? = null,
)

@Serializable
data class FollowingChannelItem(
    val channelId: String? = null,
    val channel: ChannelDetail? = null,
    val streamer: FollowingStreamerInfo? = null,
    val liveInfo: LiveInfoPayload? = null,
)

@Serializable
data class ChannelVideosContent(
    val data: List<VideoSummary> = emptyList(),
    val totalCount: Long? = null,
    val totalPages: Long? = null,
)

@Serializable
data class VideoSummary(
    val videoNo: Long? = null,
    val videoTitle: String? = null,
    val duration: Long? = null,
    val readCount: Long? = null,
    val publishDate: String? = null,
    val thumbnailImageUrl: String? = null,
)

@Serializable
data class LiveDetail(
    val liveId: Long? = null,
    val liveTitle: String? = null,
    val liveImageUrl: String? = null,
    val status: String? = null,
    val concurrentUserCount: Long? = null,
    val adult: Boolean? = null,
    val openDate: String? = null,
    val liveCategoryValue: String? = null,
    val chatChannelId: String? = null,
    val livePlaybackJson: String? = null,
    val channel: ChannelSummary? = null,
) {
    fun thumbnailUrl(size: Int = 480): String? =
        liveImageUrl?.takeIf { it.isNotBlank() }?.replace("{type}", size.toString())
}

@Serializable
data class ChatAccessTokenContent(
    val accessToken: String = "",
    val extraToken: String? = null,
)

@Serializable
data class EmojiItem(
    val emojiId: String = "",
    val imageUrl: String = "",
)

@Serializable
data class EmojiPack(
    val emojis: List<EmojiItem> = emptyList(),
)

@Serializable
data class EmojiPacksContent(
    val emojiPacks: List<EmojiPack> = emptyList(),
    val subscriptionEmojiPacks: List<EmojiPack> = emptyList(),
)

@Serializable
data class LivePlayback(
    val media: List<PlaybackMedia> = emptyList(),
)

@Serializable
data class PlaybackMedia(
    val mediaId: String? = null,
    val protocol: String? = null,
    val path: String? = null,
)

@Serializable
data class VideoDetail(
    val videoNo: Long? = null,
    val videoId: String? = null,
    val videoTitle: String? = null,
    val inKey: String? = null,
    val duration: Long? = null,
    val readCount: Long? = null,
    val publishDate: String? = null,
    val videoCategoryValue: String? = null,
    val adult: Boolean? = null,
    val vodStatus: String? = null,
    val liveRewindPlaybackJson: String? = null,
    val channel: ChannelSummary? = null,
)

@Serializable
data class GenericAck(
    val code: Int,
    val message: String? = null,
    val content: JsonElement? = null,
)

data class ChannelPageData(
    val detail: ChannelDetail,
    val live: LiveDetail?,
    val videos: List<VideoSummary>,
    val videosTotalPages: Long?,
)

sealed interface ResolvedMedia {
    val channelId: String
    val channelName: String
    val title: String
    val category: String
    val isFollowing: Boolean?
    val webUrl: String
    val isVod: Boolean

    data class Live(
        override val channelId: String,
        override val channelName: String,
        override val title: String,
        override val category: String,
        val concurrentUsers: Long,
        val openDate: String?,
        val chatChannelId: String?,
        val hlsUrl: String,
        val llhlsUrl: String?,
        override val isFollowing: Boolean?,
    ) : ResolvedMedia {
        override val webUrl: String get() = "https://chzzk.naver.com/live/$channelId"
        override val isVod: Boolean get() = false
    }

    data class Vod(
        val videoNo: Long,
        override val channelId: String,
        override val channelName: String,
        override val title: String,
        override val category: String,
        val readCount: Long,
        val publishDate: String?,
        val durationSecs: Long,
        val streamUrl: String,
        override val isFollowing: Boolean?,
    ) : ResolvedMedia {
        override val webUrl: String get() = "https://chzzk.naver.com/video/$videoNo"
        override val isVod: Boolean get() = true
    }
}

enum class LiveSort(val apiValue: String, val label: String) {
    POPULAR("POPULAR", "인기순"),
    LATEST("LATEST", "최신순"),
}

enum class VodSort(val apiValue: String, val label: String) {
    LATEST("LATEST", "최신순"),
    POPULAR("POPULAR", "인기순"),
}
