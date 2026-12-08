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
import androidx.compose.foundation.gestures.detectTransformGestures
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
import androidx.compose.foundation.layout.navigationBarsPadding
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
import androidx.compose.material3.Slider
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidColorFilter
import androidx.compose.ui.graphics.asComposeColorFilter
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import uniffi.opis_core.OutlineItem
import uniffi.opis_core.PdfInfo
import java.io.File
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalMaterial3Api::class)
@Composable
fun PdfViewer(
    localPath: String,
    pdfInfo: PdfInfo,
    isDarkSurface: Boolean,
    invertInDark: Boolean,
    jumpToPageRequest: Pair<Int, Long>?,
    showOutlineSheet: Boolean,
    onDismissOutline: () -> Unit,
    onPageChanged: (currentPageZeroBased: Int, totalPages: Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    val renderMutex = remember(localPath) { Mutex() }

    val rendererHolder = remember(localPath) {
        runCatching {
            val pfd = ParcelFileDescriptor.open(File(localPath), ParcelFileDescriptor.MODE_READ_ONLY)
            val renderer = PdfRenderer(pfd)
            pfd to renderer
        }.getOrNull()
    }

    DisposableEffect(localPath) {
        onDispose {
            runCatching { rendererHolder?.second?.close() }
            runCatching { rendererHolder?.first?.close() }
        }
    }

    val pageCache = remember(localPath) {
        object : LruCache<Int, Bitmap>(6) {
            override fun entryRemoved(evicted: Boolean, key: Int, oldValue: Bitmap, newValue: Bitmap?) {
                // Let GC reclaim evicted bitmaps safely outside active draw frames
            }
        }
    }

    val pageCount = rendererHolder?.second?.pageCount ?: pdfInfo.pageCount.toInt()

    val currentPage by remember {
        derivedStateOf { listState.firstVisibleItemIndex.coerceIn(0, (pageCount - 1).coerceAtLeast(0)) }
    }

    LaunchedEffect(currentPage, pageCount) {
        onPageChanged(currentPage, pageCount)
    }

    LaunchedEffect(jumpToPageRequest) {
        val req = jumpToPageRequest ?: return@LaunchedEffect
        if (pageCount > 0) {
            listState.animateScrollToItem(req.first.coerceIn(0, pageCount - 1))
        }
    }

    var scale by remember { mutableFloatStateOf(1f) }
    var offsetX by remember { mutableFloatStateOf(0f) }
    var offsetY by remember { mutableFloatStateOf(0f) }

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

    if (rendererHolder == null) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(
                text = "Could not open this PDF for rendering.",
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.error,
            )
        }
        return
    }

    val pdfRenderer = rendererHolder.second

    BoxWithConstraints(
        modifier = modifier
            .fillMaxSize()
            .pointerInput(Unit) {
                detectTransformGestures { _, pan, zoom, _ ->
                    val newScale = (scale * zoom).coerceIn(1f, 3.5f)
                    scale = newScale
                    if (newScale > 1.02f) {
                        val maxX = size.width * (newScale - 1f) / 2f
                        val maxY = size.height * (newScale - 1f) / 2f
                        offsetX = (offsetX + pan.x).coerceIn(-maxX, maxX)
                        offsetY = (offsetY + pan.y).coerceIn(-maxY, maxY)
                    } else {
                        offsetX = 0f
                        offsetY = 0f
                    }
                }
            },
    ) {
        val targetWidthPx = with(LocalDensity.current) {
            (maxWidth.toPx() * 1.6f).roundToInt().coerceIn(720, 2200)
        }

        LazyColumn(
            state = listState,
            userScrollEnabled = scale <= 1.05f,
            contentPadding = PaddingValues(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 160.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                    translationX = offsetX
                    translationY = offsetY
                },
        ) {
            items(count = pageCount, key = { it }) { pageIdx ->
                PdfPageCard(
                    pageIndex = pageIdx,
                    pdfRenderer = pdfRenderer,
                    renderMutex = renderMutex,
                    cache = pageCache,
                    targetWidthPx = targetWidthPx,
                    colorFilter = invertColorFilter,
                )
            }
        }

        if (pageCount > 1) {
            Surface(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .navigationBarsPadding()
                    .padding(start = 20.dp, end = 20.dp, bottom = 84.dp),
                shape = RoundedCornerShape(20.dp),
                color = MaterialTheme.colorScheme.surfaceContainerHigh.copy(alpha = 0.96f),
                tonalElevation = 4.dp,
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = "${currentPage + 1} / $pageCount",
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Bold,
                    )
                    Slider(
                        value = currentPage.toFloat(),
                        onValueChange = { pos ->
                            val target = pos.roundToInt().coerceIn(0, pageCount - 1)
                            scope.launch { listState.scrollToItem(target) }
                        },
                        valueRange = 0f..(pageCount - 1).toFloat(),
                        modifier = Modifier.weight(1f),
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
    renderMutex: Mutex,
    cache: LruCache<Int, Bitmap>,
    targetWidthPx: Int,
    colorFilter: androidx.compose.ui.graphics.ColorFilter?,
) {
    var bitmap by remember(pageIndex, pdfRenderer) { mutableStateOf(cache.get(pageIndex)) }
    var aspectRatio by remember(pageIndex) { mutableFloatStateOf(0.77f) }

    LaunchedEffect(pageIndex, targetWidthPx) {
        val cached = cache.get(pageIndex)
        if (cached != null && !cached.isRecycled) {
            bitmap = cached
            aspectRatio = cached.width.toFloat() / cached.height.toFloat()
            return@LaunchedEffect
        }
        val rendered = withContext(Dispatchers.IO) {
            renderMutex.withLock {
                runCatching {
                    pdfRenderer.openPage(pageIndex).use { page ->
                        val ratio = page.width.toFloat() / page.height.toFloat().coerceAtLeast(1f)
                        val w = targetWidthPx
                        val h = (w / ratio).roundToInt().coerceAtLeast(1)
                        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                        bmp.eraseColor(android.graphics.Color.WHITE)
                        page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        cache.put(pageIndex, bmp)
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
