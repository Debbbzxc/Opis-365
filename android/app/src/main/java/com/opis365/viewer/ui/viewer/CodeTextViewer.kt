package com.opis365.viewer.ui.viewer

import androidx.compose.foundation.background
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.opis365.viewer.data.RustDocumentEngine
import kotlinx.coroutines.launch
import uniffi.opis_core.SyntaxKind
import uniffi.opis_core.TextHandle
import uniffi.opis_core.TextLine
import uniffi.opis_core.TextSearchHit

private const val TEXT_CHUNK_SIZE = 150

@Composable
fun CodeTextViewer(
    handle: TextHandle,
    engine: RustDocumentEngine,
    fontScale: Float,
    wrapLines: Boolean,
    searchQuery: String,
    activeSearchHit: TextSearchHit?,
    modifier: Modifier = Modifier,
) {
    val totalLines = remember(handle) { handle.totalLines().toInt() }
    val lineCache = remember(handle) { mutableStateMapOf<Int, TextLine>() }
    val requestedChunks = remember(handle) { mutableSetOf<Int>() }
    val listState = rememberLazyListState()
    val hScroll = rememberScrollState()
    val scope = rememberCoroutineScope()

    fun ensureChunkLoaded(lineZeroIdx: Int) {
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
            }
        }
    }

    LaunchedEffect(handle, totalLines) {
        if (totalLines > 0) ensureChunkLoaded(0)
    }

    LaunchedEffect(activeSearchHit) {
        val hit = activeSearchHit ?: return@LaunchedEffect
        val targetZero = (hit.lineNumber.toInt() - 1).coerceIn(0, (totalLines - 1).coerceAtLeast(0))
        ensureChunkLoaded(targetZero)
        listState.animateScrollToItem(targetZero)
    }

    val keyColor = MaterialTheme.colorScheme.primary
    val stringColor = MaterialTheme.colorScheme.tertiary
    val numberColor = MaterialTheme.colorScheme.secondary
    val tagColor = MaterialTheme.colorScheme.primary
    val commentColor = MaterialTheme.colorScheme.onSurfaceVariant
    val defaultColor = MaterialTheme.colorScheme.onSurface
    val matchBg = MaterialTheme.colorScheme.secondaryContainer

    SelectionContainer {
        Box(
            modifier = modifier
                .fillMaxSize()
                .then(if (wrapLines) Modifier else Modifier.horizontalScroll(hScroll)),
        ) {
            LazyColumn(
                state = listState,
                modifier = if (wrapLines) Modifier.fillMaxSize() else Modifier.fillMaxSize(),
                contentPadding = PaddingValues(top = 8.dp, bottom = 104.dp),
            ) {
                items(count = totalLines, key = { it }) { idx ->
                    ensureChunkLoaded(idx)
                    if (idx + 50 < totalLines) ensureChunkLoaded(idx + 50)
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
                            .padding(vertical = 2.dp, horizontal = 8.dp),
                    ) {
                        Text(
                            text = lineNumber.toString(),
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontFamily = FontFamily.Monospace,
                                fontSize = (11.5f * fontScale).sp,
                                lineHeight = (19f * fontScale).sp,
                            ),
                            color = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.65f),
                            textAlign = TextAlign.End,
                            modifier = Modifier
                                .width(46.dp)
                                .padding(end = 10.dp),
                        )
                        Text(
                            text = annotated,
                            style = MaterialTheme.typography.bodyMedium.copy(
                                fontFamily = FontFamily.Monospace,
                                fontSize = (13.5f * fontScale).sp,
                                lineHeight = (19f * fontScale).sp,
                            ),
                            softWrap = wrapLines,
                        )
                    }
                }
            }
        }
    }
}
