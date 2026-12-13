package com.opis365.viewer.ui.viewer

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ZoomOutMap
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.opis365.viewer.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt

@Stable
class ZoomState(
    val minScale: Float = 1f,
    val maxScale: Float = 5f,
    val doubleTapScale: Float = 2.4f,
    private val scope: CoroutineScope,
) {
    var scale by mutableFloatStateOf(1f)
        internal set
    var offsetX by mutableFloatStateOf(0f)
        internal set
    var offsetY by mutableFloatStateOf(0f)
        internal set
    internal var viewportSize = IntSize.Zero
    private var activeAnimJob: Job? = null

    val isZoomed: Boolean
        get() = scale > 1.03f

    fun updateTransform(zoomChange: Float, panChange: Offset, centroid: Offset = Offset.Zero): Offset {
        activeAnimJob?.cancel()
        activeAnimJob = null
        val prevScale = scale
        val nextScale = (prevScale * zoomChange).coerceIn(minScale, maxScale)
        val effectiveZoom = if (prevScale > 0f) nextScale / prevScale else 1f
        scale = nextScale

        if (nextScale <= 1.01f) {
            offsetX = 0f
            offsetY = 0f
            return Offset.Zero
        }

        val maxX = viewportSize.width * (nextScale - 1f) / 2f
        val maxY = viewportSize.height * (nextScale - 1f) / 2f

        // Zoom toward pinch centroid relative to center
        val center = Offset(viewportSize.width / 2f, viewportSize.height / 2f)
        val focalShift = if (centroid != Offset.Zero && abs(effectiveZoom - 1f) > 0.0005f) {
            (centroid - center) * (1f - effectiveZoom)
        } else {
            Offset.Zero
        }

        val rawX = offsetX * effectiveZoom + panChange.x + focalShift.x
        val rawY = offsetY * effectiveZoom + panChange.y + focalShift.y
        val clampedX = rawX.coerceIn(-maxX, maxX)
        val clampedY = rawY.coerceIn(-maxY, maxY)
        offsetX = clampedX
        offsetY = clampedY

        return Offset(rawX - clampedX, rawY - clampedY)
    }

    fun toggleDoubleTap(tapOffset: Offset) {
        activeAnimJob?.cancel()
        activeAnimJob = scope.launch {
            val target = if (scale > 1.15f) 1f else doubleTapScale.coerceIn(minScale, maxScale)
            val startScale = scale
            val startX = offsetX
            val startY = offsetY

            val center = Offset(viewportSize.width / 2f, viewportSize.height / 2f)
            val targetMaxX = viewportSize.width * (target - 1f) / 2f
            val targetMaxY = viewportSize.height * (target - 1f) / 2f
            val targetX = if (target <= 1.01f) 0f else {
                ((center.x - tapOffset.x) * (target - 1f)).coerceIn(-targetMaxX, targetMaxX)
            }
            val targetY = if (target <= 1.01f) 0f else {
                ((center.y - tapOffset.y) * (target - 1f)).coerceIn(-targetMaxY, targetMaxY)
            }

            val anim = Animatable(0f)
            anim.animateTo(1f) {
                val t = value
                scale = startScale + (target - startScale) * t
                offsetX = startX + (targetX - startX) * t
                offsetY = startY + (targetY - startY) * t
            }
        }
    }

    fun reset() {
        activeAnimJob?.cancel()
        activeAnimJob = scope.launch {
            val startScale = scale
            val startX = offsetX
            val startY = offsetY
            val anim = Animatable(0f)
            anim.animateTo(1f) {
                val t = value
                scale = startScale + (1f - startScale) * t
                offsetX = startX * (1f - t)
                offsetY = startY * (1f - t)
            }
        }
    }
}

@Composable
fun rememberZoomState(
    minScale: Float = 1f,
    maxScale: Float = 5f,
    doubleTapScale: Float = 2.4f,
): ZoomState {
    val scope = rememberCoroutineScope()
    return remember(minScale, maxScale, doubleTapScale) {
        ZoomState(
            minScale = minScale,
            maxScale = maxScale,
            doubleTapScale = doubleTapScale,
            scope = scope,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ZoomResetPill(
    scale: Float,
    onReset: () -> Unit,
    modifier: Modifier = Modifier,
    visible: Boolean = scale > 1.04f || scale < 0.96f,
) {
    AnimatedVisibility(
        visible = visible,
        enter = fadeIn(MaterialTheme.motionScheme.fastEffectsSpec()) +
            scaleIn(MaterialTheme.motionScheme.fastSpatialSpec(), initialScale = 0.84f),
        exit = fadeOut(MaterialTheme.motionScheme.fastEffectsSpec()) +
            scaleOut(MaterialTheme.motionScheme.fastSpatialSpec(), targetScale = 0.84f),
        modifier = modifier,
    ) {
        val percent = (scale * 100).roundToInt()
        val resetCd = stringResource(R.string.viewer_zoom_reset_cd, percent)
        Box(
            modifier = Modifier
                .defaultMinSize(minWidth = 48.dp)
                .heightIn(min = 48.dp)
                .clip(RoundedCornerShape(999.dp))
                .clickable(onClick = onReset)
                .semantics(mergeDescendants = true) {
                    role = Role.Button
                    contentDescription = resetCd
                },
            contentAlignment = Alignment.Center,
        ) {
            Surface(
                shape = RoundedCornerShape(999.dp),
                color = MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.94f),
                contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                tonalElevation = 4.dp,
                shadowElevation = 3.dp,
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.ZoomOutMap,
                        contentDescription = null,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = stringResource(R.string.viewer_zoom_reset_label, percent),
                        style = MaterialTheme.typography.labelMedium,
                        fontFamily = FontFamily.Monospace,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
            }
        }
    }
}

@Composable
fun ZoomableContainer(
    zoomState: ZoomState,
    modifier: Modifier = Modifier,
    allowPanWhenZoomed: Boolean = true,
    transformContent: Boolean = true,
    onSingleTap: (() -> Unit)? = null,
    onVerticalBoundaryPan: ((Float) -> Unit)? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val latestOnSingleTap by rememberUpdatedState(onSingleTap)
    val latestOnVerticalBoundaryPan by rememberUpdatedState(onVerticalBoundaryPan)

    Box(
        modifier = modifier
            .fillMaxSize()
            .onSizeChanged { zoomState.viewportSize = it }
            .pointerInput(zoomState, allowPanWhenZoomed) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                    var pinchActive = false
                    var dragSlopPassed = false
                    var totalPan = Offset.Zero

                    while (true) {
                        val event = awaitPointerEvent(pass = PointerEventPass.Initial)
                        val pressedCount = event.changes.count { it.pressed }
                        if (pressedCount == 0) break

                        val zoom = event.calculateZoom()
                        val pan = event.calculatePan()

                        if (pressedCount >= 2) {
                            pinchActive = true
                            val centroid = event.changes
                                .filter { it.pressed }
                                .fold(Offset.Zero) { acc, c -> acc + c.position } / pressedCount.toFloat()
                            zoomState.updateTransform(zoom, pan, centroid)
                            event.changes.forEach { if (it.positionChanged()) it.consume() }
                        } else if (!pinchActive && allowPanWhenZoomed && zoomState.isZoomed) {
                            totalPan += pan
                            if (!dragSlopPassed && totalPan.getDistance() > viewConfiguration.touchSlop) {
                                dragSlopPassed = true
                            }
                            if (dragSlopPassed && pan != Offset.Zero) {
                                val residual = zoomState.updateTransform(1f, pan)
                                if (abs(residual.y) > 0.25f) {
                                    latestOnVerticalBoundaryPan?.invoke(residual.y)
                                }
                                event.changes.forEach { if (it.positionChanged()) it.consume() }
                            }
                        }
                    }
                }
            }
            .pointerInput(zoomState) {
                detectTapGestures(
                    onTap = { latestOnSingleTap?.invoke() },
                    onDoubleTap = { offset -> zoomState.toggleDoubleTap(offset) },
                )
            },
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .then(
                    if (transformContent) {
                        Modifier.graphicsLayer {
                            scaleX = zoomState.scale
                            scaleY = zoomState.scale
                            translationX = zoomState.offsetX
                            translationY = zoomState.offsetY
                        }
                    } else {
                        Modifier
                    },
                ),
            content = content,
        )

        ZoomResetPill(
            scale = zoomState.scale,
            onReset = { zoomState.reset() },
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = 12.dp, end = 12.dp),
        )
    }
}
