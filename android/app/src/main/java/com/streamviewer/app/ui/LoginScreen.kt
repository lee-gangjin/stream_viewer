package com.streamviewer.app.ui

import android.annotation.SuppressLint
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.streamviewer.app.SvColors

@SuppressLint("SetJavaScriptEnabled")
@Composable
fun LoginScreen(
    onCookiesCaptured: (nidAut: String, nidSes: String) -> Unit,
    onClose: () -> Unit,
) {
    var captured by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(SvColors.BgPanel),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = onClose) {
                Icon(Icons.Rounded.Close, contentDescription = "닫기", tint = SvColors.TextPrimary)
            }
            Text(
                text = "네이버 로그인",
                color = SvColors.TextPrimary,
                fontSize = 16.sp,
                fontWeight = FontWeight.Bold,
            )
        }

        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                val cookieMgr = CookieManager.getInstance()
                cookieMgr.setAcceptCookie(true)
                WebView(ctx).apply {
                    cookieMgr.setAcceptThirdPartyCookies(this, true)
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    webViewClient = object : WebViewClient() {
                        override fun onPageFinished(view: WebView?, url: String?) {
                            super.onPageFinished(view, url)
                            if (captured) return
                            val raw = listOf(
                                "https://chzzk.naver.com",
                                "https://naver.com",
                                "https://nid.naver.com",
                            ).mapNotNull { cookieMgr.getCookie(it) }.joinToString("; ")
                            val aut = extractCookie(raw, "NID_AUT")
                            val ses = extractCookie(raw, "NID_SES")
                            if (!aut.isNullOrBlank() && !ses.isNullOrBlank()) {
                                captured = true
                                cookieMgr.flush()
                                onCookiesCaptured(aut, ses)
                            }
                        }
                    }
                    loadUrl("https://nid.naver.com/nidlogin.login?url=https://chzzk.naver.com/")
                }
            },
        )
    }
}

private fun extractCookie(cookieStr: String, name: String): String? {
    for (part in cookieStr.split(';')) {
        val kv = part.trim().split('=', limit = 2)
        if (kv.size == 2 && kv[0].trim() == name && kv[1].trim().isNotEmpty()) {
            return kv[1].trim()
        }
    }
    return null
}
