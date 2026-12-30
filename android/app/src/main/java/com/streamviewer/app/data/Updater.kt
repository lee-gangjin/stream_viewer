package com.streamviewer.app.data

import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.content.FileProvider
import com.streamviewer.app.BuildConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.Request
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import java.util.zip.ZipFile

const val RELEASE_REPO = "lee-gangjin/stream_viewer"
const val FEED_URL =
    "https://github.com/lee-gangjin/stream_viewer/releases/download/stream_viewer-feed/latest.json"

private val ALLOWED_HOSTS = setOf(
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
)
private const val MAX_REDIRECTS = 5
private const val MAX_FEED_BYTES = 64 * 1024
private const val MAX_PACKAGE_BYTES = 1024L * 1024L * 1024L

@Serializable
data class UpdatePackage(
    val url: String,
    val size: Long,
    val sha256: String,
)

@Serializable
data class UpdateFeed(
    val version: String,
    val buildNumber: Int = 0,
    val tag: String = "",
    val htmlUrl: String = "",
    val notes: String = "",
    val assets: List<String> = emptyList(),
    val packages: Map<String, UpdatePackage> = emptyMap(),
    val publishedAt: String = "",
)

data class AvailableUpdate(
    val version: String,
    val buildNumber: Int,
    val notes: String,
    val htmlUrl: String,
    val pkg: UpdatePackage,
)

object Updater {
    private val json = Json { ignoreUnknownKeys = true }

    private val client = OkHttpClient.Builder()
        .followRedirects(false)
        .followSslRedirects(false)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .build()

    private fun validateReleaseUrl(url: String) {
        val trimmed = url.trim()
        val prefix = "https://github.com/$RELEASE_REPO/releases/download/"
        if (!trimmed.startsWith(prefix) || trimmed.contains("..") || trimmed.any { it.isWhitespace() }) {
            error("허용되지 않는 릴리스 URL입니다.")
        }
        val authority = trimmed.removePrefix("https://").substringBefore('/')
        if (authority.contains('@') || !authority.equals("github.com", ignoreCase = true)) {
            error("허용되지 않는 URL 호스트입니다.")
        }
    }

    private fun validateRedirectUrl(url: String): String {
        val trimmed = url.trim()
        if (!trimmed.startsWith("https://") || trimmed.any { it.isWhitespace() }) {
            error("리다이렉트 URL은 HTTPS여야 합니다.")
        }
        val authority = trimmed.removePrefix("https://").substringBefore('/').substringBefore('?').substringBefore('#')
        if (authority.isEmpty() || authority.contains('@')) {
            error("유효하지 않은 리다이렉트 호스트입니다.")
        }
        val host = authority.substringBefore(':').lowercase()
        val port = authority.substringAfter(':', "")
        if (port.isNotEmpty() && port != "443") {
            error("허용되지 않는 리다이렉트 포트입니다: $port")
        }
        if (host !in ALLOWED_HOSTS) {
            error("차단된 리다이렉트 호스트입니다: $host")
        }
        return trimmed
    }

    private fun fetchWithSafeRedirects(startUrl: String, maxBytes: Long): Response {
        validateReleaseUrl(startUrl)
        var current = startUrl
        for (step in 0..MAX_REDIRECTS) {
            val req = Request.Builder()
                .url(current)
                .header("User-Agent", "stream_viewer-android-updater")
                .get()
                .build()
            val resp = client.newCall(req).execute()
            val code = resp.code
            if (code in setOf(301, 302, 303, 307, 308)) {
                val loc = resp.header("Location")
                resp.close()
                if (step == MAX_REDIRECTS) {
                    error("리다이렉트 횟수가 상한($MAX_REDIRECTS)을 초과했습니다.")
                }
                if (loc.isNullOrBlank()) {
                    error("리다이렉트 응답에 Location 헤더가 없습니다.")
                }
                current = validateRedirectUrl(loc)
                continue
            }
            if (code != 200) {
                resp.close()
                error("업데이트 서버 응답 오류 (HTTP $code)")
            }
            val contentLength = resp.header("Content-Length")?.toLongOrNull()
            if (contentLength != null && contentLength > maxBytes) {
                resp.close()
                error("응답 크기가 허용 상한을 초과했습니다.")
            }
            return resp
        }
        error("리다이렉트 처리 중 예기치 않은 오류가 발생했습니다.")
    }

    private fun parseSemver(v: String): Triple<Int, Int, Int>? {
        val core = v.trim().trimStart('v', 'V').substringBefore('-').substringBefore('+')
        val parts = core.split('.')
        val maj = parts.getOrNull(0)?.toIntOrNull() ?: return null
        val min = parts.getOrNull(1)?.toIntOrNull() ?: 0
        val pat = parts.getOrNull(2)?.toIntOrNull() ?: 0
        return Triple(maj, min, pat)
    }

    private fun isNewer(remoteVer: String, remoteBuild: Int): Boolean {
        val cur = parseSemver(BuildConfig.VERSION_NAME)
        val rem = parseSemver(remoteVer)
        if (cur != null && rem != null && cur != rem) {
            return compareValuesBy(rem, cur, { it.first }, { it.second }, { it.third }) > 0
        }
        return remoteBuild > BuildConfig.VERSION_CODE
    }

    private fun isValidSha256(s: String): Boolean =
        s.length == 64 && s.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }

    suspend fun checkForUpdate(): AvailableUpdate? = withContext(Dispatchers.IO) {
        fetchWithSafeRedirects(FEED_URL, MAX_FEED_BYTES.toLong()).use { resp ->
            val bytes = resp.body?.byteStream()?.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(4096)
                var total = 0
                while (true) {
                    val n = input.read(buf)
                    if (n <= 0) break
                    total += n
                    if (total > MAX_FEED_BYTES) {
                        error("업데이트 피드 크기가 64KB 상한을 초과했습니다.")
                    }
                    out.write(buf, 0, n)
                }
                out.toByteArray()
            } ?: error("빈 업데이트 피드 응답")

            val feed = json.decodeFromString(UpdateFeed.serializer(), bytes.decodeToString())

            // Prefer ABI-specific package if present, otherwise fall back to universal "android"
            val pkg = Build.SUPPORTED_ABIS
                .asSequence()
                .mapNotNull { abi -> feed.packages["android-$abi"] }
                .firstOrNull()
                ?: feed.packages["android"]
                ?: return@withContext null

            if (pkg.size <= 0L || pkg.size > MAX_PACKAGE_BYTES) {
                error("유효하지 않은 패키지 크기입니다.")
            }
            if (!isValidSha256(pkg.sha256)) {
                error("유효하지 않은 SHA-256 해시 형식입니다.")
            }
            validateReleaseUrl(pkg.url)

            if (!isNewer(feed.version, feed.buildNumber)) {
                return@withContext null
            }
            AvailableUpdate(
                version = feed.version,
                buildNumber = feed.buildNumber,
                notes = feed.notes,
                htmlUrl = feed.htmlUrl,
                pkg = pkg,
            )
        }
    }

    suspend fun downloadAndVerifyApk(
        context: Context,
        update: AvailableUpdate,
        onProgress: (downloaded: Long, total: Long) -> Unit,
    ): File = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "updates").apply {
            if (exists()) deleteRecursively()
            mkdirs()
        }
        val apkFile = File(dir, "update.apk")
        val md = MessageDigest.getInstance("SHA-256")
        var total = 0L

        fetchWithSafeRedirects(update.pkg.url, update.pkg.size).use { resp ->
            resp.body?.byteStream()?.use { input ->
                FileOutputStream(apkFile).use { output ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        total += n
                        if (total > update.pkg.size || total > MAX_PACKAGE_BYTES) {
                            error("다운로드 크기가 예상 크기를 초과했습니다.")
                        }
                        md.update(buf, 0, n)
                        output.write(buf, 0, n)
                        onProgress(total, update.pkg.size)
                    }
                    output.flush()
                }
            } ?: error("다운로드 응답이 비어 있습니다.")
        }

        if (total != update.pkg.size) {
            apkFile.delete()
            error("다운로드 크기 불일치 (기대: ${update.pkg.size}, 실제: $total)")
        }

        val actualHex = md.digest().joinToString("") { "%02x".format(it) }
        if (!actualHex.equals(update.pkg.sha256, ignoreCase = true)) {
            apkFile.delete()
            error("SHA-256 해시 검증 실패 (파일이 손상되었거나 변조되었습니다).")
        }

        // Verify APK archive structure before passing to Android package installer
        ZipFile(apkFile).use { zip ->
            if (zip.getEntry("AndroidManifest.xml") == null) {
                apkFile.delete()
                error("유효한 APK 파일(AndroidManifest.xml)이 아닙니다.")
            }
        }

        apkFile
    }

    fun launchApkInstaller(context: Context, apkFile: File) {
        val uri = FileProvider.getUriForFile(
            context,
            "${context.packageName}.fileprovider",
            apkFile,
        )
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        context.startActivity(intent)
    }

    fun formatBytes(bytes: Long): String = when {
        bytes >= 1024L * 1024L -> String.format("%.1f MB", bytes / (1024.0 * 1024.0))
        bytes >= 1024L -> String.format("%.1f KB", bytes / 1024.0)
        else -> "$bytes B"
    }
}
