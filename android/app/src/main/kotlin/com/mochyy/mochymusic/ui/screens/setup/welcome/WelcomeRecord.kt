package com.mochyy.mochymusic.ui.screens.setup.welcome

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.FloatState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate

private const val Grooves = 20
private const val DegreesPerSecond = 32f
private val RecordBlack = Color(0xFF0D0D0F)
private val RecordLabel = Color(0xFFFF5C4D)

@Composable
internal fun WelcomeRecord(seconds: FloatState, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val radius = size.minDimension / 2f
        drawCircle(RecordBlack, radius)
        repeat(Grooves) { index ->
            val groove = radius * (0.96f - 0.028f * index)
            drawCircle(Color.White.copy(alpha = if (index % 5 == 0) 0.16f else 0.07f), groove, style = Stroke(radius * 0.004f))
        }
        rotate(seconds.floatValue * DegreesPerSecond % 360f) {
            drawCircle(
                brush = Brush.sweepGradient(
                    0f to Color.Transparent,
                    0.10f to Color.White.copy(alpha = 0.20f),
                    0.20f to Color.Transparent,
                    0.50f to Color.Transparent,
                    0.60f to Color.White.copy(alpha = 0.20f),
                    0.70f to Color.Transparent,
                    1f to Color.Transparent,
                    center = center,
                ),
                radius = radius,
            )
            drawCircle(RecordLabel, radius * 0.36f)
            drawCircle(Color.White.copy(alpha = 0.4f), radius * 0.29f, style = Stroke(radius * 0.008f))
            drawCircle(Color.White.copy(alpha = 0.92f), radius * 0.035f, center + Offset(0f, -radius * 0.2f))
        }
        drawCircle(RecordBlack, radius * 0.055f)
        drawCircle(Color.White.copy(alpha = 0.32f), radius, style = Stroke(radius * 0.008f))
    }
}
