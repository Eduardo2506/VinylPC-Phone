package com.mochyy.mochymusic.ui.screens.recognize

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.navigation.NavController
import coil3.compose.AsyncImage
import com.mochyy.mochymusic.LocalPlayerAwareWindowInsets
import com.mochyy.mochymusic.LocalPlayerConnection
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.db.entities.RecognitionHistory
import com.mochyy.mochymusic.models.toMediaMetadata
import com.mochyy.mochymusic.playback.queues.YouTubeQueue
import com.mochyy.mochymusic.recognition.MusicRecognitionService
import com.mochyy.mochymusic.recognition.PhoneSound
import com.mochyy.mochymusic.ui.screens.search.SearchColors
import com.mochyy.mochymusic.ui.theme.CircleShape
import com.mochyy.mochymusic.ui.theme.RoundedCornerShape
import com.mochyy.mochymusic.ui.utils.stableStatusBars
import com.mochyy.mochymusic.viewmodels.HeardStage
import com.mochyy.mochymusic.viewmodels.RecognizeViewModel
import kotlin.math.sqrt

const val RecognizeRoute = "recognize"

@Composable
fun RecognizeScreen(navController: NavController, viewModel: RecognizeViewModel = hiltViewModel()) {
    val context = LocalContext.current
    val player = LocalPlayerConnection.current
    val stage by viewModel.stage.collectAsStateWithLifecycle()
    val before by viewModel.before.collectAsStateWithLifecycle()
    val liked by viewModel.liked.collectAsStateWithLifecycle()
    var refused by remember { mutableStateOf(false) }
    var resumes by remember { mutableStateOf(false) }

    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        refused = !granted
        if (granted) viewModel.listen()
    }
    val begin = {
        if (MusicRecognitionService.hasRecordPermission(context)) viewModel.listen() else ask.launch(Manifest.permission.RECORD_AUDIO)
    }
    LaunchedEffect(Unit) { if (stage == HeardStage.Resting) begin() }
    LaunchedEffect(stage, player) {
        val exo = player?.player ?: return@LaunchedEffect
        if (stage == HeardStage.Listening && exo.isPlaying) {
            resumes = true
            exo.pause()
        }
    }
    DisposableEffect(player) {
        onDispose {
            viewModel.stop()
            if (resumes) player?.player?.play()
        }
    }

    val top = WindowInsets.stableStatusBars.asPaddingValues().calculateTopPadding()
    val bottom = LocalPlayerAwareWindowInsets.current.asPaddingValues().calculateBottomPadding()
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            horizontalAlignment = Alignment.CenterHorizontally,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = top + 72.dp, bottom = bottom + 24.dp),
        ) {
            item(key = "stage") {
                AnimatedContent(
                    targetState = stage,
                    contentKey = { it is HeardStage.Named },
                    transitionSpec = { fadeIn(tween(320)) togetherWith fadeOut(tween(180)) },
                    label = "recognizeStage",
                ) { shown ->
                    if (shown is HeardStage.Named) {
                        NamedSong(
                            shown = shown,
                            liked = liked,
                            onPlay = {
                                shown.song?.let { song ->
                                    resumes = false
                                    player?.playQueue(YouTubeQueue.radio(song.toMediaMetadata()))
                                }
                            },
                            onLike = viewModel::toggleLike,
                            onAgain = begin,
                        )
                    } else {
                        Listener(shown, refused, viewModel, begin) { PhoneSound.begin(context) }
                    }
                }
            }
            if (before.isNotEmpty()) {
                item(key = "before") {
                    Text(
                        text = stringResource(R.string.recognize_before),
                        color = SearchColors.Primary,
                        fontSize = 18.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 34.dp, bottom = 8.dp),
                    )
                }
                items(before, key = { it.id }) { song ->
                    BeforeRow(song) {
                        song.youtubeVideoId?.let { id ->
                            resumes = false
                            player?.playQueue(YouTubeQueue.radio(id))
                        }
                    }
                }
            }
        }
        Box(
            modifier = Modifier
                .padding(start = 18.dp, top = top + 14.dp)
                .size(42.dp)
                .clip(CircleShape)
                .background(SearchColors.TileHigh)
                .clickable { navController.navigateUp() },
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                painter = painterResource(R.drawable.arrow_back),
                contentDescription = null,
                tint = SearchColors.Primary,
                modifier = Modifier.size(20.dp),
            )
        }
    }
}

@Composable
private fun Listener(stage: HeardStage, refused: Boolean, viewModel: RecognizeViewModel, onAgain: () -> Unit, onPhone: () -> Unit) {
    val context = LocalContext.current
    val phone = stage == HeardStage.PhoneWaiting || stage == HeardStage.PhoneListening
    val listening = stage == HeardStage.Listening || phone
    val (title, note) = when {
        stage == HeardStage.PhoneWaiting -> R.string.recognize_phone_waiting to R.string.recognize_phone_waiting_note
        stage == HeardStage.PhoneListening -> R.string.recognize_phone_listening to R.string.recognize_phone_listening_note
        stage == HeardStage.PhoneQuiet -> R.string.recognize_phone_quiet to R.string.recognize_phone_quiet_note
        refused -> R.string.recognize_no_mic to R.string.recognize_no_mic_note
        listening -> R.string.recognize_listening to R.string.recognize_listening_note
        stage == HeardStage.Unknown -> R.string.recognize_unknown to R.string.recognize_unknown_note
        stage == HeardStage.Deaf -> R.string.recognize_failed to R.string.recognize_failed_note
        stage == HeardStage.Offline -> R.string.recognize_offline to R.string.recognize_offline_note
        else -> R.string.recognize_title to R.string.recognize_listening_note
    }
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth().padding(horizontal = 28.dp)) {
        Record(listening, viewModel)
        Spacer(Modifier.height(18.dp))
        Text(stringResource(title), color = SearchColors.Primary, fontSize = 26.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center)
        Spacer(Modifier.height(8.dp))
        Text(stringResource(note), color = SearchColors.Secondary, fontSize = 15.sp, lineHeight = 21.sp, textAlign = TextAlign.Center)
        Spacer(Modifier.height(22.dp))
        when {
            phone -> Pill(R.string.recognize_microphone, R.drawable.mic, filled = false, onClick = onAgain)
            listening -> Spacer(Modifier.height(46.dp))
            else -> Pill(R.string.recognize_again, R.drawable.mic, filled = true, onClick = onAgain)
        }
        if (!phone && PhoneSound.works(context)) {
            Spacer(Modifier.height(10.dp))
            Pill(R.string.recognize_phone, R.drawable.smartphone, filled = false, onClick = onPhone)
        }
        if (phone && PhoneSound.canOfferTile()) {
            Spacer(Modifier.height(16.dp))
            Text(
                stringResource(R.string.recognize_phone_tile),
                color = SearchColors.Secondary,
                fontSize = 14.sp,
                textAlign = TextAlign.Center,
                modifier = Modifier.clip(CircleShape).clickable { PhoneSound.offerTile(context) }.padding(horizontal = 12.dp, vertical = 8.dp),
            )
        }
    }
}

@Composable
private fun Record(listening: Boolean, viewModel: RecognizeViewModel) {
    val raw by viewModel.level.collectAsStateWithLifecycle()
    val level by animateFloatAsState(if (listening) sqrt(raw * 7f).coerceAtMost(1f) else 0f, tween(140), label = "recognizeLevel")
    val turning = rememberInfiniteTransition(label = "recognizeRecord")
    val angle by turning.animateFloat(0f, 360f, infiniteRepeatable(tween(5200, easing = LinearEasing), RepeatMode.Restart), label = "recognizeSpin")
    val wave by turning.animateFloat(0f, 1f, infiniteRepeatable(tween(2900, easing = LinearEasing), RepeatMode.Restart), label = "recognizeWave")
    Canvas(Modifier.fillMaxWidth().height(300.dp)) {
        val middle = Offset(size.width / 2f, size.height / 2f)
        val base = 76.dp.toPx()
        if (listening) {
            repeat(4) { k ->
                val phase = (wave + k / 4f) % 1f
                drawCircle(
                    color = Color.White.copy(alpha = (1f - phase) * (1f - phase) * (0.18f + 0.5f * level)),
                    radius = base + (44.dp.toPx() + 28.dp.toPx() * level) * phase,
                    center = middle,
                    style = Stroke(2.dp.toPx()),
                )
            }
        }
        val r = base * (1f + 0.12f * level)
        val shade = Color(0xFF1B1B1D)
        drawCircle(Color.White, r, middle)
        val reach = r * 0.61f
        val turn = if (listening) angle else 0f
        for (from in floatArrayOf(180f, 0f)) {
            drawArc(
                color = shade,
                startAngle = from + turn,
                sweepAngle = 90f,
                useCenter = false,
                topLeft = Offset(middle.x - reach, middle.y - reach),
                size = Size(reach * 2f, reach * 2f),
                style = Stroke(r * 0.19f, cap = StrokeCap.Round),
            )
        }
        drawCircle(shade, r * 0.25f, middle)
        drawCircle(Color.White, r * 0.045f, middle)
    }
}

@Composable
private fun NamedSong(shown: HeardStage.Named, liked: Boolean, onPlay: () -> Unit, onLike: () -> Unit, onAgain: () -> Unit) {
    val result = shown.result
    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.fillMaxWidth().padding(horizontal = 28.dp)) {
        AsyncImage(
            model = result.coverArtHqUrl ?: result.coverArtUrl ?: shown.song?.thumbnail,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .widthIn(max = 270.dp)
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(26.dp))
                .background(SearchColors.TileHigh),
        )
        Spacer(Modifier.height(24.dp))
        Text(
            result.title,
            color = SearchColors.Primary,
            fontSize = 26.sp,
            lineHeight = 31.sp,
            fontWeight = FontWeight.Bold,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            listOfNotNull(result.artist, result.album?.takeIf { it != result.title }).joinToString(" · "),
            color = SearchColors.Secondary,
            fontSize = 15.sp,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(20.dp))
        if (shown.searching) {
            Text(stringResource(R.string.recognize_searching), color = SearchColors.Secondary, fontSize = 14.sp)
            Spacer(Modifier.height(12.dp))
        } else if (shown.song == null) {
            Text(stringResource(R.string.recognize_missing), color = SearchColors.Secondary, fontSize = 14.sp, textAlign = TextAlign.Center)
            Spacer(Modifier.height(12.dp))
        } else {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Pill(R.string.recognize_play, R.drawable.play, filled = true, onClick = onPlay)
                Pill(
                    if (liked) R.string.recognize_liked else R.string.recognize_like,
                    if (liked) R.drawable.favorite else R.drawable.favorite_border,
                    filled = false,
                    onClick = onLike,
                )
            }
            Spacer(Modifier.height(10.dp))
        }
        if (!shown.searching) Pill(R.string.recognize_other, R.drawable.mic, filled = false, onClick = onAgain)
    }
}

@Composable
private fun Pill(@StringRes label: Int, @DrawableRes glyph: Int, filled: Boolean, onClick: () -> Unit) {
    val ink = if (filled) Color.Black else SearchColors.Primary
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .height(46.dp)
            .clip(CircleShape)
            .background(if (filled) Color.White else SearchColors.TileHigh)
            .clickable(onClick = onClick)
            .padding(horizontal = 20.dp),
    ) {
        Icon(painterResource(glyph), contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
        Spacer(Modifier.width(9.dp))
        Text(stringResource(label), color = ink, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
    }
}

@Composable
private fun BeforeRow(song: RecognitionHistory, onClick: () -> Unit) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 24.dp, vertical = 8.dp),
    ) {
        AsyncImage(
            model = song.coverArtUrl ?: song.coverArtHqUrl,
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier.size(50.dp).clip(RoundedCornerShape(10.dp)).background(SearchColors.TileHigh),
        )
        Spacer(Modifier.width(14.dp))
        Column(Modifier.weight(1f)) {
            Text(song.title, color = SearchColors.Primary, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(song.artist, color = SearchColors.Secondary, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
