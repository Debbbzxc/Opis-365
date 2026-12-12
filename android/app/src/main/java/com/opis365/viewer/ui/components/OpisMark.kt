package com.opis365.viewer.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.opis365.viewer.R

/**
 * In-app vector render of the audited Opis 365 folio mark (256x256 geometric grid).
 */
@Composable
fun OpisBrandMark(
    modifier: Modifier = Modifier,
    size: Dp = 28.dp,
    primaryColor: Color = MaterialTheme.colorScheme.primary,
    accentColor: Color = MaterialTheme.colorScheme.secondary,
) {
    val brandDescription = stringResource(R.string.app_name)
    val rear = remember {
        Path().apply {
            moveTo(88f, 32f)
            lineTo(196f, 32f)
            cubicTo(209.25f, 32f, 220f, 42.75f, 220f, 56f)
            lineTo(220f, 164f)
            cubicTo(220f, 168.42f, 213f, 168.42f, 206f, 164f)
            lineTo(206f, 66f)
            cubicTo(206f, 58.27f, 199.73f, 52f, 192f, 52f)
            lineTo(88f, 52f)
            cubicTo(78f, 52f, 78f, 32f, 88f, 32f)
            close()
        }
    }
    val front = remember {
        Path().apply {
            fillType = PathFillType.EvenOdd
            moveTo(60f, 62f)
            lineTo(146f, 62f)
            lineTo(196f, 112f)
            lineTo(196f, 200f)
            cubicTo(196f, 213.25f, 185.25f, 224f, 172f, 224f)
            lineTo(60f, 224f)
            cubicTo(46.75f, 224f, 36f, 213.25f, 36f, 200f)
            lineTo(36f, 86f)
            cubicTo(36f, 72.75f, 46.75f, 62f, 60f, 62f)
            close()

            // Inner counter
            moveTo(82f, 96f)
            cubicTo(75.37f, 96f, 70f, 101.37f, 70f, 108f)
            lineTo(70f, 178f)
            cubicTo(70f, 184.63f, 75.37f, 190f, 82f, 190f)
            lineTo(150f, 190f)
            cubicTo(156.63f, 190f, 162f, 184.63f, 162f, 178f)
            lineTo(162f, 118f)
            lineTo(140f, 96f)
            close()
        }
    }

    Canvas(
        modifier = modifier
            .size(size)
            .semantics { contentDescription = brandDescription },
    ) {
        val s = this.size.minDimension / 256f
        scale(scale = s, pivot = androidx.compose.ui.geometry.Offset.Zero) {
            // Rear stacked folio tab (matches audited SVG geometry)
            drawPath(path = rear, color = accentColor)

            // Front folio O with chamfered corner and even-odd counter
            drawPath(path = front, color = primaryColor)
        }
    }
}
