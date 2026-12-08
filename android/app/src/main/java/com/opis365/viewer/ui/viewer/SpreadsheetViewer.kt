package com.opis365.viewer.ui.viewer

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.PrimaryScrollableTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.opis365.viewer.data.RustDocumentEngine
import com.opis365.viewer.data.SavedReadingPosition
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.opis_core.SheetMeta
import uniffi.opis_core.SheetSearchHit
import uniffi.opis_core.SpreadsheetHandle
import kotlin.math.max

private const val PAGE_CHUNK_SIZE = 120

@OptIn(ExperimentalMaterial3Api::class)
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
    val sheetMetas: List<SheetMeta> = remember(handle) { handle.sheetMetas() }
    val initialSheet = initialPosition.sheetIndex.coerceIn(0, (sheetMetas.size - 1).coerceAtLeast(0))
    var selectedSheet by remember(handle) { mutableIntStateOf(initialSheet) }
    val currentMeta = sheetMetas.getOrNull(selectedSheet)
    val totalRows = currentMeta?.rowCount?.toInt() ?: 0
    val colCount = (currentMeta?.columnCount?.toInt() ?: 0).coerceAtLeast(1)

    val rowCache = remember(handle, selectedSheet) { mutableStateMapOf<Int, List<String>>() }
    val colWidthBaseDp = remember(handle, selectedSheet) { mutableStateMapOf<Int, Float>() }
    val requestedChunks = remember(handle, selectedSheet) { mutableSetOf<Int>() }
    val hScroll = rememberScrollState()
    val listState = rememberLazyListState(
        initialFirstVisibleItemIndex = if (selectedSheet == initialSheet) initialPosition.pageOrRow.coerceAtLeast(0) else 0,
        initialFirstVisibleItemScrollOffset = if (selectedSheet == initialSheet) initialPosition.scrollOffset.coerceAtLeast(0) else 0,
    )
    val scope = rememberCoroutineScope()
    val zoomState = rememberZoomState(minScale = 0.7f, maxScale = 3.0f, doubleTapScale = 1.75f)

    var inspectedCell by remember { mutableStateOf<Triple<Int, Int, String>?>(null) }

    fun updateAutoFitWidths(rows: List<List<String>>) {
        for (row in rows) {
            row.forEachIndexed { colIdx, text ->
                val needed = (text.length.coerceAtMost(32) * 8.2f + 24f).coerceIn(76f, 260f)
                val existing = colWidthBaseDp[colIdx] ?: 76f
                if (needed > existing) {
                    colWidthBaseDp[colIdx] = needed
                }
            }
        }
    }

    fun colWidth(colIdx: Int): Dp {
        val base = colWidthBaseDp[colIdx] ?: 112f
        return (base * fontScale * zoomState.scale).dp
    }

    val rowHeightDp = (38f * fontScale * zoomState.scale).coerceIn(28f, 92f).dp
    val headerRowHeightDp = (34f * fontScale * zoomState.scale).coerceIn(26f, 80f).dp
    val rowIndexWidthDp = (54f * zoomState.scale).coerceIn(38f, 96f).dp
    val cellFontSp = (13f * fontScale * zoomState.scale).sp
    val labelFontSp = (12f * zoomState.scale).sp

    fun ensureChunkLoaded(rowIndex: Int) {
        val chunkStart = (rowIndex / PAGE_CHUNK_SIZE) * PAGE_CHUNK_SIZE
        if (chunkStart in requestedChunks) return
        requestedChunks += chunkStart
        scope.launch {
            runCatching {
                engine.fetchSheetRows(handle, selectedSheet, chunkStart.toLong(), PAGE_CHUNK_SIZE)
            }.onSuccess { chunk ->
                updateAutoFitWidths(chunk.rows)
                chunk.rows.forEachIndexed { offset, row ->
                    rowCache[chunkStart + offset] = row
                }
            }
        }
    }

    LaunchedEffect(selectedSheet, totalRows) {
        if (totalRows > 0) {
            ensureChunkLoaded(0)
        }
    }

    LaunchedEffect(selectedSheet, listState.firstVisibleItemIndex, listState.firstVisibleItemScrollOffset) {
        delay(250)
        onPositionChanged(
            SavedReadingPosition(
                pageOrRow = listState.firstVisibleItemIndex,
                scrollOffset = listState.firstVisibleItemScrollOffset,
                sheetIndex = selectedSheet,
            ),
        )
    }

    LaunchedEffect(activeSearchHit) {
        val hit = activeSearchHit ?: return@LaunchedEffect
        val targetSheet = hit.sheetIndex.toInt()
        if (targetSheet in sheetMetas.indices) {
            selectedSheet = targetSheet
            val maxRow = (sheetMetas[targetSheet].rowCount.toInt() - 1).coerceAtLeast(0)
            val targetRow = hit.row.toInt().coerceIn(0, maxRow)
            ensureChunkLoaded(targetRow)
            val scrollItem = max(0, targetRow - 1)
            listState.animateScrollToItem(scrollItem)
        }
    }

    Column(modifier = modifier.fillMaxSize()) {
        if (sheetMetas.size > 1) {
            PrimaryScrollableTabRow(
                selectedTabIndex = selectedSheet.coerceIn(0, sheetMetas.lastIndex),
                containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                edgePadding = 12.dp,
            ) {
                sheetMetas.forEachIndexed { idx, meta ->
                    Tab(
                        selected = selectedSheet == idx,
                        onClick = { selectedSheet = idx },
                        text = {
                            Text(
                                text = meta.name,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        },
                    )
                }
            }
        }

        if (totalRows == 0) {
            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                Text(
                    text = "This sheet is empty.",
                    style = MaterialTheme.typography.bodyLarge,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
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
                Column(modifier = Modifier.fillMaxSize()) {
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
                                    )
                                }
                            }
                        }
                    }

                    // Frozen Header Row (Row 0)
                    val frozenHeaderCells = rowCache[0]
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(MaterialTheme.colorScheme.surfaceContainer),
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
                                text = "1",
                                style = MaterialTheme.typography.labelSmall.copy(fontSize = labelFontSp),
                                fontWeight = FontWeight.Bold,
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                        Row(modifier = Modifier.horizontalScroll(hScroll)) {
                            for (c in 0 until colCount) {
                                val text = frozenHeaderCells?.getOrNull(c).orEmpty()
                                val isHit = activeSearchHit != null &&
                                    activeSearchHit.sheetIndex.toInt() == selectedSheet &&
                                    activeSearchHit.row.toInt() == 0 &&
                                    activeSearchHit.column.toInt() == c

                                Box(
                                    modifier = Modifier
                                        .width(colWidth(c))
                                        .height(rowHeightDp)
                                        .background(
                                            if (isHit) {
                                                MaterialTheme.colorScheme.secondaryContainer
                                            } else {
                                                Color.Transparent
                                            },
                                        )
                                        .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.8f))
                                        .clickable(enabled = text.isNotEmpty()) {
                                            inspectedCell = Triple(0, c, text)
                                        }
                                        .padding(horizontal = 8.dp),
                                    contentAlignment = Alignment.CenterStart,
                                ) {
                                    Text(
                                        text = text,
                                        style = MaterialTheme.typography.bodyMedium.copy(
                                            fontSize = cellFontSp,
                                            fontWeight = FontWeight.SemiBold,
                                        ),
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                    }
                    HorizontalDivider(thickness = 1.5.dp, color = MaterialTheme.colorScheme.outline)

                    val bodyRowCount = (totalRows - 1).coerceAtLeast(0)
                    LazyColumn(
                        state = listState,
                        modifier = Modifier.fillMaxSize(),
                        contentPadding = PaddingValues(bottom = 96.dp),
                    ) {
                        items(count = bodyRowCount, key = { it + 1 }) { offset ->
                            val rowIdx = offset + 1
                            ensureChunkLoaded(rowIdx)
                            if (rowIdx + 40 < totalRows) {
                                ensureChunkLoaded(rowIdx + 40)
                            }
                            val cells = rowCache[rowIdx]
                            val rowBg = if (rowIdx % 2 == 1) {
                                MaterialTheme.colorScheme.surfaceContainerLowest
                            } else {
                                Color.Transparent
                            }

                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .background(rowBg),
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
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                Row(modifier = Modifier.horizontalScroll(hScroll)) {
                                    for (c in 0 until colCount) {
                                        val text = cells?.getOrNull(c).orEmpty()
                                        val isHit = activeSearchHit != null &&
                                            activeSearchHit.sheetIndex.toInt() == selectedSheet &&
                                            activeSearchHit.row.toInt() == rowIdx &&
                                            activeSearchHit.column.toInt() == c

                                        Box(
                                            modifier = Modifier
                                                .width(colWidth(c))
                                                .height(rowHeightDp)
                                                .background(
                                                    if (isHit) {
                                                        MaterialTheme.colorScheme.secondaryContainer
                                                    } else {
                                                        Color.Transparent
                                                    },
                                                )
                                                .border(0.5.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f))
                                                .clickable(enabled = text.isNotEmpty()) {
                                                    inspectedCell = Triple(rowIdx, c, text)
                                                }
                                                .padding(horizontal = 8.dp),
                                            contentAlignment = Alignment.CenterStart,
                                        ) {
                                            Text(
                                                text = text,
                                                style = MaterialTheme.typography.bodyMedium.copy(
                                                    fontSize = cellFontSp,
                                                    fontWeight = if (isHit) FontWeight.SemiBold else FontWeight.Normal,
                                                    fontFamily = if (text.toDoubleOrNull() != null) FontFamily.Monospace else FontFamily.SansSerif,
                                                ),
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    inspectedCell?.let { (r, c, content) ->
        val ctx = LocalContext.current
        ModalBottomSheet(onDismissRequest = { inspectedCell = null }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp)
                    .padding(bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "Cell ${columnLabel(c)}${r + 1}",
                    style = MaterialTheme.typography.titleLarge,
                )
                Surface(
                    shape = MaterialTheme.shapes.small,
                    color = MaterialTheme.colorScheme.surfaceContainer,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = content,
                        style = MaterialTheme.typography.bodyLarge,
                        modifier = Modifier.padding(14.dp),
                    )
                }
                FilledTonalButton(
                    onClick = {
                        val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                        cm.setPrimaryClip(ClipData.newPlainText("Cell", content))
                        inspectedCell = null
                    },
                ) {
                    Icon(Icons.Outlined.ContentCopy, contentDescription = null)
                    Spacer(Modifier.width(8.dp))
                    Text("Copy value")
                }
            }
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
