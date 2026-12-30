package com.streamviewer.app.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamviewer.app.BuildConfig
import com.streamviewer.app.SvColors
import com.streamviewer.app.SvSpacing
import com.streamviewer.app.data.AvailableUpdate
import com.streamviewer.app.data.Updater

sealed interface AndroidUpdateState {
    data object Idle : AndroidUpdateState
    data object Checking : AndroidUpdateState
    data object UpToDate : AndroidUpdateState
    data class Available(val update: AvailableUpdate) : AndroidUpdateState
    data class Downloading(val downloaded: Long, val total: Long) : AndroidUpdateState
    data class Error(val message: String) : AndroidUpdateState
}

@Composable
fun UpdateDialog(
    state: AndroidUpdateState,
    onInstall: (AvailableUpdate) -> Unit,
    onRetry: () -> Unit,
    onDismiss: () -> Unit,
) {
    val canDismiss = state !is AndroidUpdateState.Downloading

    AlertDialog(
        onDismissRequest = { if (canDismiss) onDismiss() },
        containerColor = SvColors.BgSurface,
        title = {
            Text(
                "소프트웨어 업데이트",
                color = SvColors.TextPrimary,
                fontSize = 17.sp,
                fontWeight = FontWeight.Bold,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(SvSpacing.S2)) {
                Text(
                    "현재 버전: v${BuildConfig.VERSION_NAME} (b${BuildConfig.VERSION_CODE})",
                    color = SvColors.TextMuted,
                    fontSize = 12.sp,
                )
                when (state) {
                    AndroidUpdateState.Idle, AndroidUpdateState.Checking -> {
                        Text("새 버전을 확인하는 중...", color = SvColors.TextSecondary, fontSize = 13.5.sp)
                    }
                    AndroidUpdateState.UpToDate -> {
                        Text(
                            "현재 최신 버전을 사용 중입니다.",
                            color = SvColors.Accent,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                    }
                    is AndroidUpdateState.Available -> {
                        val u = state.update
                        Text(
                            "새 버전 v${u.version} (b${u.buildNumber}) · ${Updater.formatBytes(u.pkg.size)}",
                            color = SvColors.Accent,
                            fontSize = 13.5.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(max = 180.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(SvColors.BgPanel)
                                .verticalScroll(rememberScrollState())
                                .padding(SvSpacing.S3),
                        ) {
                            Text(
                                text = u.notes.ifBlank { "변경 사항 안내가 없습니다." },
                                color = SvColors.TextSecondary,
                                fontSize = 12.sp,
                            )
                        }
                    }
                    is AndroidUpdateState.Downloading -> {
                        val frac = if (state.total > 0L) (state.downloaded.toFloat() / state.total.toFloat()).coerceIn(0f, 1f) else 0f
                        Text("다운로드 및 무결성 검증 중...", color = SvColors.TextPrimary, fontSize = 13.5.sp)
                        Spacer(Modifier.height(4.dp))
                        LinearProgressIndicator(
                            progress = { frac },
                            color = SvColors.Accent,
                            trackColor = SvColors.BgPanel,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Text(
                            "${Updater.formatBytes(state.downloaded)} / ${Updater.formatBytes(state.total)}",
                            color = SvColors.TextMuted,
                            fontSize = 12.sp,
                        )
                    }
                    is AndroidUpdateState.Error -> {
                        ErrorBanner(message = state.message)
                    }
                }
            }
        },
        confirmButton = {
            when (state) {
                is AndroidUpdateState.Available -> {
                    Button(
                        onClick = { onInstall(state.update) },
                        colors = ButtonDefaults.buttonColors(
                            containerColor = SvColors.Accent,
                            contentColor = SvColors.BgApp,
                        ),
                        shape = RoundedCornerShape(8.dp),
                    ) {
                        Text("업데이트 설치", fontWeight = FontWeight.Bold, fontSize = 13.sp)
                    }
                }
                is AndroidUpdateState.Error -> {
                    Button(
                        onClick = onRetry,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = SvColors.Accent,
                            contentColor = SvColors.BgApp,
                        ),
                        shape = RoundedCornerShape(8.dp),
                    ) {
                        Text("다시 확인", fontWeight = FontWeight.Bold, fontSize = 13.sp)
                    }
                }
                AndroidUpdateState.UpToDate -> {
                    Button(
                        onClick = onDismiss,
                        colors = ButtonDefaults.buttonColors(
                            containerColor = SvColors.Accent,
                            contentColor = SvColors.BgApp,
                        ),
                        shape = RoundedCornerShape(8.dp),
                    ) {
                        Text("확인", fontWeight = FontWeight.Bold, fontSize = 13.sp)
                    }
                }
                else -> {}
            }
        },
        dismissButton = {
            if (canDismiss && state !is AndroidUpdateState.UpToDate) {
                Row {
                    TextButton(onClick = onDismiss) {
                        Text(
                            if (state is AndroidUpdateState.Available) "나중에" else "닫기",
                            color = SvColors.TextSecondary,
                            fontSize = 13.sp,
                        )
                    }
                }
            }
        },
    )
}
