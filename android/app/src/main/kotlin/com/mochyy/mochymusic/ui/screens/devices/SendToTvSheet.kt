package com.mochyy.mochymusic.ui.screens.devices

import androidx.annotation.StringRes
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Tv
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.link.AskForLocalNetwork
import com.mochyy.mochymusic.link.send.TvFound
import com.mochyy.mochymusic.link.send.TvJob
import com.mochyy.mochymusic.link.send.TvSender
import com.mochyy.mochymusic.link.send.TvStage
import com.mochyy.mochymusic.link.send.TvTrouble
import com.mochyy.mochymusic.link.send.findTvs
import com.mochyy.mochymusic.ui.component.PopupSheetHandle
import com.mochyy.mochymusic.ui.component.PopupSheetState
import com.mochyy.mochymusic.ui.component.sheetHandleRoom
import com.mochyy.mochymusic.ui.player.menu.MenuRowSurface
import com.mochyy.mochymusic.ui.theme.CircleShape
import com.mochyy.mochymusic.ui.theme.InterFontFamily
import com.mochyy.mochymusic.utils.LanHttpClient
import java.net.InetAddress

private val ProblemRed = Color(0xFFFF8A80)
private val Ipv4 = Regex("""\d{1,3}(\.\d{1,3}){3}(:\d{1,5})?""")

fun PopupSheetState.showSendToTv(link: DevicesLink) {
    var sheet: PopupSheetHandle? = null
    sheet = showWithHandle(
        buttonBar = { SheetButton(stringResource(R.string.tv_done), Modifier.fillMaxWidth()) { sheet?.dismiss() } },
        tag = "send_to_tv",
    ) {
        SendToTvContent(
            onLink = {
                TvSender.stop()
                sheet?.dismiss()
                showAddDevice(link)
            },
        )
    }
}

@Composable
internal fun SendToTvRow(onClick: () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(CardShape)
            .background(MenuRowSurface)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Tv, contentDescription = null, tint = Color.White, modifier = Modifier.size(24.dp))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.send_tv_open), fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, color = Color.White)
            Text(stringResource(R.string.send_tv_open_detail), fontFamily = InterFontFamily, fontSize = 12.sp, lineHeight = 16.sp, color = Muted)
        }
    }
}

@Composable
private fun ColumnScope.SendToTvContent(onLink: () -> Unit) {
    val job by TvSender.job.collectAsState()
    var allowed by remember { mutableIntStateOf(0) }
    AskForLocalNetwork(onGranted = { allowed++ })
    Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(top = sheetHandleRoom())) {
        SheetTitle(stringResource(R.string.tv_link_title))
        Spacer(Modifier.height(16.dp))
        val now = job
        if (now != null) JobCard(now, onLink) else PickTv(allowed)
        Spacer(Modifier.height(14.dp))
    }
}

@Composable
private fun PickTv(allowed: Int) {
    val context = LocalContext.current
    val tvs by remember(allowed) { findTvs(context.applicationContext) }.collectAsState(initial = emptyList())
    Column(
        Modifier.fillMaxWidth().clip(CardShape).background(MenuRowSurface).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        listOf(R.string.send_tv_step_about, R.string.send_tv_step_debug, R.string.send_tv_step_pick).forEachIndexed { index, step ->
            Row {
                Box(Modifier.size(24.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
                    Text("${index + 1}", fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 12.sp, color = Color.White)
                }
                Spacer(Modifier.width(12.dp))
                Text(stringResource(step), fontFamily = InterFontFamily, fontSize = 13.5.sp, lineHeight = 19.sp, color = Color.White, modifier = Modifier.weight(1f))
            }
        }
        Text(stringResource(R.string.send_tv_once), fontFamily = InterFontFamily, fontSize = 12.sp, lineHeight = 16.sp, color = Muted)
    }

    Spacer(Modifier.height(20.dp))
    GroupLabel(stringResource(R.string.tv_link_found))
    if (tvs.isEmpty()) {
        Text(
            stringResource(R.string.send_tv_looking),
            fontFamily = InterFontFamily,
            fontSize = 13.5.sp,
            color = Muted,
            modifier = Modifier.fillMaxWidth().clip(CardShape).background(MenuRowSurface).padding(16.dp),
        )
    }
    tvs.forEachIndexed { index, tv ->
        if (index > 0) Spacer(Modifier.height(8.dp))
        FoundRow(tv) { TvSender.send(context, tv.name, tv.host) }
    }

    Spacer(Modifier.height(20.dp))
    GroupLabel(stringResource(R.string.send_tv_by_address))
    AddressField { TvSender.send(context, it, it) }
    Text(
        stringResource(R.string.send_tv_which),
        fontFamily = InterFontFamily,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        color = Muted,
        modifier = Modifier.padding(start = 4.dp, top = 14.dp),
    )
}

@Composable
private fun FoundRow(tv: TvFound, onSend: () -> Unit) {
    val note = when {
        tv.ready -> R.string.send_tv_ready
        tv.needsCode -> R.string.send_tv_needs_code
        else -> R.string.send_tv_not_ready
    }
    Row(
        Modifier
            .fillMaxWidth()
            .clip(CardShape)
            .background(MenuRowSurface)
            .clickable(enabled = tv.ready, onClick = onSend)
            .padding(start = 16.dp, end = 12.dp, top = 14.dp, bottom = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Rounded.Tv, contentDescription = null, tint = Color.White, modifier = Modifier.size(24.dp))
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(tv.name ?: "Android TV", fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(stringResource(note), fontFamily = InterFontFamily, fontSize = 12.sp, lineHeight = 16.sp, color = if (tv.ready) LiveGreen else Muted)
        }
        if (tv.ready) {
            Spacer(Modifier.width(8.dp))
            PillButton(stringResource(R.string.send_tv_send), bright = true, onClick = onSend)
        }
    }
}

@Composable
private fun AddressField(onSend: (String) -> Unit) {
    var address by remember { mutableStateOf("") }
    val keyboard = LocalSoftwareKeyboardController.current
    val valid = remember(address) { isTvAddress(address) }
    val go = {
        if (valid) {
            keyboard?.hide()
            onSend(address)
        }
    }
    Row(
        Modifier.fillMaxWidth().clip(CircleShape).background(MenuRowSurface).padding(start = 20.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        BasicTextField(
            value = address,
            onValueChange = { typed -> address = typed.filter { it.isDigit() || it == '.' || it == ':' }.take(21) },
            singleLine = true,
            textStyle = TextStyle(fontFamily = InterFontFamily, fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = Color.White),
            cursorBrush = SolidColor(Color.White),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Send),
            keyboardActions = KeyboardActions(onSend = { go() }),
            modifier = Modifier.weight(1f).padding(vertical = 15.dp),
            decorationBox = { inner ->
                if (address.isEmpty()) Text(stringResource(R.string.tv_pair_address_hint), fontFamily = InterFontFamily, fontSize = 16.sp, color = Color.White.copy(alpha = 0.3f))
                inner()
            },
        )
        PillButton(stringResource(R.string.send_tv_send), bright = valid, enabled = valid, onClick = go)
    }
}

private fun isTvAddress(typed: String): Boolean =
    Ipv4.matches(typed) && runCatching { LanHttpClient.isPrivateLanAddress(InetAddress.getByName(typed.substringBefore(':'))) }.getOrDefault(false)

@Composable
private fun JobCard(job: TvJob, onLink: () -> Unit) {
    val stage = job.stage
    val view = LocalView.current
    DisposableEffect(stage.ended) {
        view.keepScreenOn = !stage.ended
        onDispose { view.keepScreenOn = false }
    }
    Column(Modifier.fillMaxWidth().clip(CardShape).background(MenuRowSurface).padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Rounded.Tv, contentDescription = null, tint = Color.White, modifier = Modifier.size(24.dp))
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(job.name ?: "Android TV", fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 15.sp, color = Color.White, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    stringResource(stage.words),
                    fontFamily = InterFontFamily,
                    fontSize = 12.5.sp,
                    lineHeight = 17.sp,
                    color = when (stage) {
                        is TvStage.Failed -> ProblemRed
                        TvStage.Done -> LiveGreen
                        else -> Muted
                    },
                )
            }
            Spacer(Modifier.width(8.dp))
            PillButton(stringResource(if (stage.ended) R.string.tv_info_close else R.string.send_tv_cancel)) { TvSender.stop() }
        }
        if (stage !is TvStage.Failed) {
            Spacer(Modifier.height(14.dp))
            ShareBar(stage.share)
        }
    }
    if (stage == TvStage.Done) {
        Spacer(Modifier.height(12.dp))
        SheetButton(stringResource(R.string.send_tv_link), Modifier.fillMaxWidth(), bright = true, onClick = onLink)
        Text(
            stringResource(R.string.send_tv_link_detail),
            fontFamily = InterFontFamily,
            fontSize = 12.sp,
            lineHeight = 16.sp,
            color = Muted,
            modifier = Modifier.padding(start = 4.dp, top = 10.dp),
        )
    }
}

@Composable
private fun ShareBar(share: Float?) {
    val filled by animateFloatAsState(share ?: 0f, tween(300), label = "tvShare")
    val sweep by rememberInfiniteTransition(label = "tvWait").animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Reverse),
        label = "tvSweep",
    )
    Box(
        Modifier
            .fillMaxWidth()
            .height(5.dp)
            .clip(CircleShape)
            .background(Color.White.copy(alpha = 0.12f))
            .drawBehind {
                val width = if (share == null) size.width * 0.3f else size.width * filled
                val left = if (share == null) (size.width - width) * sweep else 0f
                drawRoundRect(Color.White, Offset(left, 0f), Size(width, size.height), CornerRadius(size.height / 2))
            },
    )
}

private val TvStage.share: Float?
    get() = when (this) {
        TvStage.Connecting, TvStage.Allow -> null
        is TvStage.Downloading -> share * 0.45f
        is TvStage.Sending -> 0.45f + share * 0.5f
        TvStage.Installing -> 0.97f
        TvStage.Done -> 1f
        is TvStage.Failed -> 0f
    }

@get:StringRes
private val TvStage.words: Int
    get() = when (this) {
        TvStage.Connecting -> R.string.send_tv_connecting
        TvStage.Allow -> R.string.send_tv_allow
        is TvStage.Downloading -> R.string.send_tv_downloading
        is TvStage.Sending -> R.string.send_tv_sending
        TvStage.Installing -> R.string.send_tv_installing
        TvStage.Done -> R.string.send_tv_installed
        is TvStage.Failed -> trouble.words
    }

@get:StringRes
private val TvTrouble.words: Int
    get() = when (this) {
        TvTrouble.Away -> R.string.send_tv_fail_away
        TvTrouble.NotAllowed -> R.string.send_tv_fail_not_allowed
        TvTrouble.NeedsCode -> R.string.send_tv_fail_code
        TvTrouble.NoSpace -> R.string.send_tv_fail_space
        TvTrouble.WrongChip -> R.string.send_tv_fail_chip
        TvTrouble.OldAndroid -> R.string.send_tv_fail_old
        TvTrouble.OtherCopy -> R.string.send_tv_fail_copy
        TvTrouble.NewerThere -> R.string.send_tv_fail_newer
        TvTrouble.NoDownload -> R.string.send_tv_fail_download
        TvTrouble.Stopped, TvTrouble.Refused -> R.string.send_tv_fail_other
    }
