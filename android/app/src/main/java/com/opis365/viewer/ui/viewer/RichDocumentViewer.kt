package com.opis365.viewer.ui.viewer

import androidx.core.net.toUri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.scrollBy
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.FormatQuote
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.LinkInteractionListener
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.toColorInt
import coil.compose.AsyncImage
import com.opis365.viewer.R
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.ui.components.ExpressiveOutlineSheet
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.launch
import uniffi.opis_core.DocBlock
import uniffi.opis_core.TextRun
import uniffi.opis_core.WordDocument
import java.io.File

private val ALLOWED_LINK_SCHEMES = setOf("http", "https", "mailto")

@Composable
fun RichDocumentViewer(
    document: WordDocument,
    fontScale: Float,
    searchQuery: String,
    activeMatchBlockIndex: Int?,
    initialPosition: SavedReadingPosition,
    showOutlineSheet: Boolean,
    onDismissOutline: () -> Unit,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val safeStartIdx = initialPosition.pageOrRow.coerceIn(0, (document.blocks.size - 1).coerceAtLeast(0))
    val listState = rememberLazyListState(
        initialFirstVisibleItemIndex = safeStartIdx,
        initialFirstVisibleItemScrollOffset = initialPosition.scrollOffset.coerceAtLeast(0),
    )
    val scope = rememberCoroutineScope()
    val zoomState = rememberZoomState(minScale = 1f, maxScale = 4f, doubleTapScale = 2.1f)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)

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

    LaunchedEffect(activeMatchBlockIndex) {
        val target = activeMatchBlockIndex ?: return@LaunchedEffect
        if (target in document.blocks.indices) {
            listState.animateScrollToItem(target)
        }
    }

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
                modifier = Modifier.fillMaxSize(),
                contentAlignment = Alignment.TopCenter,
            ) {
                LazyColumn(
                    state = listState,
                    userScrollEnabled = !zoomState.isZoomed,
                    modifier = Modifier
                        .fillMaxSize()
                        .widthIn(max = 720.dp),
                    contentPadding = PaddingValues(start = 20.dp, end = 20.dp, top = 16.dp, bottom = 104.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    itemsIndexed(document.blocks) { index, block ->
                        val isFocused = activeMatchBlockIndex == index
                        RenderDocBlock(
                            block = block,
                            fontScale = fontScale,
                            searchQuery = searchQuery,
                            isFocusedMatch = isFocused,
                        )
                    }
                }
            }
        }
    }

    if (showOutlineSheet) {
        ExpressiveOutlineSheet(
            title = stringResource(R.string.outline_title_headings),
            emptyMessage = stringResource(R.string.outline_empty_doc),
            items = document.outline,
            subtitleForItem = { item -> "H${item.level}" },
            onItemClick = { item ->
                onDismissOutline()
                scope.launch {
                    listState.animateScrollToItem(
                        item.targetIndex.toInt().coerceIn(0, (document.blocks.size - 1).coerceAtLeast(0)),
                    )
                }
            },
            onDismiss = onDismissOutline,
        )
    }
}

@Composable
fun RenderDocBlock(
    block: DocBlock,
    fontScale: Float,
    searchQuery: String,
    isFocusedMatch: Boolean = false,
) {
    val highlightBg = if (isFocusedMatch) {
        MaterialTheme.colorScheme.secondaryContainer
    } else {
        MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.6f)
    }

    when (block) {
        is DocBlock.Heading -> {
            val baseSize = when (block.level.toInt()) {
                1 -> 26f
                2 -> 22f
                3 -> 19f
                else -> 17f
            }
            val style = MaterialTheme.typography.headlineSmall.copy(
                fontSize = (baseSize * fontScale).sp,
                lineHeight = ((baseSize + 7f) * fontScale).sp,
                fontWeight = FontWeight.SemiBold,
            )
            StyledRunsText(
                runs = block.runs,
                baseStyle = style,
                searchQuery = searchQuery,
                highlightColor = highlightBg,
                modifier = Modifier.padding(top = 8.dp, bottom = 2.dp),
            )
        }

        is DocBlock.Paragraph -> {
            val style = MaterialTheme.typography.bodyLarge.copy(
                fontSize = (16f * fontScale).sp,
                lineHeight = (25f * fontScale).sp,
            )
            StyledRunsText(
                runs = block.runs,
                baseStyle = style,
                searchQuery = searchQuery,
                highlightColor = highlightBg,
            )
        }

        is DocBlock.ListItem -> {
            val style = MaterialTheme.typography.bodyLarge.copy(
                fontSize = (16f * fontScale).sp,
                lineHeight = (24f * fontScale).sp,
            )
            val prefix = if (block.ordered) "${block.index}." else "•"
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = (block.depth.toInt().coerceIn(0, 4) * 16).dp),
                verticalAlignment = Alignment.Top,
            ) {
                Text(
                    text = prefix,
                    style = style.copy(fontWeight = FontWeight.SemiBold),
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.width(22.dp),
                )
                StyledRunsText(
                    runs = block.runs,
                    baseStyle = style,
                    searchQuery = searchQuery,
                    highlightColor = highlightBg,
                    modifier = Modifier.weight(1f),
                )
            }
        }

        is DocBlock.Quote -> {
            val style = MaterialTheme.typography.bodyLarge.copy(
                fontSize = (16f * fontScale).sp,
                lineHeight = (24f * fontScale).sp,
                fontStyle = FontStyle.Italic,
            )
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(18.dp),
                color = MaterialTheme.colorScheme.surfaceContainerLow,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)),
            ) {
                Row(
                    modifier = Modifier.padding(14.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.Top,
                ) {
                    Surface(
                        modifier = Modifier.size(32.dp),
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.secondaryContainer,
                        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = Icons.Outlined.FormatQuote,
                                contentDescription = null,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                    }
                    StyledRunsText(
                        runs = block.runs,
                        baseStyle = style,
                        searchQuery = searchQuery,
                        highlightColor = highlightBg,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        is DocBlock.CodeBlock -> {
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(18.dp),
                color = MaterialTheme.colorScheme.surfaceContainer,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f)),
            ) {
                Column(modifier = Modifier.padding(14.dp)) {
                    block.language?.let { lang ->
                        Surface(
                            shape = CircleShape,
                            color = MaterialTheme.colorScheme.primaryContainer,
                            contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier.padding(bottom = 8.dp),
                        ) {
                            Text(
                                text = lang,
                                style = MaterialTheme.typography.labelSmall,
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 3.dp),
                            )
                        }
                    }
                    Text(
                        text = block.code,
                        style = MaterialTheme.typography.bodyMedium.copy(
                            fontFamily = FontFamily.Monospace,
                            fontSize = (13.5f * fontScale).sp,
                            lineHeight = (20f * fontScale).sp,
                        ),
                        modifier = Modifier.horizontalScroll(rememberScrollState()),
                    )
                }
            }
        }

        is DocBlock.Table -> {
            val scroll = rememberScrollState()
            Surface(
                shape = RoundedCornerShape(18.dp),
                color = MaterialTheme.colorScheme.surfaceContainerLowest,
                border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.75f)),
            ) {
                Column(modifier = Modifier.horizontalScroll(scroll)) {
                    if (block.headers.isNotEmpty()) {
                        Row(
                            modifier = Modifier
                                .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                                .padding(vertical = 8.dp),
                        ) {
                            block.headers.forEach { header ->
                                Text(
                                    text = header,
                                    style = MaterialTheme.typography.labelLarge.copy(
                                        fontSize = (13.5f * fontScale).sp,
                                    ),
                                    modifier = Modifier
                                        .width(148.dp)
                                        .padding(horizontal = 12.dp),
                                )
                            }
                        }
                        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                    }
                    block.rows.forEachIndexed { idx, row ->
                        Row(
                            modifier = Modifier
                                .background(
                                    if (idx % 2 == 1) {
                                        MaterialTheme.colorScheme.surfaceContainerLow
                                    } else {
                                        Color.Transparent
                                    },
                                )
                                .padding(vertical = 8.dp),
                        ) {
                            row.cells.forEach { cell ->
                                Text(
                                    text = cell,
                                    style = MaterialTheme.typography.bodyMedium.copy(
                                        fontSize = (13.5f * fontScale).sp,
                                    ),
                                    modifier = Modifier
                                        .width(148.dp)
                                        .padding(horizontal = 12.dp),
                                )
                            }
                        }
                        if (idx < block.rows.lastIndex) {
                            HorizontalDivider(
                                color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f),
                            )
                        }
                    }
                }
            }
        }

        is DocBlock.Image -> {
            val file = remember(block.filePath) { File(block.filePath) }
            if (file.exists()) {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    AsyncImage(
                        model = file,
                        contentDescription = block.caption ?: "Embedded document image",
                        contentScale = ContentScale.Fit,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(MaterialTheme.shapes.small),
                    )
                    block.caption?.let { cap ->
                        Spacer(Modifier.height(4.dp))
                        Text(
                            text = cap,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }

        DocBlock.Divider -> {
            HorizontalDivider(
                modifier = Modifier.padding(vertical = 8.dp),
                color = MaterialTheme.colorScheme.outlineVariant,
            )
        }
    }
}

@Composable
private fun StyledRunsText(
    runs: List<TextRun>,
    baseStyle: TextStyle,
    searchQuery: String,
    highlightColor: Color,
    modifier: Modifier = Modifier,
) {
    val uriHandler = LocalUriHandler.current
    val linkColor = MaterialTheme.colorScheme.primary
    val codeBg = MaterialTheme.colorScheme.surfaceContainerHigh
    val defaultTextColor = MaterialTheme.colorScheme.onSurface

    val linkListener = remember(uriHandler) {
        LinkInteractionListener { annotation ->
            val url = (annotation as? LinkAnnotation.Url)?.url?.trim() ?: return@LinkInteractionListener
            val scheme = runCatching { url.toUri().scheme?.lowercase() }.getOrNull()
            if (scheme in ALLOWED_LINK_SCHEMES) {
                runCatching { uriHandler.openUri(url) }
            }
        }
    }

    val linkStyles = remember(linkColor) {
        TextLinkStyles(
            style = SpanStyle(
                color = linkColor,
                textDecoration = TextDecoration.Underline,
            ),
        )
    }

    val annotated: AnnotatedString = remember(runs, searchQuery, linkColor, highlightColor, linkListener, linkStyles) {
        buildAnnotatedString {
            for (run in runs) {
                val start = length
                append(run.text)
                val end = length

                val decos = mutableListOf<TextDecoration>()
                if (run.underline) decos += TextDecoration.Underline
                if (run.strikethrough) decos += TextDecoration.LineThrough

                val explicitColor = run.colorHex?.let { hex ->
                    runCatching { Color(hex.toColorInt()) }.getOrNull()
                }

                addStyle(
                    style = SpanStyle(
                        fontWeight = if (run.bold) FontWeight.Bold else null,
                        fontStyle = if (run.italic) FontStyle.Italic else null,
                        textDecoration = if (decos.isNotEmpty()) TextDecoration.combine(decos) else null,
                        fontFamily = if (run.code) FontFamily.Monospace else null,
                        background = if (run.code) codeBg else Color.Unspecified,
                        color = explicitColor ?: Color.Unspecified,
                    ),
                    start = start,
                    end = end,
                )
                val linkUrl = run.linkUrl
                if (linkUrl != null) {
                    addLink(
                        url = LinkAnnotation.Url(
                            url = linkUrl,
                            styles = linkStyles,
                            linkInteractionListener = linkListener,
                        ),
                        start = start,
                        end = end,
                    )
                }
            }

            if (searchQuery.isNotBlank()) {
                val full = toString()
                val q = searchQuery.trim()
                var idx = full.indexOf(q, ignoreCase = true)
                while (idx >= 0) {
                    addStyle(
                        style = SpanStyle(background = highlightColor, fontWeight = FontWeight.SemiBold),
                        start = idx,
                        end = idx + q.length,
                    )
                    idx = full.indexOf(q, startIndex = idx + q.length, ignoreCase = true)
                }
            }
        }
    }

    Text(
        text = annotated,
        style = baseStyle.copy(color = defaultTextColor),
        modifier = modifier,
    )
}

fun extractWordSearchBlocks(document: WordDocument, query: String): List<Int> {
    val q = query.trim()
    if (q.isEmpty()) return emptyList()
    val hits = mutableListOf<Int>()
    document.blocks.forEachIndexed { idx, block ->
        val text = when (block) {
            is DocBlock.Heading -> block.runs.joinToString("") { it.text }
            is DocBlock.Paragraph -> block.runs.joinToString("") { it.text }
            is DocBlock.ListItem -> block.runs.joinToString("") { it.text }
            is DocBlock.Quote -> block.runs.joinToString("") { it.text }
            is DocBlock.CodeBlock -> block.code
            is DocBlock.Table -> (block.headers + block.rows.flatMap { it.cells }).joinToString(" ")
            else -> ""
        }
        if (text.contains(q, ignoreCase = true)) {
            hits += idx
        }
    }
    return hits
}
