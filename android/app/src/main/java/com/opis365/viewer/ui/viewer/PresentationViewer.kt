package com.opis365.viewer.ui.viewer

import android.annotation.SuppressLint
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ViewGroup
import android.webkit.WebView
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalInspectionMode
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.opis365.viewer.R
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.ui.components.ExpressiveVisualStateCard
import com.opis365.viewer.ui.theme.Opis365Theme
import kotlinx.coroutines.delay
import org.json.JSONArray
import org.json.JSONObject
import uniffi.opis_core.DocBlock
import uniffi.opis_core.PresentationDocument
import kotlin.math.abs

@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun PresentationViewer(
    presentation: PresentationDocument,
    isDarkSurface: Boolean,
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
            ExpressiveVisualStateCard(
                visualResId = R.drawable.visual_no_matches,
                title = stringResource(R.string.slides_empty_title),
                body = stringResource(R.string.slides_empty_body),
                visualSize = 156.dp,
                visualShape = MaterialShapes.SoftBurst.toShape(),
            )
        }
        return
    }

    val safeStartSlide = initialPosition.pageOrRow.coerceIn(0, slides.lastIndex)
    var currentSlideIndex by rememberSaveable(presentation.metadata.fileName, slides.size) {
        mutableIntStateOf(safeStartSlide)
    }
    val filmstripState = rememberLazyListState(initialFirstVisibleItemIndex = currentSlideIndex)

    val deskBgHex = remember(isDarkSurface) {
        if (isDarkSurface) "#121216" else "#E8E3DA"
    }
    val latestDeskBgHex by rememberUpdatedState(deskBgHex)
    val latestImageCacheDir by rememberUpdatedState(presentation.imageCacheDir)

    val stageHtml = remember(presentation) {
        buildPresentationStageHtml(
            presentation = presentation,
            deskBgHex = deskBgHex,
            initialSlideIndex = safeStartSlide,
        )
    }

    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    val scaleState = rememberWebViewScaleState()
    val zoomRatio = scaleState.zoomRatio

    val latestOnSlideChanged by rememberUpdatedState(onSlideChanged)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)
    val latestOnToggleImmersive by rememberUpdatedState(onToggleImmersive)
    val latestZoomRatio by rememberUpdatedState(zoomRatio)
    val latestSlideIndex by rememberUpdatedState(currentSlideIndex)
    val latestSearchQuery by rememberUpdatedState(searchQuery)

    LaunchedEffect(currentSlideIndex, slides.size, webViewRef) {
        val slide = slides.getOrNull(currentSlideIndex)
        latestOnSlideChanged(currentSlideIndex, slides.size, slide?.notes != null)
        webViewRef?.evaluateJavascript("window.opisShowSlide && window.opisShowSlide($currentSlideIndex);", null)
        val quoted = JSONObject.quote(latestSearchQuery.trim())
        webViewRef?.evaluateJavascript("window.opisHighlightQuery && window.opisHighlightQuery($quoted);", null)
        runCatching { filmstripState.animateScrollToItem(currentSlideIndex) }
        delay(250)
        latestOnPositionChanged(SavedReadingPosition(pageOrRow = currentSlideIndex))
    }

    LaunchedEffect(jumpToSlideRequest) {
        val req = jumpToSlideRequest ?: return@LaunchedEffect
        currentSlideIndex = req.first.coerceIn(0, slides.lastIndex)
    }

    LaunchedEffect(searchQuery, webViewRef) {
        val quoted = JSONObject.quote(searchQuery.trim())
        webViewRef?.evaluateJavascript("window.opisHighlightQuery && window.opisHighlightQuery($quoted);", null)
    }

    LaunchedEffect(deskBgHex, webViewRef) {
        webViewRef?.evaluateJavascript(
            "document.documentElement.style.setProperty('--desk-bg', '$deskBgHex');",
            null,
        )
    }

    DisposableEffect(Unit) {
        onDispose {
            webViewRef?.destroy()
            webViewRef = null
        }
    }

    Column(modifier = modifier.fillMaxSize()) {
        Box(
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            if (LocalInspectionMode.current) {
                val activeSlide = slides.getOrNull(currentSlideIndex)
                val aspect = (presentation.slideWidthPt / presentation.slideHeightPt).coerceIn(1.0f, 2.2f)
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(if (isDarkSurface) Color(0xFF121216) else Color(0xFFE8E3DA))
                        .padding(14.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Surface(
                        modifier = Modifier
                            .fillMaxWidth()
                            .aspectRatio(aspect),
                        shape = RoundedCornerShape(8.dp),
                        color = Color.White,
                        shadowElevation = 6.dp,
                    ) {
                        Opis365Theme(readingTheme = ReadingTheme.LIGHT, useDynamicColor = false) {
                            Column(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .padding(horizontal = 12.dp, vertical = 10.dp),
                                verticalArrangement = Arrangement.spacedBy(2.dp),
                            ) {
                                activeSlide?.title?.let { title ->
                                    Text(
                                        text = title,
                                        style = MaterialTheme.typography.titleSmall,
                                        fontWeight = FontWeight.Bold,
                                        color = Color(0xFF1C1B18),
                                    )
                                }
                                activeSlide?.blocks?.forEach { block ->
                                    RenderDocBlock(
                                        block = block,
                                        fontScale = 0.50f,
                                        searchQuery = searchQuery,
                                    )
                                }
                            }
                        }
                    }
                }
            } else {
                AndroidView(
                    modifier = Modifier.fillMaxSize(),
                    factory = { ctx ->
                        WebView(ctx).apply {
                            layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )

                            val gestureDetector = GestureDetector(
                                ctx,
                                object : GestureDetector.SimpleOnGestureListener() {
                                    override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
                                        latestOnToggleImmersive()
                                        return false
                                    }

                                    override fun onFling(
                                        e1: MotionEvent?,
                                        e2: MotionEvent,
                                        velocityX: Float,
                                        velocityY: Float,
                                    ): Boolean {
                                        if (latestZoomRatio > 1.05f || e1 == null) return false
                                        val dx = e2.x - e1.x
                                        val dy = e2.y - e1.y
                                        if (abs(dx) > 90f && abs(dx) > abs(dy) * 1.3f && abs(velocityX) > 250f) {
                                            val nextIdx = if (dx < 0f) {
                                                (latestSlideIndex + 1).coerceAtMost(slides.lastIndex)
                                            } else {
                                                (latestSlideIndex - 1).coerceAtLeast(0)
                                            }
                                            if (nextIdx != latestSlideIndex) {
                                                currentSlideIndex = nextIdx
                                            }
                                            return true
                                        }
                                        return false
                                    }
                                },
                            )

                            setOnTouchListener { _, event ->
                                gestureDetector.onTouchEvent(event)
                                false
                            }

                            configureSecureDocumentWebView(
                                webView = this,
                                imageCacheDirProvider = { latestImageCacheDir },
                                scaleState = scaleState,
                                onPageFinished = { wv ->
                                    wv.evaluateJavascript(
                                        "document.documentElement.style.setProperty('--desk-bg', '$latestDeskBgHex');",
                                        null,
                                    )
                                    wv.evaluateJavascript(
                                        "window.opisShowSlide && window.opisShowSlide($latestSlideIndex);",
                                        null,
                                    )
                                    val q = JSONObject.quote(latestSearchQuery.trim())
                                    wv.evaluateJavascript(
                                        "window.opisHighlightQuery && window.opisHighlightQuery($q);",
                                        null,
                                    )
                                },
                            )

                            tag = stageHtml
                            loadDataWithBaseURL(VIRTUAL_MEDIA_BASE_URL, stageHtml, "text/html", "UTF-8", null)
                            webViewRef = this
                        }
                    },
                    update = { wv ->
                        if (wv.tag !== stageHtml) {
                            wv.tag = stageHtml
                            resetWebViewZoom(wv, scaleState)
                            scaleState.reset()
                            wv.loadDataWithBaseURL(VIRTUAL_MEDIA_BASE_URL, stageHtml, "text/html", "UTF-8", null)
                        }
                    },
                )
            }

            ZoomResetPill(
                scale = zoomRatio,
                visible = zoomRatio > 1.05f,
                onReset = { resetWebViewZoom(webViewRef, scaleState) },
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = 12.dp, end = 12.dp),
            )
        }

        // Slide filmstrip rail (positioned cleanly above the floating toolbar)
        AnimatedVisibility(
            visible = !immersiveMode,
            enter = fadeIn() + expandVertically(),
            exit = fadeOut() + shrinkVertically(),
        ) {
            LazyRow(
                state = filmstripState,
                modifier = Modifier
                    .fillMaxWidth()
                    .background(MaterialTheme.colorScheme.surfaceContainerLow)
                    .padding(top = 12.dp, bottom = 94.dp)
                    .selectableGroup(),
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                itemsIndexed(slides) { idx, slide ->
                    val selected = currentSlideIndex == idx
                    Surface(
                        modifier = Modifier
                            .widthIn(min = 68.dp, max = 148.dp)
                            .clip(RoundedCornerShape(16.dp))
                            .selectable(
                                selected = selected,
                                role = Role.Tab,
                                onClick = { currentSlideIndex = idx },
                            ),
                        shape = RoundedCornerShape(16.dp),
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
                                MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)
                            },
                        ),
                    ) {
                        Column(
                            modifier = Modifier.padding(horizontal = 11.dp, vertical = 9.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Surface(
                                    shape = CircleShape,
                                    color = if (selected) {
                                        MaterialTheme.colorScheme.primary
                                    } else {
                                        MaterialTheme.colorScheme.surfaceContainerLowest
                                    },
                                    contentColor = if (selected) {
                                        MaterialTheme.colorScheme.onPrimary
                                    } else {
                                        MaterialTheme.colorScheme.onSurfaceVariant
                                    },
                                ) {
                                    Text(
                                        text = "${idx + 1}",
                                        style = MaterialTheme.typography.labelSmall,
                                        fontWeight = FontWeight.Bold,
                                        modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                                    )
                                }
                                if (slide.notes != null) {
                                    Box(
                                        modifier = Modifier
                                            .size(6.dp)
                                            .background(
                                                color = MaterialTheme.colorScheme.secondary,
                                                shape = CircleShape,
                                            ),
                                    )
                                }
                            }
                            Text(
                                text = slide.title ?: "Slide ${idx + 1}",
                                style = MaterialTheme.typography.bodySmall,
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal,
                                color = if (selected) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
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
        val currentSlide = slides.getOrNull(currentSlideIndex)
        ModalBottomSheet(
            onDismissRequest = onDismissNotes,
            containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 28.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = stringResource(R.string.notes_title),
                        style = MaterialTheme.typography.headlineSmall,
                    )
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.primaryContainer,
                        contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                    ) {
                        Text(
                            text = stringResource(R.string.notes_slide_badge, currentSlideIndex + 1, slides.size),
                            style = MaterialTheme.typography.labelSmall,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                        )
                    }
                }
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = MaterialTheme.colorScheme.surfaceContainerLowest,
                    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f)),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text(
                        text = currentSlide?.notes ?: stringResource(R.string.notes_empty),
                        style = MaterialTheme.typography.bodyLarge,
                        color = if (currentSlide?.notes != null) {
                            MaterialTheme.colorScheme.onSurface
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                        modifier = Modifier.padding(16.dp),
                    )
                }
            }
        }
    }
}

private fun buildPresentationStageHtml(
    presentation: PresentationDocument,
    deskBgHex: String,
    initialSlideIndex: Int,
): String {
    val slideW = presentation.slideWidthPt.coerceIn(240f, 2400f)
    val slideH = presentation.slideHeightPt.coerceIn(180f, 1800f)
    val fontFacesCss = buildBundledFontFaceCss()

    val slidesArray = JSONArray()
    for (slide in presentation.slides) {
        val obj = JSONObject()
        obj.put("bg", slide.backgroundCss.ifBlank { "#FFFFFF" })
        obj.put("html", slide.htmlCanvas)
        slidesArray.put(obj)
    }
    val safeJson = slidesArray.toString().replace("</", "<\\/")

    return """
<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0, user-scalable=yes"/>
<style>
$fontFacesCss
  :root {
    --desk-bg: $deskBgHex;
  }
  * {
    box-sizing: border-box;
  }
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background-color: var(--desk-bg);
    -webkit-text-size-adjust: 100%;
  }
  #stage {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 10px;
  }
  #slide-wrap {
    position: relative;
    flex-shrink: 0;
  }
  .slide-frame {
    position: absolute;
    left: 0;
    top: 0;
    width: ${slideW}pt;
    height: ${slideH}pt;
    transform-origin: top left;
    overflow: hidden;
    background: #FFFFFF;
    color: #111111;
    box-shadow: 0 6px 22px rgba(0, 0, 0, 0.28);
    border-radius: 3pt;
  }
  .s-el {
    position: absolute;
    box-sizing: border-box;
  }
  .s-el p {
    margin: 0;
  }
  .s-el a {
    color: inherit;
  }
  mark.opis-hit {
    background: #FDE047;
    color: #111111;
    border-radius: 2pt;
    padding: 0 1pt;
  }
</style>
</head>
<body>
  <div id="stage">
    <div id="slide-wrap">
      <div id="slide-frame" class="slide-frame"></div>
    </div>
  </div>
  <script>
    (function() {
      const SLIDES = $safeJson;
      const SLIDE_W_PT = $slideW;
      const SLIDE_H_PT = $slideH;
      const PT_TO_PX = 96.0 / 72.0;
      const wrap = document.getElementById('slide-wrap');
      const frame = document.getElementById('slide-frame');
      let activeIdx = $initialSlideIndex;
      let activeQuery = '';

      function fitSlide() {
        const sw = SLIDE_W_PT * PT_TO_PX;
        const sh = SLIDE_H_PT * PT_TO_PX;
        const vw = Math.max(120, window.innerWidth - 20);
        const vh = Math.max(120, window.innerHeight - 20);
        const s = Math.min(vw / sw, vh / sh);
        wrap.style.width = (sw * s) + 'px';
        wrap.style.height = (sh * s) + 'px';
        frame.style.transform = 'scale(' + s + ')';
      }

      function clearHighlights() {
        const marks = frame.querySelectorAll('mark.opis-hit');
        marks.forEach((m) => {
          const parent = m.parentNode;
          if (!parent) return;
          parent.replaceChild(document.createTextNode(m.textContent || ''), m);
          parent.normalize();
        });
      }

      function applyHighlights(q) {
        clearHighlights();
        if (!q || !q.trim()) return;
        const needle = q.trim().toLowerCase();
        const walker = document.createTreeWalker(frame, NodeFilter.SHOW_TEXT, null);
        const nodes = [];
        let n;
        while ((n = walker.nextNode())) {
          if (n.nodeValue && n.nodeValue.toLowerCase().indexOf(needle) !== -1) {
            nodes.push(n);
          }
        }
        nodes.forEach((textNode) => {
          const val = textNode.nodeValue;
          const lower = val.toLowerCase();
          let pos = 0;
          const frag = document.createDocumentFragment();
          while (pos < val.length) {
            const idx = lower.indexOf(needle, pos);
            if (idx === -1) {
              frag.appendChild(document.createTextNode(val.slice(pos)));
              break;
            }
            if (idx > pos) {
              frag.appendChild(document.createTextNode(val.slice(pos, idx)));
            }
            const mark = document.createElement('mark');
            mark.className = 'opis-hit';
            mark.textContent = val.slice(idx, idx + needle.length);
            frag.appendChild(mark);
            pos = idx + needle.length;
          }
          if (textNode.parentNode) {
            textNode.parentNode.replaceChild(frag, textNode);
          }
        });
      }

      window.opisShowSlide = function(idx) {
        if (!SLIDES.length) return;
        const safe = Math.max(0, Math.min(SLIDES.length - 1, idx | 0));
        activeIdx = safe;
        const slide = SLIDES[safe];
        frame.style.background = slide.bg || '#FFFFFF';
        frame.innerHTML = slide.html || '';
        applyHighlights(activeQuery);
        fitSlide();
      };

      window.opisHighlightQuery = function(q) {
        activeQuery = q || '';
        applyHighlights(activeQuery);
      };

      window.addEventListener('resize', fitSlide);
      window.opisShowSlide(activeIdx);

      $DEFENSIVE_LINK_CLICK_JS
    })();
  </script>
</body>
</html>
    """.trimIndent()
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
