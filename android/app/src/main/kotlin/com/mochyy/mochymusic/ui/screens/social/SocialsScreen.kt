package com.mochyy.mochymusic.ui.screens.social

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.navigation.compose.hiltViewModel
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.navigation.NavController
import com.mochyy.mochymusic.R
import com.mochyy.mochymusic.constants.SimulateForkKey
import com.mochyy.mochymusic.di.SocialsEntryPoint
import com.mochyy.mochymusic.modules.browser.StoreSignature
import com.mochyy.mochymusic.social.PeopleKind
import com.mochyy.mochymusic.social.SocialAccount
import com.mochyy.mochymusic.social.SocialProblem
import com.mochyy.mochymusic.ui.component.LocalMenuState
import com.mochyy.mochymusic.ui.component.showPasteTokenSheet
import com.mochyy.mochymusic.ui.component.TopToaster
import com.mochyy.mochymusic.ui.screens.audiolab.LabBackButton
import com.mochyy.mochymusic.ui.screens.profile.ProfileMorphState
import com.mochyy.mochymusic.ui.screens.profile.reveal
import com.mochyy.mochymusic.ui.screens.together.TogetherColors
import com.mochyy.mochymusic.ui.screens.together.showRoomSheet
import com.mochyy.mochymusic.ui.theme.RoundedCornerShape
import com.mochyy.mochymusic.ui.utils.stableStatusBars
import com.mochyy.mochymusic.utils.rememberPreference
import dagger.hilt.android.EntryPointAccessors
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

object SocialRoutes {
    const val Socials = "socials"
    const val Profile = "social_profile/{handle}"
    const val Edit = "social_profile_edit"
    const val People = "social_people/{handle}/{list}"
    const val PrivacyUrl = "https://mochy.fun/privacy.html"
    const val OfficialReleasesUrl = "https://github.com/realidkroo/Mochy-Music/releases"

    fun profile(handle: String) = "social_profile/${Uri.encode(handle)}"

    fun people(handle: String, kind: PeopleKind) = "social_people/${Uri.encode(handle)}/${kind.wire}"
}

@Composable
fun SocialsScreen(
    navController: NavController,
    onListenTogether: ((local: Boolean) -> Unit)? = null,
) = SocialsContent(
    navController = navController,
    onListenTogether = onListenTogether,
    onClose = null,
    morphState = null,
)

@Composable
internal fun SocialsContent(
    navController: NavController,
    onListenTogether: ((local: Boolean) -> Unit)? = null,
    onClose: (() -> Unit)? = null,
    morphState: ProfileMorphState? = null,
) {
    val context = LocalContext.current
    val menuState = LocalMenuState.current
    val activeRoom by remember(context) {
        EntryPointAccessors.fromApplication(context.applicationContext, SocialsEntryPoint::class.java).together()
    }.room.collectAsState()
    val top = WindowInsets.stableStatusBars.asPaddingValues().calculateTopPadding()
    val backAction: () -> Unit = onClose ?: { navController.navigateUp() }
    SocialPage(dots = false, transparent = morphState != null) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .widthIn(max = 560.dp)
                    .padding(start = 16.dp, end = 16.dp, top = top + 14.dp),
            ) {
                Box(morphState?.let { Modifier.reveal(it, row = 0) } ?: Modifier) {
                    LabBackButton(onBack = backAction)
                }
                Spacer(Modifier.height(30.dp))
                Box(morphState?.let { Modifier.reveal(it, row = 1) } ?: Modifier) {
                    SocialText(stringResource(R.string.together_title), 34.sp, weight = FontWeight.Bold, tracking = -0.04f)
                }
                Spacer(Modifier.height(10.dp))
                Box(morphState?.let { Modifier.reveal(it, row = 2) } ?: Modifier) {
                    SocialText(stringResource(R.string.together_local_hint), 14.sp, color = Color(0xFFB4B4BA), weight = FontWeight.Medium, maxLines = 3)
                }
                Spacer(Modifier.height(22.dp))
                Box(morphState?.let { Modifier.reveal(it, row = 3) } ?: Modifier) {
                    val liveRoom = activeRoom
                    if (liveRoom != null) {
                        ActiveRoomCard(room = liveRoom, myAvatarFallback = null, onClick = { menuState.showRoomSheet(navController) })
                    } else if (onListenTogether != null) {
                        SocialTile(R.drawable.connect_people, stringResource(R.string.together_open_local), { onListenTogether(true) }, Modifier.fillMaxWidth(), height = 70.dp)
                    }
                }
            }
        }
    }
}

internal fun problemText(problem: SocialProblem): Int = when (problem) {
    SocialProblem.Offline -> R.string.socials_offline
    SocialProblem.Discord -> R.string.socials_discord_failed
    SocialProblem.Server -> R.string.socials_server_failed
    SocialProblem.Unofficial -> R.string.socials_unofficial
}

internal fun openLink(context: android.content.Context, url: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
}
