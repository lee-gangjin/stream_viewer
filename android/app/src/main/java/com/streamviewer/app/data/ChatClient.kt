package com.streamviewer.app.data

import androidx.compose.ui.graphics.Color
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.concurrent.atomic.AtomicLong

const val MAX_CHAT_MESSAGES = 200
private const val UI_FLUSH_INTERVAL_MS = 250L
private const val HEARTBEAT_INTERVAL_MS = 20_000L

sealed interface ChatConnState {
    data object Idle : ChatConnState
    data object Connecting : ChatConnState
    data object Connected : ChatConnState
    data class Reconnecting(val reason: String) : ChatConnState
    data class Error(val message: String) : ChatConnState
}

sealed interface ChatSegment {
    data class Text(val value: String) : ChatSegment
    data class Emoji(val id: String, val url: String) : ChatSegment
}

data class ChatMessage(
    val id: Long,
    val nickname: String,
    val nicknameColor: Color,
    val badges: List<String>,
    val segments: List<ChatSegment>,
    val rawText: String,
    val timestamp: String,
    val isSystem: Boolean = false,
)

data class ChatUiState(
    val connState: ChatConnState = ChatConnState.Idle,
    val messages: List<ChatMessage> = emptyList(),
    val pinnedNotice: String? = null,
    val noticeDismissed: Boolean = false,
)

private val NicknamePalette = listOf(
    Color(0xFF70E0C0),
    Color(0xFF8AB4F8),
    Color(0xFFF6AD7B),
    Color(0xFFD69EFF),
    Color(0xFFFCA5A5),
    Color(0xFFA3E691),
    Color(0xFFFACC80),
    Color(0xFF7DD3FC),
)

private val KstTimeFormatter = DateTimeFormatter.ofPattern("HH:mm").withZone(ZoneId.of("Asia/Seoul"))

/**
 * Battery-conscious, read-only CHZZK chat client using existing OkHttp WebSocket.
 * - Connects strictly with `auth: "READ"` (no sending, no donations/cheese clutter).
 * - Drops oldest buffered frames on extreme spikes and flushes UI snapshots at 250ms cadence.
 * - Resolves `{:emoji_id:}` from `extras.emojis` (string or `{ imageUrl }`) plus channel emoji packs.
 */
class ChzzkChatSession(
    private val api: ChzzkApi,
    private val channelId: String,
    private val chatChannelId: String,
    private val scope: CoroutineScope,
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }
    private val nextMsgId = AtomicLong(1L)
    private val knownEmojis = LinkedHashMap<String, String>()
    private val buffer = ArrayDeque<ChatMessage>(MAX_CHAT_MESSAGES)
    private var pinnedNotice: String? = null
    private var noticeDismissed = false
    private var connState: ChatConnState = ChatConnState.Connecting
    @Volatile
    private var dirty = false

    private val _state = MutableStateFlow(ChatUiState(connState = ChatConnState.Connecting))
    val state: StateFlow<ChatUiState> = _state.asStateFlow()

    @Volatile
    private var activeWs: WebSocket? = null
    private var runnerJob: Job? = null
    private var emojiJob: Job? = null
    private var flushJob: Job? = null

    fun start() {
        if (runnerJob?.isActive == true) return
        setConnState(ChatConnState.Connecting)

        // Load channel/subscription emoji packs once so `{:emoji_id:}` works even when `extras.emojis` omits them.
        emojiJob = scope.launch(Dispatchers.IO) {
            runCatching { api.fetchEmojiPacks(channelId) }
                .onSuccess { items ->
                    if (items.isEmpty()) return@onSuccess
                    synchronized(buffer) {
                        for (item in items) {
                            knownEmojis[item.emojiId] = item.imageUrl
                        }
                        var updated = false
                        for (i in buffer.indices) {
                            val msg = buffer[i]
                            if (msg.segments.any { it is ChatSegment.Text && it.value.contains("{:") }) {
                                val reparsed = parseChatSegments(msg.rawText, knownEmojis)
                                if (reparsed != msg.segments) {
                                    buffer[i] = msg.copy(segments = reparsed)
                                    updated = true
                                }
                            }
                        }
                        if (updated) dirty = true
                    }
                }
        }

        flushJob = scope.launch(Dispatchers.Default) {
            while (isActive) {
                delay(UI_FLUSH_INTERVAL_MS)
                if (dirty) emitSnapshot()
            }
        }

        runnerJob = scope.launch(Dispatchers.IO) {
            var attempt = 0
            val baseServer = chatChannelId.encodeToByteArray().fold(0) { acc, b -> acc + (b.toInt() and 0xFF) } % 5
            while (isActive) {
                try {
                    if (attempt == 0) {
                        setConnState(ChatConnState.Connecting)
                    } else {
                        setConnState(ChatConnState.Reconnecting("재연결 중 ($attempt)..."))
                    }
                    val token = api.fetchChatAccessToken(chatChannelId)
                    if (token.accessToken.isBlank()) {
                        error("채팅 인증 토큰이 비어 있습니다.")
                    }
                    val serverNum = ((baseServer + attempt) % 5) + 1
                    val closedCleanly = runSingleConnection(
                        host = "kr-ss$serverNum.chat.naver.com",
                        accessToken = token.accessToken,
                    )
                    if (closedCleanly || !isActive) break
                    attempt++
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    if (!isActive) break
                    val msg = e.message ?: "채팅 연결 실패"
                    if (attempt == 0) {
                        setConnState(ChatConnState.Error(msg))
                    } else {
                        setConnState(ChatConnState.Reconnecting(msg))
                    }
                    attempt++
                }
                delay(backoffMs(attempt))
            }
        }
    }

    fun dismissNotice() {
        synchronized(buffer) {
            noticeDismissed = true
            dirty = true
        }
        emitSnapshot()
    }

    fun retry() {
        stop()
        start()
    }

    fun stop() {
        runnerJob?.cancel()
        runnerJob = null
        emojiJob?.cancel()
        emojiJob = null
        flushJob?.cancel()
        flushJob = null
        val ws = activeWs
        activeWs = null
        ws?.close(1000, null)
        ws?.cancel()
    }

    private suspend fun runSingleConnection(host: String, accessToken: String): Boolean {
        val frames = Channel<String>(capacity = 256, onBufferOverflow = BufferOverflow.DROP_OLDEST)
        val closed = Channel<Result<Boolean>>(capacity = 1)

        val reqBuilder = Request.Builder()
            .url("wss://$host/chat")
            .header("Origin", "https://chzzk.naver.com")
            .header("User-Agent", CHZZK_USER_AGENT)
        api.cookieHeader?.takeIf { it.isNotBlank() }?.let { reqBuilder.header("Cookie", it) }

        val ws = api.chatWebSocketClient().newWebSocket(
            reqBuilder.build(),
            object : WebSocketListener() {
                override fun onOpen(webSocket: WebSocket, response: Response) {
                    val connectPkt = buildJsonObject {
                        put("ver", "3")
                        put("cmd", 100)
                        put("svcid", "game")
                        put("cid", chatChannelId)
                        put("tid", 1)
                        put(
                            "bdy",
                            buildJsonObject {
                                put("uid", JsonNull)
                                put("devType", 2001)
                                put("accTkn", accessToken)
                                put("auth", "READ")
                            },
                        )
                    }
                    webSocket.send(connectPkt.toString())
                }

                override fun onMessage(webSocket: WebSocket, text: String) {
                    frames.trySend(text)
                }

                override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                    closed.trySend(Result.success(code == 1000))
                    frames.close()
                }

                override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                    closed.trySend(Result.failure(t))
                    frames.close()
                }
            },
        )
        activeWs = ws

        val heartbeatJob = scope.launch(Dispatchers.IO) {
            while (isActive) {
                delay(HEARTBEAT_INTERVAL_MS)
                ws.send("""{"ver":"3","cmd":0}""")
            }
        }

        var tid = 2L
        try {
            for (raw in frames) {
                val root = runCatching { json.parseToJsonElement(raw) as? JsonObject }.getOrNull() ?: continue
                when (root["cmd"]?.jsonPrimitive?.intOrNull ?: -1) {
                    0 -> ws.send("""{"ver":"3","cmd":10000}""")
                    10000 -> Unit
                    10100 -> {
                        val sid = (root["bdy"] as? JsonObject)?.get("sid")?.jsonPrimitive?.contentOrNull
                        if (!sid.isNullOrBlank()) {
                            setConnState(ChatConnState.Connected)
                            val histPkt = buildJsonObject {
                                put("ver", "3")
                                put("cmd", 5101)
                                put("svcid", "game")
                                put("cid", chatChannelId)
                                put("tid", tid++)
                                put("sid", sid)
                                put("bdy", buildJsonObject { put("recentMessageCount", 50) })
                            }
                            ws.send(histPkt.toString())
                        }
                    }
                    15101 -> {
                        val bdy = root["bdy"] as? JsonObject ?: continue
                        val noticeObj = bdy["notice"] as? JsonObject
                        val noticeTxt = (noticeObj?.get("content") ?: noticeObj?.get("msg"))
                            ?.jsonPrimitive?.contentOrNull?.trim()?.takeIf { it.isNotEmpty() }
                        val list = bdy["messageList"] as? JsonArray
                        val parsed = list?.mapNotNull { parseSingleMessage(it as? JsonObject) }.orEmpty()
                        synchronized(buffer) {
                            if (noticeTxt != null && noticeTxt != pinnedNotice) {
                                pinnedNotice = noticeTxt
                                noticeDismissed = false
                            }
                            parsed.forEach(::pushMessageLocked)
                            dirty = true
                        }
                        emitSnapshot()
                    }
                    94008 -> {
                        val bdy = root["bdy"] as? JsonObject ?: continue
                        val noticeTxt = (bdy["msg"] ?: bdy["content"])
                            ?.jsonPrimitive?.contentOrNull?.trim()?.takeIf { it.isNotEmpty() }
                        synchronized(buffer) {
                            if (noticeTxt != pinnedNotice) {
                                pinnedNotice = noticeTxt
                                noticeDismissed = false
                                dirty = true
                            }
                        }
                        emitSnapshot()
                    }
                    93101 -> {
                        val arr = root["bdy"] as? JsonArray ?: continue
                        val parsed = arr.mapNotNull { parseSingleMessage(it as? JsonObject) }
                        if (parsed.isNotEmpty()) {
                            synchronized(buffer) {
                                parsed.forEach(::pushMessageLocked)
                                dirty = true
                            }
                        }
                    }
                    else -> Unit // Ignore donation frames (93102) and unrelated events.
                }
            }
            val res = closed.tryReceive().getOrNull() ?: Result.success(false)
            return res.getOrThrow()
        } finally {
            heartbeatJob.cancel()
            if (activeWs === ws) activeWs = null
            ws.close(1000, null)
        }
    }

    private fun pushMessageLocked(incoming: ChatMessage) {
        for (seg in incoming.segments) {
            if (seg is ChatSegment.Emoji) {
                knownEmojis.putIfAbsent(seg.id, seg.url)
            }
        }
        val msg = if (incoming.segments.any { it is ChatSegment.Text && it.value.contains("{:") } && knownEmojis.isNotEmpty()) {
            incoming.copy(segments = parseChatSegments(incoming.rawText, knownEmojis))
        } else {
            incoming
        }
        if (buffer.size >= MAX_CHAT_MESSAGES) buffer.removeFirst()
        buffer.addLast(msg)
    }

    private fun setConnState(next: ChatConnState) {
        synchronized(buffer) {
            connState = next
            dirty = true
        }
        emitSnapshot()
    }

    private fun emitSnapshot() {
        val snap = synchronized(buffer) {
            dirty = false
            ChatUiState(
                connState = connState,
                messages = buffer.toList(),
                pinnedNotice = pinnedNotice,
                noticeDismissed = noticeDismissed,
            )
        }
        _state.value = snap
    }

    private fun parseSingleMessage(item: JsonObject?): ChatMessage? {
        item ?: return null
        val status = (item["msgStatusType"] ?: item["messageStatusType"])?.jsonPrimitive?.contentOrNull.orEmpty()
        if (status == "HIDDEN" || status == "BLIND") return null

        val msgType = (item["msgTypeCode"] ?: item["messageTypeCode"])?.jsonPrimitive?.intOrNull ?: 1
        // Skip donation (10) & subscription (11) events to keep view strictly chat-only.
        if (msgType == 10 || msgType == 11) return null

        val rawText = (item["msg"] ?: item["content"])?.jsonPrimitive?.contentOrNull.orEmpty()
        if (rawText.isEmpty()) return null

        val profileObj = parseEmbeddedObject(item["profile"])
        val extrasObj = parseEmbeddedObject(item["extras"])

        val payAmount = extrasObj?.get("payAmount")?.jsonPrimitive?.longOrNull ?: 0L
        if (payAmount > 0L) return null

        val nickname = profileObj?.get("nickname")?.jsonPrimitive?.contentOrNull?.takeIf { it.isNotBlank() } ?: "익명"
        val customHex = ((profileObj?.get("streamingProperty") as? JsonObject)
            ?.get("nicknameColor") as? JsonObject)
            ?.get("colorCode")?.jsonPrimitive?.contentOrNull
        val nickColor = parseHexColor(customHex) ?: defaultNicknameColor(nickname)

        val badges = buildList {
            (profileObj?.get("badge") as? JsonObject)
                ?.get("imageUrl")?.jsonPrimitive?.contentOrNull
                ?.takeIf { it.isNotBlank() }
                ?.let(::add)
            (profileObj?.get("activityBadges") as? JsonArray)?.take(2)?.forEach { el ->
                (el as? JsonObject)?.get("imageUrl")?.jsonPrimitive?.contentOrNull
                    ?.takeIf { it.isNotBlank() && it !in this }
                    ?.let(::add)
            }
        }

        val emojis = HashMap<String, String>()
        (extrasObj?.get("emojis") as? JsonObject)?.forEach { (k, v) ->
            val url = when (v) {
                is JsonPrimitive -> v.contentOrNull
                is JsonObject -> v["imageUrl"]?.jsonPrimitive?.contentOrNull
                else -> null
            }
            if (!url.isNullOrBlank()) {
                emojis[k] = url
            }
        }

        val segments = parseChatSegments(rawText, emojis)
        return ChatMessage(
            id = nextMsgId.getAndIncrement(),
            nickname = nickname,
            nicknameColor = nickColor,
            badges = badges,
            segments = segments,
            rawText = rawText,
            timestamp = KstTimeFormatter.format(Instant.now()),
            isSystem = msgType >= 30,
        )
    }

    private fun parseEmbeddedObject(el: kotlinx.serialization.json.JsonElement?): JsonObject? = when (el) {
        is JsonObject -> el
        is JsonPrimitive -> if (el.isString && el.content.isNotBlank()) {
            runCatching { json.parseToJsonElement(el.content) as? JsonObject }.getOrNull()
        } else null
        else -> null
    }
}

internal fun parseChatSegments(text: String, emojis: Map<String, String>): List<ChatSegment> {
    if (text.isEmpty()) return emptyList()
    val out = ArrayList<ChatSegment>()
    var plainStart = 0
    var cursor = 0
    while (true) {
        val start = text.indexOf("{:", startIndex = cursor)
        if (start < 0) break
        val afterPrefix = start + 2
        val end = text.indexOf(":}", startIndex = afterPrefix)
        if (end > afterPrefix) {
            val id = text.substring(afterPrefix, end)
            val url = if (id.none { it.isWhitespace() }) emojis[id] else null
            if (!url.isNullOrBlank()) {
                if (start > plainStart) out.add(ChatSegment.Text(text.substring(plainStart, start)))
                out.add(ChatSegment.Emoji(id, url))
                plainStart = end + 2
                cursor = plainStart
                continue
            }
        }
        cursor = afterPrefix
    }
    if (plainStart < text.length) out.add(ChatSegment.Text(text.substring(plainStart)))
    return out
}

private fun parseHexColor(hex: String?): Color? {
    val s = hex?.trim()?.removePrefix("#") ?: return null
    if (s.length != 6) return null
    val r = s.substring(0, 2).toIntOrNull(16) ?: return null
    val g = s.substring(2, 4).toIntOrNull(16) ?: return null
    val b = s.substring(4, 6).toIntOrNull(16) ?: return null
    val lum = 0.2126f * r + 0.7152f * g + 0.0722f * b
    return if (lum < 75f) {
        Color((r + 75).coerceAtMost(255), (g + 75).coerceAtMost(255), (b + 75).coerceAtMost(255))
    } else {
        Color(r, g, b)
    }
}

private fun defaultNicknameColor(nick: String): Color {
    var hash = 0
    for (b in nick.encodeToByteArray()) {
        hash = hash * 31 + (b.toInt() and 0xFF)
    }
    return NicknamePalette[(hash and Int.MAX_VALUE) % NicknamePalette.size]
}

private fun backoffMs(attempt: Int): Long {
    val secs = (1 shl attempt.coerceAtMost(3)).coerceAtMost(10)
    return secs * 1000L
}
