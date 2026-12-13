package com.opis365.viewer.ui.viewer

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material3.Button
import androidx.compose.material3.ContainedLoadingIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.toColorInt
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
import uniffi.opis_core.CellAlign
import uniffi.opis_core.CellStyle
import uniffi.opis_core.CellVAlign
import uniffi.opis_core.SheetLayoutInfo
import uniffi.opis_core.SheetMeta
import uniffi.opis_core.SheetSearchHit
import uniffi.opis_core.SpreadsheetHandle
import uniffi.opis_core.StyledCell
import uniffi.opis_core.StyledRow
import kotlin.math.abs
import kotlin.math.max

private const val PAGE_CHUNK_SIZE = 120
private const val MAX_CACHED_SHEET_ROWS = 1200
private const val EVICT_TARGET_SHEET_ROWS = 960
private val RawSheetCanvasBg = Color(0xFFFFFFFF)
private val RawSheetInk = Color(0xFF111111)
private val RawGridline = Color(0xFFE2E8F0)
private val SearchHitFill = Color(0xFFFEF08A)
private val SearchHitBorder = Color(0xFFD97706)

private data class ParsedCellStyle(
    val raw: CellStyle,
    val bgColor: Color?,
    val fgColor: Color?,
    val borderTop: Color?,
    val borderRight: Color?,
    val borderBottom: Color?,
    val borderLeft: Color?,
)

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SpreadsheetViewer(
    handle: SpreadsheetHandle,
    engine: RustDocumentEngine,
    fontScale: Float,
    activeSearchHit: SheetSearchHit?,
    initialPosition: SavedReadingPosition,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var sheetMetas by remember(handle) { mutableStateOf<List<SheetMeta>?>(null) }
    var metasLoadError by remember(handle) { mutableStateOf(false) }

    LaunchedEffect(handle) {
        metasLoadError = false
        val loaded = withContext(Dispatchers.IO) {
            runCatching { handle.sheetMetas() }
        }
        loaded.onSuccess { metas ->
            sheetMetas = metas
        }.onFailure { err ->
            if (err is CancellationException) throw err
            metasLoadError = true
        }
    }

    if (metasLoadError) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ExpressiveVisualStateCard(
                visualResId = R.drawable.visual_viewer_error,
                title = stringResource(R.string.sheet_load_error_title),
                body = stringResource(R.string.sheet_load_error_body),
                visualSize = 164.dp,
                visualShape = MaterialShapes.SoftBurst.toShape(),
            )
        }
        return
    }

    val metas = sheetMetas
    if (metas == null) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ContainedLoadingIndicator()
        }
        return
    }

    if (metas.isEmpty()) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            ExpressiveVisualStateCard(
                visualResId = R.drawable.visual_no_matches,
                title = stringResource(R.string.sheet_no_sheets_title),
                body = stringResource(R.string.sheet_no_sheets_body),
                visualSize = 164.dp,
                visualShape = MaterialShapes.Clover4Leaf.toShape(),
            )
        }
        return
    }

    val initialSheet = initialPosition.sheetIndex.coerceIn(0, metas.lastIndex)
    var selectedSheet by remember(handle) { mutableIntStateOf(initialSheet) }
    var previousSheet by remember(handle) { mutableIntStateOf(initialSheet) }
    val currentMeta = metas.getOrNull(selectedSheet)
    val totalRows = currentMeta?.rowCount?.toInt() ?: 0
    val colCount = (currentMeta?.columnCount?.toInt() ?: 0).coerceAtLeast(1)

    var layoutInfo by remember(handle, selectedSheet) { mutableStateOf<SheetLayoutInfo?>(null) }
    val rowCache = remember(handle, selectedSheet) { mutableStateMapOf<Int, StyledRow>() }
    val colWidthBaseDp = remember(handle, selectedSheet) { mutableStateMapOf<Int, Float>() }
    val requestedChunks = remember(handle, selectedSheet) { mutableSetOf<Int>() }
    val hScroll = rememberScrollState()
    val listState = rememberLazyListState(
        initialFirstVisibleItemIndex = initialPosition.pageOrRow.coerceAtLeast(0),
        initialFirstVisibleItemScrollOffset = initialPosition.scrollOffset.coerceAtLeast(0),
    )
    val scope = rememberCoroutineScope()
    val zoomState = rememberZoomState(minScale = 0.7f, maxScale = 3.0f, doubleTapScale = 1.75f)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)

    var inspectedCell by remember { mutableStateOf<Triple<Int, Int, String>?>(null) }

    val parsedStyles = remember(layoutInfo) {
        layoutInfo?.styles.orEmpty().map { style ->
            ParsedCellStyle(
                raw = style,
                bgColor = parseHexColorOrNull(style.bgHex),
                fgColor = parseHexColorOrNull(style.fgHex),
                borderTop = parseHexColorOrNull(style.borderTop),
                borderRight = parseHexColorOrNull(style.borderRight),
                borderBottom = parseHexColorOrNull(style.borderBottom),
                borderLeft = parseHexColorOrNull(style.borderLeft),
            )
        }
    }

    val frozenCount = (layoutInfo?.frozenRows?.toInt() ?: 0).coerceIn(0, totalRows.coerceAtMost(8))

    fun updateAutoFitWidths(rows: List<StyledRow>, explicitWidths: List<Float>?) {
        for (row in rows) {
            row.cells.forEachIndexed { colIdx, cell ->
                if (cell.colSpan > 1u || cell.mergedHidden) return@forEachIndexed
                val explicit = explicitWidths?.getOrNull(colIdx) ?: 0f
                if (explicit > 0f) return@forEachIndexed
                val needed = (cell.text.length.coerceAtMost(32) * 8.2f + 24f).coerceIn(76f, 260f)
                val existing = colWidthBaseDp[colIdx] ?: 76f
                if (needed > existing) {
                    colWidthBaseDp[colIdx] = needed
                }
            }
        }
    }

    fun colWidth(colIdx: Int): Dp {
        val explicit = layoutInfo?.columnWidthsDp?.getOrNull(colIdx) ?: 0f
        val base = if (explicit > 0f) explicit else (colWidthBaseDp[colIdx] ?: 112f)
        return (base * fontScale * zoomState.scale).dp
    }

    fun rowHeightFor(rowIdx: Int): Dp {
        val rowPt = rowCache[rowIdx]?.heightPt ?: layoutInfo?.defaultRowHeightPt ?: 20f
        val baseDp = (rowPt * 1.45f).coerceIn(26f, 160f)
        return (baseDp * fontScale * zoomState.scale).coerceIn(24f, 240f).dp
    }

    val headerRowHeightDp = (34f * fontScale * zoomState.scale).coerceIn(26f, 80f).dp
    val rowIndexWidthDp = (54f * zoomState.scale).coerceIn(38f, 96f).dp
    val labelFontSp = (12f * zoomState.scale).sp

    fun evictDistantChunksIfNeeded(anchorRow: Int) {
        if (rowCache.size <= MAX_CACHED_SHEET_ROWS) return
        val chunksByDistance = rowCache.keys
            .map { (it / PAGE_CHUNK_SIZE) * PAGE_CHUNK_SIZE }
            .distinct()
            .sortedByDescending { abs(it + PAGE_CHUNK_SIZE / 2 - anchorRow) }
        for (chunkStart in chunksByDistance) {
            if (rowCache.size <= EVICT_TARGET_SHEET_ROWS) break
            if (chunkStart == 0 && frozenCount > 0) continue
            for (offset in 0 until PAGE_CHUNK_SIZE) {
                rowCache.remove(chunkStart + offset)
            }
            requestedChunks.remove(chunkStart)
        }
    }

    fun ensureChunkLoaded(rowIndex: Int, anchorRow: Int = rowIndex) {
        if (rowIndex < 0 || rowIndex >= totalRows) return
        val chunkStart = (rowIndex / PAGE_CHUNK_SIZE) * PAGE_CHUNK_SIZE
        if (chunkStart in requestedChunks) return
        requestedChunks += chunkStart
        val targetSheet = selectedSheet
        scope.launch {
            runCatching {
                engine.fetchStyledSheetRows(handle, targetSheet, chunkStart.toLong(), PAGE_CHUNK_SIZE)
            }.onSuccess { chunk ->
                if (targetSheet != selectedSheet) return@onSuccess
                updateAutoFitWidths(chunk.rows, layoutInfo?.columnWidthsDp)
                chunk.rows.forEachIndexed { offset, row ->
                    rowCache[chunkStart + offset] = row
                }
                evictDistantChunksIfNeeded(anchorRow)
            }.onFailure { err ->
                if (err is CancellationException) throw err
                if (targetSheet == selectedSheet) {
                    requestedChunks.remove(chunkStart)
                }
            }
        }
    }

    LaunchedEffect(selectedSheet) {
        if (selectedSheet != previousSheet) {
            previousSheet = selectedSheet
            hScroll.scrollTo(0)
            if (activeSearchHit?.sheetIndex?.toInt() != selectedSheet) {
                listState.scrollToItem(0, 0)
            }
        }
    }

    LaunchedEffect(selectedSheet, totalRows) {
        runCatching {
            engine.fetchSheetLayout(handle, selectedSheet)
        }.onSuccess { info ->
            layoutInfo = info
            info.columnWidthsDp.forEachIndexed { idx, w ->
                if (w > 0f) {
                    colWidthBaseDp[idx] = w
                }
            }
        }
        if (totalRows > 0) {
            ensureChunkLoaded(0, 0)
        }
    }

    LaunchedEffect(listState, selectedSheet, totalRows, frozenCount) {
        if (totalRows <= 0) return@LaunchedEffect
        snapshotFlow {
            val visible = listState.layoutInfo.visibleItemsInfo
            if (visible.isEmpty()) null else visible.first().index to visible.last().index
        }
            .distinctUntilChanged()
            .collect { range ->
                if (range == null) return@collect
                val firstRow = (range.first + frozenCount).coerceIn(0, totalRows - 1)
                val lastRow = (range.second + frozenCount).coerceIn(0, totalRows - 1)
                val centerRow = (firstRow + lastRow) / 2
                val prefetchEnd = (lastRow + 40).coerceAtMost(totalRows - 1)
                var r = (firstRow / PAGE_CHUNK_SIZE) * PAGE_CHUNK_SIZE
                while (r <= prefetchEnd) {
                    ensureChunkLoaded(r, centerRow)
                    r += PAGE_CHUNK_SIZE
                }
            }
    }

    LaunchedEffect(listState, selectedSheet) {
        snapshotFlow { listState.firstVisibleItemIndex to listState.firstVisibleItemScrollOffset }
            .collectLatest { (index, offset) ->
                delay(250)
                latestOnPositionChanged(
                    SavedReadingPosition(
                        pageOrRow = index,
                        scrollOffset = offset,
                        sheetIndex = selectedSheet,
                    ),
                )
            }
    }

    LaunchedEffect(activeSearchHit) {
        val hit = activeSearchHit ?: return@LaunchedEffect
        val targetSheet = hit.sheetIndex.toInt()
        if (targetSheet in metas.indices) {
            selectedSheet = targetSheet
            val maxRow = (metas[targetSheet].rowCount.toInt() - 1).coerceAtLeast(0)
            val targetRow = hit.row.toInt().coerceIn(0, maxRow)
            ensureChunkLoaded(targetRow, targetRow)
            val scrollItem = max(0, targetRow - frozenCount - 1)
            listState.animateScrollToItem(scrollItem)
        }
    }

    Column(modifier = modifier.fillMaxSize()) {
        if (metas.size > 1) {
            Surface(
                color = MaterialTheme.colorScheme.surfaceContainerLow,
                modifier = Modifier.fillMaxWidth(),
            ) {
                LazyRow(
                    modifier = Modifier.fillMaxWidth(),
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    itemsIndexed(metas) { idx, meta ->
                        val selected = selectedSheet == idx
                        val radius by animateDpAsState(
                            targetValue = if (selected) 24.dp else 12.dp,
                            animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
                            label = "sheetPillRadius",
                        )
                        val shape = RoundedCornerShape(radius)
                        Surface(
                            modifier = Modifier
                                .clip(shape)
                                .semantics { role = Role.Tab }
                                .clickable { selectedSheet = idx },
                            shape = shape,
                            color = if (selected) {
                                MaterialTheme.colorScheme.tertiaryContainer
                            } else {
                                MaterialTheme.colorScheme.surfaceContainerHigh
                            },
                            contentColor = if (selected) {
                                MaterialTheme.colorScheme.onTertiaryContainer
                            } else {
                                MaterialTheme.colorScheme.onSurfaceVariant
                            },
                        ) {
                            Text(
                                text = meta.name,
                                style = MaterialTheme.typography.labelLarge,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
            }
        }

        if (totalRows == 0) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                ExpressiveVisualStateCard(
                    visualResId = R.drawable.visual_no_matches,
                    title = stringResource(R.string.sheet_empty_title),
                    body = stringResource(R.string.sheet_empty_body),
                    visualSize = 156.dp,
                    visualShape = MaterialShapes.Clover4Leaf.toShape(),
                )
            }
        } else {
            ZoomableContainer(
                zoomState = zoomState,
                allowPanWhenZoomed = false,
                transformContent = false,
                onSingleTap = onToggleImmersive,
                modifier = Modifier.fillMaxSize(),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(RawSheetCanvasBg),
                ) {
                    // Sticky Column Header (A, B, C...)
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(MaterialTheme.colorScheme.surfaceContainerHigh),
                    ) {
                        Box(
                            modifier = Modifier
                                .width(rowIndexWidthDp)
                                .height(headerRowHeightDp)
                                .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = "#",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = labelFontSp),
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        Row(modifier = Modifier.horizontalScroll(hScroll)) {
                            for (c in 0 until colCount) {
                                Box(
                                    modifier = Modifier
                                        .width(colWidth(c))
                                        .height(headerRowHeightDp)
                                        .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        text = columnLabel(c),
                                        style = MaterialTheme.typography.labelMedium.copy(fontSize = labelFontSp),
                                        fontWeight = FontWeight.SemiBold,
                                        color = MaterialTheme.colorScheme.onSurface,
                                    )
                                }
                            }
                        }
                    }

                    // Frozen pane rows (only rendered if sheet defines frozen rows)
                    if (frozenCount > 0) {
                        for (r in 0 until frozenCount) {
                            SpreadsheetRowItem(
                                rowIdx = r,
                                row = rowCache[r],
                                colCount = colCount,
                                colWidth = ::colWidth,
                                rowHeightDp = rowHeightFor(r),
                                rowIndexWidthDp = rowIndexWidthDp,
                                labelFontSp = labelFontSp,
                                styles = parsedStyles,
                                selectedSheet = selectedSheet,
                                activeSearchHit = activeSearchHit,
                                hScroll = hScroll,
                                fontScale = fontScale,
                                zoomScale = zoomState.scale,
                                isFrozen = true,
                                onCellClick = { col, text -> inspectedCell = Triple(r, col, text) },
                            )
                        }
                        HorizontalDivider(thickness = 1.5.dp, color = Color(0xFF94A3B8))
                    }

                    val bodyRowCount = (totalRows - frozenCount).coerceAtLeast(0)
                    LazyColumn(
                        state = listState,
                        modifier = Modifier
                            .fillMaxSize()
                            .background(RawSheetCanvasBg),
                        contentPadding = PaddingValues(bottom = 96.dp),
                    ) {
                        items(count = bodyRowCount, key = { it + frozenCount }) { offset ->
                            val rowIdx = offset + frozenCount
                            SpreadsheetRowItem(
                                rowIdx = rowIdx,
                                row = rowCache[rowIdx],
                                colCount = colCount,
                                colWidth = ::colWidth,
                                rowHeightDp = rowHeightFor(rowIdx),
                                rowIndexWidthDp = rowIndexWidthDp,
                                labelFontSp = labelFontSp,
                                styles = parsedStyles,
                                selectedSheet = selectedSheet,
                                activeSearchHit = activeSearchHit,
                                hScroll = hScroll,
                                fontScale = fontScale,
                                zoomScale = zoomState.scale,
                                isFrozen = false,
                                onCellClick = { col, text -> inspectedCell = Triple(rowIdx, col, text) },
                            )
                        }
                    }
                }
            }
        }
    }

    inspectedCell?.let { (r, c, content) ->
        val ctx = LocalContext.current
        ModalBottomSheet(
            onDismissRequest = { inspectedCell = null },
            containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.tertiaryContainer,
                        contentColor = MaterialTheme.colorScheme.onTertiaryContainer,
                    ) {
                        Text(
                            text = "${columnLabel(c)}${r + 1}",
                            style = MaterialTheme.typography.labelLarge,
                            fontFamily = FontFamily.Monospace,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 5.dp),
                        )
                    }
                    Text(
                        text = stringResource(R.string.sheet_cell_label, "${columnLabel(c)}${r + 1}"),
                        style = MaterialTheme.typography.titleLarge,
                    )
                }
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLowest,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = content,
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.padding(16.dp),
                    )
                }
                Button(
                    onClick = {
                        val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                        cm.setPrimaryClip(ClipData.newPlainText("Cell", content))
                        inspectedCell = null
                    },
                    shape = CircleShape,
                    contentPadding = PaddingValues(vertical = 13.dp, horizontal = 20.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Icon(Icons.Outlined.ContentCopy, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.sheet_copy_value))
                }
            }
        }
    }
}

@Composable
private fun SpreadsheetRowItem(
    rowIdx: Int,
    row: StyledRow?,
    colCount: Int,
    colWidth: (Int) -> Dp,
    rowHeightDp: Dp,
    rowIndexWidthDp: Dp,
    labelFontSp: androidx.compose.ui.unit.TextUnit,
    styles: List<ParsedCellStyle>,
    selectedSheet: Int,
    activeSearchHit: SheetSearchHit?,
    hScroll: ScrollState,
    fontScale: Float,
    zoomScale: Float,
    isFrozen: Boolean,
    onCellClick: (col: Int, text: String) -> Unit,
) {
    val cells = row?.cells
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(RawSheetCanvasBg),
    ) {
        Box(
            modifier = Modifier
                .width(rowIndexWidthDp)
                .height(rowHeightDp)
                .background(MaterialTheme.colorScheme.surfaceContainerLow)
                .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "${rowIdx + 1}",
                style = MaterialTheme.typography.labelSmall.copy(fontSize = labelFontSp),
                fontWeight = if (isFrozen) FontWeight.Bold else FontWeight.Normal,
                color = if (isFrozen) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
            )
        }
        Row(modifier = Modifier.horizontalScroll(hScroll)) {
            var c = 0
            while (c < colCount) {
                val cell = cells?.getOrNull(c)
                val span = (cell?.colSpan?.toInt() ?: 1).coerceIn(1, colCount - c)
                var totalWidth = 0.dp
                for (sc in c until (c + span)) {
                    totalWidth += colWidth(sc)
                }
                val style = cell?.styleId?.toInt()?.let { styles.getOrNull(it) }
                val isHit = activeSearchHit != null &&
                    activeSearchHit.sheetIndex.toInt() == selectedSheet &&
                    activeSearchHit.row.toInt() == rowIdx &&
                    activeSearchHit.column.toInt() in c until (c + span)

                val colSnapshot = c
                SpreadsheetCellBox(
                    cell = cell,
                    style = style,
                    widthDp = totalWidth,
                    heightDp = rowHeightDp,
                    isHit = isHit,
                    fontScale = fontScale,
                    zoomScale = zoomScale,
                    onClick = {
                        val txt = cell?.text.orEmpty()
                        if (txt.isNotEmpty()) {
                            onCellClick(colSnapshot, txt)
                        }
                    },
                )
                c += span
            }
        }
    }
}

@Composable
private fun SpreadsheetCellBox(
    cell: StyledCell?,
    style: ParsedCellStyle?,
    widthDp: Dp,
    heightDp: Dp,
    isHit: Boolean,
    fontScale: Float,
    zoomScale: Float,
    onClick: () -> Unit,
) {
    val rawStyle = style?.raw
    val text = cell?.text.orEmpty()
    val mergedHidden = cell?.mergedHidden == true
    val bgColor = when {
        isHit -> SearchHitFill
        else -> style?.bgColor ?: RawSheetCanvasBg
    }
    val fgColor = style?.fgColor ?: RawSheetInk

    val topBorder = style?.borderTop
    val rightBorder = style?.borderRight
    val bottomBorder = style?.borderBottom
    val leftBorder = style?.borderLeft

    val boxAlignment = mapCellAlignment(rawStyle?.hAlign, rawStyle?.vAlign)
    val textAlign = when (rawStyle?.hAlign) {
        CellAlign.CENTER -> TextAlign.Center
        CellAlign.RIGHT -> TextAlign.End
        else -> TextAlign.Start
    }
    val basePt = rawStyle?.fontSizePt ?: 11f
    val fontSizeSp = (basePt * 1.15f * fontScale * zoomScale).coerceIn(9f, 44f).sp

    Box(
        modifier = Modifier
            .width(widthDp)
            .height(heightDp)
            .background(bgColor)
            .drawBehind {
                if (isHit) {
                    val stroke = 2.dp.toPx()
                    drawRect(
                        color = SearchHitBorder,
                        style = androidx.compose.ui.graphics.drawscope.Stroke(width = stroke),
                    )
                } else {
                    val w = size.width
                    val h = size.height
                    val defaultPx = 0.5.dp.toPx()
                    val customPx = 1.1.dp.toPx()

                    if (!mergedHidden) {
                        drawLine(
                            color = topBorder ?: RawGridline,
                            start = Offset(0f, 0f),
                            end = Offset(w, 0f),
                            strokeWidth = if (topBorder != null) customPx else defaultPx,
                        )
                    }
                    drawLine(
                        color = rightBorder ?: RawGridline,
                        start = Offset(w, 0f),
                        end = Offset(w, h),
                        strokeWidth = if (rightBorder != null) customPx else defaultPx,
                    )
                    drawLine(
                        color = bottomBorder ?: RawGridline,
                        start = Offset(0f, h),
                        end = Offset(w, h),
                        strokeWidth = if (bottomBorder != null) customPx else defaultPx,
                    )
                    drawLine(
                        color = leftBorder ?: RawGridline,
                        start = Offset(0f, 0f),
                        end = Offset(0f, h),
                        strokeWidth = if (leftBorder != null) customPx else defaultPx,
                    )
                }
            }
            .clickable(enabled = !mergedHidden && text.isNotEmpty(), onClick = onClick)
            .padding(horizontal = 6.dp, vertical = 3.dp),
        contentAlignment = boxAlignment,
    ) {
        if (!mergedHidden && text.isNotEmpty()) {
            val isNumericLike = rawStyle == null && text.toDoubleOrNull() != null
            Text(
                text = text,
                color = fgColor,
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontSize = fontSizeSp,
                    fontWeight = if (rawStyle?.bold == true || isHit) FontWeight.Bold else FontWeight.Normal,
                    fontStyle = if (rawStyle?.italic == true) FontStyle.Italic else FontStyle.Normal,
                    textDecoration = if (rawStyle?.underline == true) TextDecoration.Underline else TextDecoration.None,
                    textAlign = textAlign,
                    fontFamily = if (isNumericLike) FontFamily.Monospace else FontFamily.SansSerif,
                ),
                maxLines = if (rawStyle?.wrapText == true) 4 else 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

private fun parseHexColorOrNull(hex: String?): Color? {
    if (hex.isNullOrBlank()) return null
    return runCatching { Color(hex.toColorInt()) }.getOrNull()
}

private fun mapCellAlignment(h: CellAlign?, v: CellVAlign?): Alignment {
    val horiz = h ?: CellAlign.LEFT
    val vert = v ?: CellVAlign.MIDDLE
    return when (vert) {
        CellVAlign.TOP -> when (horiz) {
            CellAlign.LEFT -> Alignment.TopStart
            CellAlign.CENTER -> Alignment.TopCenter
            CellAlign.RIGHT -> Alignment.TopEnd
        }
        CellVAlign.MIDDLE -> when (horiz) {
            CellAlign.LEFT -> Alignment.CenterStart
            CellAlign.CENTER -> Alignment.Center
            CellAlign.RIGHT -> Alignment.CenterEnd
        }
        CellVAlign.BOTTOM -> when (horiz) {
            CellAlign.LEFT -> Alignment.BottomStart
            CellAlign.CENTER -> Alignment.BottomCenter
            CellAlign.RIGHT -> Alignment.BottomEnd
        }
    }
}

private fun columnLabel(index: Int): String {
    var n = index
    val sb = StringBuilder()
    while (n >= 0) {
        sb.append(('A' + (n % 26)))
        n = (n / 26) - 1
    }
    return sb.reverse().toString()
}
