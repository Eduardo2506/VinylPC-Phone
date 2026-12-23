package com.mochyy.mochymusic.ui.screens.setup.onboarding

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.mochyy.mochymusic.ui.component.rememberResourcePainter
import kotlinx.coroutines.flow.first

private val MascotWidth = 124.dp
// both mascot pictures are 480 by 459
private const val MascotAspect = 459f / 480f
// a slow start and a long soft landing, so she rises in without a bounce
private val RiseEasing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)

/** mochy, [picture] being one of her drawings, gliding up a little in place as she fades in, her shoulders melting into the page */
@Composable
internal fun PoppingMascot(
    @DrawableRes picture: Int,
    entrance: () -> Float = { 1f },
    width: Dp = MascotWidth,
    modifier: Modifier = Modifier,
) {
    val pop = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        snapshotFlow { entrance() > 0.3f }.first { it }
        pop.animateTo(1f, tween(640, easing = RiseEasing))
    }
    Image(
        painter = rememberResourcePainter(picture),
        contentDescription = null,
        contentScale = ContentScale.Fit,
        modifier = modifier
            .size(width, width * MascotAspect)
            .graphicsLayer {
                val p = pop.value
                translationY = (1f - p) * 34.dp.toPx()
                alpha = p.coerceIn(0f, 1f)
                // the picture and its fade are two draws, faded together without an offscreen pass
                compositingStrategy = CompositingStrategy.ModulateAlpha
            }
            .drawWithCache {
                val fade = Brush.verticalGradient(0.66f to Color.Transparent, 1f to Onb.Page)
                onDrawWithContent {
                    drawContent()
                    drawRect(fade)
                }
            },
    )
}
