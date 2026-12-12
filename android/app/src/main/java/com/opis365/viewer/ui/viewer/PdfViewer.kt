package com.opis365.viewer.ui.viewer

import android.graphics.Bitmap
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asComposeColorFilter
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.graphics.createBitmap
import com.opis365.viewer.data.SavedReadingPosition
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.opis_core.OutlineItem
import uniffi.opis_core.PdfInfo
import java.io.File
import kotlin.math.roundToInt
import kotlin.math.sqrt

private const val MAX_PDF_RENDER_PIXELS = 6_000_000L

private class PdfRendererGuard {
    var closed = false
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)
@Composable
fun PdfViewer(
    localPath: String,
    pdfInfo: PdfInfo,
    isDarkSurface: Boolean,
    invertInDark: Boolean,
    initialPosition: SavedReadingPosition,
    jumpToPageRequest: Pair<Int, Long>?,
    showOutlineSheet: Boolean,
    onDismissOutline: () -> Unit,
    onPageChanged: (currentPageZeroBased: Int, totalPages: Int) -> Unit,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scope = rememberCoroutineScope()
    val renderMutex = remember(localPath) { Mutex() }
    val rendererGuard = remember(localPath) { PdfRendererGuard() }
    var rendererHolder by remember(localPath) { mutableStateOf<Pair<ParcelFileDescriptor, PdfRenderer>?>(null) }
    var openFailed by remember(localPath) { mutableStateOf(false) }

    LaunchedEffect(localPath) {
        openFailed = false
        val opened = withContext(Dispatchers.IO) {
            var pfd: ParcelFileDescriptor? = null
            var renderer: PdfRenderer? = null
            try {
                val fd = ParcelFileDescriptor.open(File(localPath), ParcelFileDescriptor.MODE_READ_ONLY)
                pfd = fd
                val r = PdfRenderer(fd)
                renderer = r
                fd to r
            } catch (t: Throwable) {
                runCatching { renderer?.close() }
                runCatching { pfd?.close() }
                if (t is CancellationException) throw t
                null
            }
        }
        if (opened == null) {
            openFailed = true
            return@LaunchedEffect
        }
        val accepted = renderMutex.withLock {
            if (rendererGuard.closed) {
                false
            } else {
                rendererHolder = opened
                true
            }
        }
        if (!accepted) {
            withContext(Dispatchers.IO) {
                runCatching { opened.second.close() }
                runCatching { opened.first.close() }
            }
        }
    }

    DisposableEffect(localPath) {
        onDispose {
            val holderToClose = rendererHolder
            rendererHolder = null
            CoroutineScope(Dispatchers.IO).launch {
                renderMutex.withLock {
                    rendererGuard.closed = true
                    holderToClose?.let { (pfd, renderer) ->
                        runCatching { renderer.close() }
                        runCatching { pfd.close() }
                    }
                }
            }
        }
    }

    val pageCache = remember(localPath) {
        val maxKb = minOf(
            (Runtime.getRuntime().maxMemory() / 1024L / 8L).toInt(),
            64 * 1024,
        ).coerceAtLeast(8 * 1024)
        object : LruCache<String, Bitmap>(maxKb) {
            override fun sizeOf(key: String, value: Bitmap): Int {
                return (value.allocationByteCount / 1024).coerceAtLeast(1)
            }

            override fun entryRemoved(evicted: Boolean, key: String, oldValue: Bitmap, newValue: Bitmap?) {
                // Let GC reclaim evicted bitmaps safely outside active draw frames
            }
        }
    }

    val pageCount = rendererHolder?.second?.pageCount ?: pdfInfo.pageCount.toInt()
    val safeInitialPage = initialPosition.pageOrRow.coerceIn(0, (pageCount - 1).coerceAtLeast(0))
    val listState = rememberLazyListState(
        initialFirstVisibleItemIndex = safeInitialPage,
        initialFirstVisibleItemScrollOffset = initialPosition.scrollOffset.coerceAtLeast(0),
    )

    val currentPage by remember {
        derivedStateOf { listState.firstVisibleItemIndex.coerceIn(0, (pageCount - 1).coerceAtLeast(0)) }
    }

    val latestOnPageChanged by rememberUpdatedState(onPageChanged)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)

    LaunchedEffect(currentPage, pageCount) {
        latestOnPageChanged(currentPage, pageCount)
    }

    LaunchedEffect(listState) {
        snapshotFlow { listState.firstVisibleItemIndex to listState.firstVisibleItemScrollOffset }
            .collectLatest { (index, offset) ->
                delay(250)
                latestOnPositionChanged(
                    SavedReadingPosition(
                        pageOrRow = index,
                        scrollOffset = offset,
                    ),
                )
            }
    }

    LaunchedEffect(jumpToPageRequest) {
        val req = jumpToPageRequest ?: return@LaunchedEffect
        if (pageCount > 0) {
            listState.animateScrollToItem(req.first.coerceIn(0, pageCount - 1))
        }
    }

    val zoomState = rememberZoomState(minScale = 1f, maxScale = 5f, doubleTapScale = 2.5f)
    var renderBucket by remember { mutableFloatStateOf(1f) }
    LaunchedEffect(zoomState.scale) {
        delay(220)
        renderBucket = when {
            zoomState.scale >= 3.3f -> 3.5f
            zoomState.scale >= 2.1f -> 2.5f
            zoomState.scale >= 1.35f -> 1.75f
            else -> 1f
        }
    }

    val invertColorFilter = remember(isDarkSurface, invertInDark) {
        if (isDarkSurface && invertInDark) {
            val matrix = ColorMatrix(
                floatArrayOf(
                    -0.92f, 0f, 0f, 0f, 238f,
                    0f, -0.92f, 0f, 0f, 234f,
                    0f, 0f, -0.92f, 0f, 226f,
                    0f, 0f, 0f, 1f, 0f,
                ),
            )
            ColorMatrixColorFilter(matrix).asComposeColorFilter()
        } else {
            null
        }
    }

    if (openFailed) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(
                text = "Could not open this PDF for rendering.",
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.error,
            )
        }
        return
    }

    val holder = rendererHolder
    if (holder == null) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            LoadingIndicator()
        }
        return
    }

    val pdfRenderer = holder.second
    val deskBgColor = if (isDarkSurface) Color(0xFF141414) else Color(0xFFE6E3DC)

    BoxWithConstraints(
        modifier = modifier
            .fillMaxSize()
            .background(deskBgColor),
    ) {
        val baseWidthPx = with(LocalDensity.current) { maxWidth.toPx() * 1.35f }
        val targetWidthPx = (baseWidthPx * renderBucket).roundToInt().coerceIn(720, 3200)

        ZoomableContainer(
            zoomState = zoomState,
            onSingleTap = onToggleImmersive,
            onVerticalBoundaryPan = { residualY ->
                scope.launch { listState.scrollBy(-residualY) }
            },
        ) {
            LazyColumn(
                state = listState,
                userScrollEnabled = !zoomState.isZoomed,
                contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 104.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.fillMaxSize(),
            ) {
                items(count = pageCount, key = { it }) { pageIdx ->
                    PdfPageCard(
                        pageIndex = pageIdx,
                        pdfRenderer = pdfRenderer,
                        rendererGuard = rendererGuard,
                        renderMutex = renderMutex,
                        cache = pageCache,
                        targetWidthPx = targetWidthPx,
                        colorFilter = invertColorFilter,
                    )
                }
            }
        }
    }

    if (showOutlineSheet) {
        ModalBottomSheet(onDismissRequest = onDismissOutline) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp)
                    .padding(bottom = 28.dp),
            ) {
                Text("Document outline", style = MaterialTheme.typography.headlineSmall)
                Spacer(Modifier.height(12.dp))
                if (pdfInfo.outline.isEmpty()) {
                    Text(
                        text = "This PDF does not contain bookmarks.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    LazyColumn(modifier = Modifier.height(320.dp)) {
                        items(pdfInfo.outline) { item ->
                            OutlineRow(
                                item = item,
                                subtitle = "Page ${item.targetIndex + 1u}",
                                onClick = {
                                    onDismissOutline()
                                    scope.launch {
                                        listState.animateScrollToItem(
                                            item.targetIndex.toInt().coerceIn(0, (pageCount - 1).coerceAtLeast(0)),
                                        )
                                    }
                                },
                            )
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.4f))
                        }
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PdfPageCard(
    pageIndex: Int,
    pdfRenderer: PdfRenderer,
    rendererGuard: PdfRendererGuard,
    renderMutex: Mutex,
    cache: LruCache<String, Bitmap>,
    targetWidthPx: Int,
    colorFilter: androidx.compose.ui.graphics.ColorFilter?,
) {
    val cacheKey = "$pageIndex@$targetWidthPx"
    var bitmap by remember(pageIndex, pdfRenderer) { mutableStateOf(cache.get(cacheKey)) }
    var aspectRatio by remember(pageIndex) { mutableFloatStateOf(0.77f) }

    LaunchedEffect(pageIndex, targetWidthPx) {
        val cached = cache.get(cacheKey)
        if (cached != null && !cached.isRecycled) {
            bitmap = cached
            aspectRatio = cached.width.toFloat() / cached.height.toFloat()
            return@LaunchedEffect
        }
        val rendered = withContext(Dispatchers.IO) {
            renderMutex.withLock {
                if (rendererGuard.closed) return@withLock null
                runCatching {
                    pdfRenderer.openPage(pageIndex).use { page ->
                        val ratio = page.width.toFloat() / page.height.toFloat().coerceAtLeast(1f)
                        var w = targetWidthPx.coerceAtLeast(1)
                        var h = (w / ratio).roundToInt().coerceAtLeast(1)
                        val pixels = w.toLong() * h.toLong()
                        if (pixels > MAX_PDF_RENDER_PIXELS) {
                            val scale = sqrt(MAX_PDF_RENDER_PIXELS.toDouble() / pixels.toDouble())
                            w = (w * scale).roundToInt().coerceAtLeast(1)
                            h = (h * scale).roundToInt().coerceAtLeast(1)
                        }
                        val bmp = createBitmap(w, h)
                        bmp.eraseColor(android.graphics.Color.WHITE)
                        page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        cache.put(cacheKey, bmp)
                        bmp to ratio
                    }
                }.getOrNull()
            }
        }
        if (rendered != null) {
            bitmap = rendered.first
            aspectRatio = rendered.second
        }
    }

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .aspectRatio(aspectRatio)
            .clip(RoundedCornerShape(10.dp)),
        color = Color.White,
        tonalElevation = 1.dp,
        shadowElevation = 2.dp,
    ) {
        val bmp = bitmap
        if (bmp != null && !bmp.isRecycled) {
            Image(
                bitmap = bmp.asImageBitmap(),
                contentDescription = "Page ${pageIndex + 1}",
                contentScale = ContentScale.FillWidth,
                colorFilter = colorFilter,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(MaterialTheme.colorScheme.surfaceContainerLow),
                contentAlignment = Alignment.Center,
            ) {
                LoadingIndicator()
            }
        }
    }
}

@Composable
fun OutlineRow(
    item: OutlineItem,
    subtitle: String,
    onClick: () -> Unit,
) {
    val indent = ((item.level.toInt() - 1).coerceIn(0, 4) * 14).dp
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(start = indent, top = 12.dp, bottom = 12.dp, end = 4.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = item.title,
            style = MaterialTheme.typography.bodyLarge,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(end = 12.dp),
        )
        Text(
            text = subtitle,
            style = MaterialTheme.typography.labelSmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
