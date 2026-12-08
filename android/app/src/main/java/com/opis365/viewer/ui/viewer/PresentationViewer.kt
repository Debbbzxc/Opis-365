package com.opis365.viewer.ui.viewer

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.opis365.viewer.data.SavedReadingPosition
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.opis_core.DocBlock
import uniffi.opis_core.PresentationDocument
import uniffi.opis_core.SlideModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PresentationViewer(
    presentation: PresentationDocument,
    fontScale: Float,
    searchQuery: String,
    immersiveMode: Boolean,
    initialPosition: SavedReadingPosition,
    jumpToSlideRequest: Pair<Int, Long>?,
    showNotesSheet: Boolean,
    onDismissNotes: () -> Unit,
    onSlideChanged: (currentIndex: Int, totalSlides: Int, hasNotes: Boolean) -> Unit,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val slides = presentation.slides
    if (slides.isEmpty()) {
        Box(modifier = modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(
                text = "This presentation has no readable slides.",
                style = MaterialTheme.typography.bodyLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        return
    }

    val safeStartSlide = initialPosition.pageOrRow.coerceIn(0, slides.lastIndex)
    val pagerState = rememberPagerState(initialPage = safeStartSlide, pageCount = { slides.size })
    val scope = rememberCoroutineScope()
    val zoomedSlides = remember { mutableStateMapOf<Int, Boolean>() }
    val currentSlideZoomed = zoomedSlides[pagerState.currentPage] == true

    LaunchedEffect(pagerState.currentPage, slides.size) {
        val slide = slides.getOrNull(pagerState.currentPage)
        onSlideChanged(pagerState.currentPage, slides.size, slide?.notes != null)
        delay(250)
        onPositionChanged(SavedReadingPosition(pageOrRow = pagerState.currentPage))
    }

    LaunchedEffect(jumpToSlideRequest) {
        val req = jumpToSlideRequest ?: return@LaunchedEffect
        pagerState.animateScrollToPage(req.first.coerceIn(0, slides.lastIndex))
    }

    Column(modifier = modifier.fillMaxSize()) {
        HorizontalPager(
            state = pagerState,
            userScrollEnabled = !currentSlideZoomed,
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
            contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
            pageSpacing = 12.dp,
        ) { pageIdx ->
            val slide = slides[pageIdx]
            SlideCanvasCard(
                slide = slide,
                totalSlides = slides.size,
                fontScale = fontScale,
                searchQuery = searchQuery,
                onZoomActiveChanged = { isZoomed -> zoomedSlides[pageIdx] = isZoomed },
                onToggleImmersive = onToggleImmersive,
            )
        }

        // Slide filmstrip rail (positioned cleanly above the floating toolbar)
        AnimatedVisibility(
            visible = !immersiveMode,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            LazyRow(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(MaterialTheme.colorScheme.surfaceContainerLow)
                    .padding(top = 10.dp, bottom = 92.dp),
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                itemsIndexed(slides) { idx, slide ->
                    val selected = pagerState.currentPage == idx
                    Surface(
                        modifier = Modifier
                            .widthIn(min = 56.dp, max = 140.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .clickable {
                                scope.launch { pagerState.animateScrollToPage(idx) }
                            },
                        shape = RoundedCornerShape(10.dp),
                        color = if (selected) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceContainerHigh
                        },
                        border = BorderStroke(
                            width = if (selected) 2.dp else 1.dp,
                            color = if (selected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.outlineVariant
                            },
                        ),
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
                            verticalArrangement = Arrangement.spacedBy(2.dp),
                        ) {
                            Text(
                                text = "${idx + 1}",
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = FontWeight.Bold,
                                color = if (selected) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurfaceVariant
                                },
                            )
                            Text(
                                text = slide.title ?: "Slide ${idx + 1}",
                                style = MaterialTheme.typography.bodySmall,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }
    }

    if (showNotesSheet) {
        val currentSlide = slides.getOrNull(pagerState.currentPage)
        ModalBottomSheet(onDismissRequest = onDismissNotes) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 24.dp)
                    .padding(bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    text = "Speaker notes — Slide ${pagerState.currentPage + 1}",
                    style = MaterialTheme.typography.headlineSmall,
                )
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
                Text(
                    text = currentSlide?.notes ?: "No speaker notes for this slide.",
                    style = MaterialTheme.typography.bodyLarge.copy(
                        fontSize = (16f * fontScale).sp,
                        lineHeight = (24f * fontScale).sp,
                    ),
                    color = if (currentSlide?.notes != null) {
                        MaterialTheme.colorScheme.onSurface
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
        }
    }
}

@Composable
private fun SlideCanvasCard(
    slide: SlideModel,
    totalSlides: Int,
    fontScale: Float,
    searchQuery: String,
    onZoomActiveChanged: (Boolean) -> Unit,
    onToggleImmersive: () -> Unit,
) {
    val zoomState = rememberZoomState(minScale = 1f, maxScale = 4f, doubleTapScale = 2.2f)
    val slideListState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(zoomState.isZoomed) {
        onZoomActiveChanged(zoomState.isZoomed)
    }

    Surface(
        modifier = Modifier.fillMaxSize(),
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceContainerLowest,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
        tonalElevation = 2.dp,
    ) {
        ZoomableContainer(
            zoomState = zoomState,
            onSingleTap = onToggleImmersive,
            onVerticalBoundaryPan = { residualY ->
                scope.launch { slideListState.scrollBy(-residualY) }
            },
        ) {
            LazyColumn(
                state = slideListState,
                userScrollEnabled = !zoomState.isZoomed,
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(22.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                item(key = "slide_badge") {
                    Text(
                        text = "Slide ${slide.index + 1u} of $totalSlides",
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }

                slide.title?.let { title ->
                    item(key = "slide_title") {
                        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(
                                text = title,
                                style = MaterialTheme.typography.headlineMedium.copy(
                                    fontSize = (24f * fontScale).sp,
                                    lineHeight = (30f * fontScale).sp,
                                ),
                            )
                            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f))
                        }
                    }
                }

                if (slide.blocks.isEmpty() && slide.title == null) {
                    item(key = "slide_blank") {
                        Spacer(Modifier.height(24.dp))
                        Text(
                            text = "Blank slide",
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                } else {
                    items(slide.blocks) { block ->
                        RenderDocBlock(
                            block = block,
                            fontScale = fontScale,
                            searchQuery = searchQuery,
                        )
                    }
                }

                item(key = "slide_end_pad") {
                    Spacer(Modifier.heightIn(min = 12.dp))
                }
            }
        }
    }
}

fun extractSlideSearchHits(presentation: PresentationDocument, query: String): List<Int> {
    val q = query.trim()
    if (q.isEmpty()) return emptyList()
    val matchingSlides = mutableListOf<Int>()
    presentation.slides.forEachIndexed { idx, slide ->
        val titleHit = slide.title?.contains(q, ignoreCase = true) == true
        val notesHit = slide.notes?.contains(q, ignoreCase = true) == true
        val blockHit = slide.blocks.any { b ->
            val t = when (b) {
                is DocBlock.Heading -> b.runs.joinToString("") { it.text }
                is DocBlock.Paragraph -> b.runs.joinToString("") { it.text }
                is DocBlock.ListItem -> b.runs.joinToString("") { it.text }
                is DocBlock.Quote -> b.runs.joinToString("") { it.text }
                is DocBlock.Table -> (b.headers + b.rows.flatMap { it.cells }).joinToString(" ")
                else -> ""
            }
            t.contains(q, ignoreCase = true)
        }
        if (titleHit || notesHit || blockHit) {
            matchingSlides += idx
        }
    }
    return matchingSlides
}
