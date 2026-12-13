package com.opis365.viewer.ui.viewer

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.opis365.viewer.R
import com.opis365.viewer.data.RustDocumentEngine
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.ui.components.ExpressiveVisualStateCard
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.opis_core.SyntaxKind
import uniffi.opis_core.TextHandle
import uniffi.opis_core.TextLine
import uniffi.opis_core.TextSearchHit
import kotlin.math.abs

private const val TEXT_CHUNK_SIZE = 150
private const val MAX_CACHED_TEXT_LINES = 1500
private const val EVICT_TARGET_TEXT_LINES = 1200

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun CodeTextViewer(
    handle: TextHandle,
    engine: RustDocumentEngine,
    fontScale: Float,
    wrapLines: Boolean,
    searchQuery: String,
    activeSearchHit: TextSearchHit?,
    initialPosition: SavedReadingPosition,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var totalLines by remember(handle) { mutableStateOf<Int?>(null) }
    var loadError by remember(handle) { mutableStateOf(false) }

    LaunchedEffect(handle) {
        loadError = false
        val loaded = withContext(Dispatchers.IO) {
            runCatching { handle.totalLines().toInt() }
        }
        loaded.onSuccess { count ->
            totalLines = count.coerceAtLeast(0)
        }.onFailure { err ->
            if (err is CancellationException) throw err
            loadError = true
        }
    }

    if (loadError) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ExpressiveVisualStateCard(
                visualResId = R.drawable.visual_viewer_error,
                title = stringResource(R.string.code_load_error_title),
                body = stringResource(R.string.code_load_error_body),
                visualSize = 164.dp,
                visualShape = MaterialShapes.SoftBurst.toShape(),
            )
        }
        return
    }

    val lineCount = totalLines
    if (lineCount == null) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ContainedLoadingIndicator()
        }
        return
    }

    if (lineCount == 0) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ExpressiveVisualStateCard(
                visualResId = R.drawable.visual_no_matches,
                title = stringResource(R.string.code_empty_title),
                body = stringResource(R.string.code_empty_body),
                visualSize = 156.dp,
                visualShape = MaterialShapes.Gem.toShape(),
            )
        }
        return
    }

    val lineCache = remember(handle) { mutableStateMapOf<Int, TextLine>() }
    val requestedChunks = remember(handle) { mutableSetOf<Int>() }
    val safeStartLine = initialPosition.pageOrRow.coerceIn(0, (lineCount - 1).coerceAtLeast(0))
    val listState = rememberLazyListState(
        initialFirstVisibleItemIndex = safeStartLine,
        initialFirstVisibleItemScrollOffset = initialPosition.scrollOffset.coerceAtLeast(0),
    )
    val hScroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    val zoomState = rememberZoomState(minScale = 1f, maxScale = 4f, doubleTapScale = 2.0f)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)

    val gutterWidthDp = remember(lineCount, fontScale) {
        val digits = lineCount.coerceAtLeast(1).toString().length.coerceAtLeast(2)
        ((digits * 8.5f + 18f) * fontScale).coerceAtLeast(36f).dp
    }

    fun evictDistantChunksIfNeeded(anchorLine: Int) {
        if (lineCache.size <= MAX_CACHED_TEXT_LINES) return
        val chunksByDistance = lineCache.keys
            .map { (it / TEXT_CHUNK_SIZE) * TEXT_CHUNK_SIZE }
            .distinct()
            .sortedByDescending { abs(it + TEXT_CHUNK_SIZE / 2 - anchorLine) }
        for (chunkStart in chunksByDistance) {
            if (lineCache.size <= EVICT_TARGET_TEXT_LINES) break
            for (offset in 0 until TEXT_CHUNK_SIZE) {
                lineCache.remove(chunkStart + offset)
            }
            requestedChunks.remove(chunkStart)
        }
    }

    fun ensureChunkLoaded(lineZeroIdx: Int, anchorLine: Int = lineZeroIdx) {
        if (lineZeroIdx < 0 || lineZeroIdx >= lineCount) return
        val chunkStart = (lineZeroIdx / TEXT_CHUNK_SIZE) * TEXT_CHUNK_SIZE
        if (chunkStart in requestedChunks) return
        requestedChunks += chunkStart
        scope.launch {
            runCatching {
                engine.fetchTextLines(handle, chunkStart.toLong(), TEXT_CHUNK_SIZE)
            }.onSuccess { chunk ->
                chunk.lines.forEachIndexed { offset, line ->
                    lineCache[chunkStart + offset] = line
                }
                evictDistantChunksIfNeeded(anchorLine)
            }.onFailure { err ->
                if (err is CancellationException) throw err
                requestedChunks.remove(chunkStart)
            }
        }
    }

    LaunchedEffect(listState, handle, lineCount) {
        ensureChunkLoaded(safeStartLine, safeStartLine)
        snapshotFlow {
            val visible = listState.layoutInfo.visibleItemsInfo
            if (visible.isEmpty()) null else visible.first().index to visible.last().index
        }
            .distinctUntilChanged()
            .collect { range ->
                if (range == null) return@collect
                val firstLine = range.first.coerceIn(0, lineCount - 1)
                val lastLine = range.second.coerceIn(0, lineCount - 1)
                val centerLine = (firstLine + lastLine) / 2
                val prefetchEnd = (lastLine + 50).coerceAtMost(lineCount - 1)
                var l = (firstLine / TEXT_CHUNK_SIZE) * TEXT_CHUNK_SIZE
                while (l <= prefetchEnd) {
                    ensureChunkLoaded(l, centerLine)
                    l += TEXT_CHUNK_SIZE
                }
            }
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

    LaunchedEffect(activeSearchHit) {
        val hit = activeSearchHit ?: return@LaunchedEffect
        val targetZero = (hit.lineNumber.toInt() - 1).coerceIn(0, (lineCount - 1).coerceAtLeast(0))
        ensureChunkLoaded(targetZero, targetZero)
        listState.animateScrollToItem(targetZero)
    }

    val keyColor = MaterialTheme.colorScheme.primary
    val stringColor = MaterialTheme.colorScheme.tertiary
    val numberColor = MaterialTheme.colorScheme.secondary
    val tagColor = MaterialTheme.colorScheme.primary
    val commentColor = MaterialTheme.colorScheme.onSurfaceVariant
    val defaultColor = MaterialTheme.colorScheme.onSurface
    val matchBg = MaterialTheme.colorScheme.secondaryContainer

    ZoomableContainer(
        zoomState = zoomState,
        modifier = modifier.fillMaxSize(),
        onSingleTap = onToggleImmersive,
        onVerticalBoundaryPan = { residualY ->
            scope.launch { listState.scrollBy(-residualY) }
        },
    ) {
        SelectionContainer {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .then(if (wrapLines) Modifier else Modifier.horizontalScroll(hScroll)),
            ) {
                LazyColumn(
                    state = listState,
                    userScrollEnabled = !zoomState.isZoomed,
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(top = 8.dp, bottom = 104.dp),
                ) {
                    items(count = lineCount, key = { it }) { idx ->
                        val line = lineCache[idx]
                        val lineNumber = idx + 1
                        val isHitLine = activeSearchHit?.lineNumber?.toInt() == lineNumber

                        val annotated: AnnotatedString = remember(
                            line,
                            searchQuery,
                            isHitLine,
                            keyColor,
                            stringColor,
                            numberColor,
                            tagColor,
                            commentColor,
                            defaultColor,
                            matchBg,
                        ) {
                            buildAnnotatedString {
                                if (line != null) {
                                    for (span in line.spans) {
                                        val start = length
                                        append(span.text)
                                        val end = length
                                        val c = when (span.kind) {
                                            SyntaxKind.KEY -> keyColor
                                            SyntaxKind.STRING_LITERAL, SyntaxKind.ATTRIBUTE_VALUE -> stringColor
                                            SyntaxKind.NUMBER -> numberColor
                                            SyntaxKind.KEYWORD -> keyColor
                                            SyntaxKind.TAG -> tagColor
                                            SyntaxKind.ATTRIBUTE_NAME -> numberColor
                                            SyntaxKind.COMMENT -> commentColor
                                            SyntaxKind.PUNCTUATION -> commentColor
                                            SyntaxKind.NORMAL -> defaultColor
                                        }
                                        addStyle(
                                            SpanStyle(
                                                color = c,
                                                fontWeight = if (span.kind == SyntaxKind.KEY || span.kind == SyntaxKind.KEYWORD) {
                                                    FontWeight.SemiBold
                                                } else {
                                                    FontWeight.Normal
                                                },
                                            ),
                                            start,
                                            end,
                                        )
                                    }
                                    if (searchQuery.isNotBlank()) {
                                        val full = toString()
                                        val q = searchQuery.trim()
                                        var m = full.indexOf(q, ignoreCase = true)
                                        while (m >= 0) {
                                            addStyle(
                                                SpanStyle(background = matchBg, fontWeight = FontWeight.Bold),
                                                m,
                                                m + q.length,
                                            )
                                            m = full.indexOf(q, m + q.length, ignoreCase = true)
                                        }
                                    }
                                }
                            }
                        }

                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(
                                    if (isHitLine) {
                                        MaterialTheme.colorScheme.secondaryContainer.copy(alpha = 0.35f)
                                    } else {
                                        Color.Transparent
                                    },
                                )
                                .padding(vertical = 2.dp),
                        ) {
                            Text(
                                text = lineNumber.toString(),
                                style = MaterialTheme.typography.labelSmall.copy(
                                    fontFamily = FontFamily.Monospace,
                                    fontSize = (11.5f * fontScale).sp,
                                    lineHeight = (19f * fontScale).sp,
                                ),
                                color = if (isHitLine) {
                                    MaterialTheme.colorScheme.secondary
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f)
                                },
                                textAlign = TextAlign.End,
                                modifier = Modifier
                                    .width(gutterWidthDp)
                                    .background(MaterialTheme.colorScheme.surfaceContainerLow.copy(alpha = 0.7f))
                                    .padding(horizontal = 8.dp),
                            )
                            Text(
                                text = annotated,
                                style = MaterialTheme.typography.bodyMedium.copy(
                                    fontFamily = FontFamily.Monospace,
                                    fontSize = (13.5f * fontScale).sp,
                                    lineHeight = (19f * fontScale).sp,
                                ),
                                softWrap = wrapLines,
                                modifier = Modifier.padding(start = 10.dp, end = 12.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}
