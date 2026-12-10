package com.opis365.viewer.ui.viewer

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.opis365.viewer.data.SavedReadingPosition
import kotlinx.coroutines.delay
import uniffi.opis_core.PrintDocument
import java.io.File

@OptIn(ExperimentalMaterial3Api::class)
@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@Composable
fun PrintDocumentViewer(
    document: PrintDocument,
    isDarkSurface: Boolean,
    mobileView: Boolean = false,
    fontScale: Float = 1.0f,
    searchQuery: String,
    searchStepRequest: Pair<Boolean, Long>?,
    initialPosition: SavedReadingPosition,
    showOutlineSheet: Boolean,
    onDismissOutline: () -> Unit,
    onPageChanged: (currentPageZeroBased: Int, totalPages: Int) -> Unit,
    onSearchMatchesUpdated: (activeMatchZeroBased: Int, totalMatches: Int) -> Unit,
    onPositionChanged: (SavedReadingPosition) -> Unit,
    onToggleImmersive: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val latestOnPageChanged by rememberUpdatedState(onPageChanged)
    val latestOnSearchUpdated by rememberUpdatedState(onSearchMatchesUpdated)
    val latestOnPositionChanged by rememberUpdatedState(onPositionChanged)
    val latestOnToggleImmersive by rememberUpdatedState(onToggleImmersive)
    val latestMobileView by rememberUpdatedState(mobileView)

    val deskBgHex = remember(isDarkSurface) {
        if (isDarkSurface) "#1E1E1E" else "#E6E6E6"
    }
    val effectiveFontScale = if (mobileView) fontScale else 1.0f

    val fullHtml = remember(document, mobileView, effectiveFontScale) {
        if (mobileView) {
            buildMobilePrintHtml(
                doc = document,
                isDarkSurface = isDarkSurface,
                fontScale = effectiveFontScale,
                initialScrollY = initialPosition.scrollOffset,
            )
        } else {
            buildPaginatedPrintHtml(
                doc = document,
                deskBgHex = deskBgHex,
                initialScrollY = initialPosition.scrollOffset,
            )
        }
    }

    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    var baselineScale by remember { mutableFloatStateOf(0f) }
    var currentScale by remember { mutableFloatStateOf(0f) }

    var currentPageZero by remember(document) {
        mutableIntStateOf(initialPosition.pageOrRow.coerceAtLeast(0))
    }
    var totalPagesCount by remember(document) { mutableIntStateOf(1) }
    var showPagePill by remember { mutableStateOf(false) }
    var pillActivitySeq by remember { mutableIntStateOf(0) }

    val zoomRatio = if (baselineScale > 0f && currentScale > 0f) {
        (currentScale / baselineScale).coerceAtLeast(0.5f)
    } else {
        1f
    }

    LaunchedEffect(pillActivitySeq) {
        if (pillActivitySeq > 0) {
            delay(1800)
            showPagePill = false
        }
    }

    LaunchedEffect(mobileView) {
        if (mobileView) {
            showPagePill = false
        }
    }

    LaunchedEffect(searchQuery, webViewRef) {
        val wv = webViewRef ?: return@LaunchedEffect
        if (searchQuery.isBlank()) {
            wv.clearMatches()
            latestOnSearchUpdated(0, 0)
        } else {
            wv.findAllAsync(searchQuery.trim())
        }
    }

    LaunchedEffect(searchStepRequest, webViewRef) {
        val req = searchStepRequest ?: return@LaunchedEffect
        webViewRef?.findNext(req.first)
    }

    DisposableEffect(Unit) {
        onDispose {
            webViewRef?.destroy()
            webViewRef = null
        }
    }

    Box(modifier = modifier.fillMaxSize()) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                WebView(ctx).apply {
                    layoutParams = ViewGroup.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.MATCH_PARENT,
                    )
                    settings.apply {
                        javaScriptEnabled = true
                        blockNetworkLoads = true
                        allowFileAccess = true
                        allowContentAccess = false
                        builtInZoomControls = true
                        displayZoomControls = false
                        useWideViewPort = true
                        loadWithOverviewMode = true
                        setSupportZoom(true)
                        textZoom = 100
                    }

                    val bridge = object {
                        @JavascriptInterface
                        fun onViewportChanged(pageZero: Int, totalPages: Int, scrollY: Int, fromUserScroll: Boolean) {
                            post {
                                val safePage = pageZero.coerceAtLeast(0)
                                val safeTotal = totalPages.coerceAtLeast(1)
                                currentPageZero = safePage
                                totalPagesCount = safeTotal
                                if (fromUserScroll && !latestMobileView) {
                                    showPagePill = true
                                    pillActivitySeq++
                                }
                                latestOnPageChanged(safePage, safeTotal)
                                latestOnPositionChanged(
                                    SavedReadingPosition(
                                        pageOrRow = safePage,
                                        scrollOffset = scrollY.coerceAtLeast(0),
                                    ),
                                )
                            }
                        }
                    }
                    addJavascriptInterface(bridge, "OpisBridge")

                    setFindListener { activeOrdinal, numberOfMatches, isDoneCounting ->
                        if (isDoneCounting) {
                            post { latestOnSearchUpdated(activeOrdinal, numberOfMatches) }
                        }
                    }

                    val tapDetector = GestureDetector(
                        ctx,
                        object : GestureDetector.SimpleOnGestureListener() {
                            override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
                                latestOnToggleImmersive()
                                return false
                            }
                        },
                    )
                    setOnTouchListener { _, event ->
                        tapDetector.onTouchEvent(event)
                        false
                    }

                    webViewClient = object : WebViewClient() {
                        override fun shouldOverrideUrlLoading(
                            view: WebView?,
                            request: WebResourceRequest?,
                        ): Boolean {
                            val url = request?.url ?: return true
                            if (url.scheme == "http" || url.scheme == "https" || url.scheme == "mailto") {
                                runCatching {
                                    context.startActivity(Intent(Intent.ACTION_VIEW, url))
                                }
                            }
                            return true
                        }

                        override fun onScaleChanged(view: WebView?, oldScale: Float, newScale: Float) {
                            super.onScaleChanged(view, oldScale, newScale)
                            if (baselineScale <= 0f) {
                                baselineScale = newScale
                            }
                            currentScale = newScale
                        }

                        override fun onPageFinished(view: WebView?, url: String?) {
                            super.onPageFinished(view, url)
                            view?.postDelayed({
                                @Suppress("DEPRECATION")
                                val s = view.scale
                                if (baselineScale <= 0f && s > 0f) {
                                    baselineScale = s
                                    currentScale = s
                                }
                            }, 160)
                        }
                    }

                    tag = fullHtml
                    val baseUri = Uri.fromFile(File(document.imageCacheDir)).toString().trimEnd('/') + "/"
                    loadDataWithBaseURL(baseUri, fullHtml, "text/html", "UTF-8", null)
                    webViewRef = this
                }
            },
            update = { wv ->
                if (wv.tag !== fullHtml) {
                    wv.tag = fullHtml
                    baselineScale = 0f
                    currentScale = 0f
                    val baseUri = Uri.fromFile(File(document.imageCacheDir)).toString().trimEnd('/') + "/"
                    wv.loadDataWithBaseURL(baseUri, fullHtml, "text/html", "UTF-8", null)
                } else {
                    wv.evaluateJavascript(
                        "window.opisApplyTheme && window.opisApplyTheme('$deskBgHex', $isDarkSurface);",
                        null,
                    )
                }
            },
        )

        AnimatedVisibility(
            visible = !mobileView && showPagePill && totalPagesCount > 0,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.TopStart)
                .padding(top = 12.dp, start = 12.dp),
        ) {
            Surface(
                shape = RoundedCornerShape(50),
                color = MaterialTheme.colorScheme.inverseSurface.copy(alpha = 0.90f),
                contentColor = MaterialTheme.colorScheme.inverseOnSurface,
                shadowElevation = 4.dp,
            ) {
                Text(
                    text = "Page ${currentPageZero + 1} of $totalPagesCount",
                    style = MaterialTheme.typography.labelMedium,
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 7.dp),
                )
            }
        }

        ZoomResetPill(
            scale = zoomRatio,
            visible = zoomRatio > 1.05f,
            onReset = {
                val wv = webViewRef ?: return@ZoomResetPill
                if (baselineScale > 0f && currentScale > baselineScale) {
                    val factor = (baselineScale / currentScale).coerceIn(0.05f, 1.0f)
                    wv.zoomBy(factor)
                    currentScale = baselineScale
                } else {
                    while (wv.zoomOut()) {
                        // Zoom out to overview fit
                    }
                }
            },
            modifier = Modifier
                .align(Alignment.TopEnd)
                .padding(top = 12.dp, end = 12.dp),
        )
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
                if (document.outline.isEmpty()) {
                    Text(
                        text = "No headings found in this document.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                } else {
                    LazyColumn(modifier = Modifier.height(320.dp)) {
                        items(document.outline) { item ->
                            OutlineRow(
                                item = item,
                                subtitle = "H${item.level}",
                                onClick = {
                                    onDismissOutline()
                                    webViewRef?.evaluateJavascript(
                                        "document.getElementById('h-${item.targetIndex}')?.scrollIntoView({behavior:'smooth',block:'start'});",
                                        null,
                                    )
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

private fun buildBundledFontFaceCss(): String {
    data class FontVariant(val file: String, val weight: Int, val style: String)
    data class FontGroup(val families: List<String>, val variants: List<FontVariant>)

    val groups = listOf(
        FontGroup(
            families = listOf("Calibri", "Carlito"),
            variants = listOf(
                FontVariant("Carlito-Regular.ttf", 400, "normal"),
                FontVariant("Carlito-Bold.ttf", 700, "normal"),
                FontVariant("Carlito-Italic.ttf", 400, "italic"),
                FontVariant("Carlito-BoldItalic.ttf", 700, "italic"),
            ),
        ),
        FontGroup(
            families = listOf("Cambria", "Caladea"),
            variants = listOf(
                FontVariant("Caladea-Regular.ttf", 400, "normal"),
                FontVariant("Caladea-Bold.ttf", 700, "normal"),
                FontVariant("Caladea-Italic.ttf", 400, "italic"),
                FontVariant("Caladea-BoldItalic.ttf", 700, "italic"),
            ),
        ),
        FontGroup(
            families = listOf("Arial", "Liberation Sans"),
            variants = listOf(
                FontVariant("LiberationSans-Regular.ttf", 400, "normal"),
                FontVariant("LiberationSans-Bold.ttf", 700, "normal"),
                FontVariant("LiberationSans-Italic.ttf", 400, "italic"),
            ),
        ),
        FontGroup(
            families = listOf("Times New Roman", "Liberation Serif"),
            variants = listOf(
                FontVariant("LiberationSerif-Regular.ttf", 400, "normal"),
                FontVariant("LiberationSerif-Bold.ttf", 700, "normal"),
                FontVariant("LiberationSerif-Italic.ttf", 400, "italic"),
            ),
        ),
        FontGroup(
            families = listOf("Courier New", "Consolas", "Liberation Mono"),
            variants = listOf(
                FontVariant("LiberationMono-Regular.ttf", 400, "normal"),
                FontVariant("LiberationMono-Bold.ttf", 700, "normal"),
            ),
        ),
    )

    return buildString {
        for (group in groups) {
            for (family in group.families) {
                for (v in group.variants) {
                    appendLine(
                        "  @font-face { font-family: '$family'; src: url('file:///android_asset/fonts/${v.file}') format('truetype'); font-weight: ${v.weight}; font-style: ${v.style}; }",
                    )
                }
            }
        }
    }
}

private val SHARED_DOCX_CONTENT_CSS = """
  .doc-table {
    width: 100%;
    border-collapse: collapse;
    margin: 8pt 0;
    font-size: 10pt;
  }
  .doc-table.fixed-cols {
    table-layout: fixed;
  }
  .doc-table th, .doc-table td {
    padding: 1.5pt 5.4pt;
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
    word-break: break-word;
  }
  .doc-table a {
    overflow-wrap: anywhere;
    word-break: break-word;
  }
  .doc-table.default-grid th, .doc-table.default-grid td {
    border: 0.6pt solid #9ca3af;
  }
  .doc-table.borderless th, .doc-table.borderless td {
    border: none;
  }
  .doc-table p {
    margin-top: 0;
    margin-bottom: 2pt;
  }
  .doc-table td > p:last-child, .doc-table th > p:last-child {
    margin-bottom: 0 !important;
  }
  .docx-textbox {
    border: 0.75pt solid #d1d5db;
    padding: 6pt 8pt;
    margin: 6pt 0;
    background: #ffffff;
  }
  .docx-fn-ref {
    font-size: 0.72em;
    vertical-align: super;
    line-height: 0;
    color: #1a56db;
    padding: 0 1pt;
  }
  .docx-footnotes {
    margin-top: 14pt;
    padding-top: 8pt;
    border-top: 0.6pt solid #9ca3af;
    font-size: 9pt;
    line-height: 1.3;
  }
  .docx-footnotes p {
    margin: 2pt 0;
  }
  .docx-math {
    font-family: 'Cambria', 'Caladea', 'Times New Roman', 'Liberation Serif', serif;
    font-style: italic;
  }
  .docx-math-block {
    font-family: 'Cambria', 'Caladea', 'Times New Roman', 'Liberation Serif', serif;
    font-style: italic;
    text-align: center;
    margin: 8pt 0;
  }
  img {
    max-width: 100%;
    height: auto;
  }
  a {
    color: #1a56db;
  }
""".trimIndent()

private fun buildMobilePrintHtml(
    doc: PrintDocument,
    isDarkSurface: Boolean,
    fontScale: Float,
    initialScrollY: Int,
): String {
    val fontFacesCss = buildBundledFontFaceCss()
    val bodyClass = if (isDarkSurface) "dark-mobile" else ""
    val scaledPt = (11f * fontScale).coerceIn(8.5f, 24f)

    return """
<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0, user-scalable=yes"/>
<style>
$fontFacesCss
  * {
    box-sizing: border-box;
  }
  html, body {
    margin: 0;
    padding: 0;
    background-color: #FFFFFF;
    color: #141414;
    font-family: 'Calibri', 'Carlito', 'Roboto', 'Noto Sans', sans-serif;
    font-size: ${scaledPt}pt;
    line-height: 1.45;
    -webkit-text-size-adjust: 100%;
  }
  body.dark-mobile {
    background-color: #141311;
    color: #EDE9E0;
  }
  #mobile-doc {
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
    padding: 16px 18px 96px 18px;
    overflow-wrap: anywhere;
    word-wrap: break-word;
  }
  #mobile-doc p, #mobile-doc li, #mobile-doc div {
    max-width: 100% !important;
  }
  .mobile-table-wrap {
    width: 100%;
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
    margin: 8pt 0;
  }
  .mobile-table-wrap > table.doc-table {
    margin: 0;
  }
  body.dark-mobile .docx-textbox {
    background: #211F1B;
    border-color: #444038;
    color: #EDE9E0;
  }
  body.dark-mobile .docx-fn-ref,
  body.dark-mobile a {
    color: #96C4EA;
  }
  body.dark-mobile .docx-footnotes {
    border-top-color: #444038;
  }
  body.dark-mobile .doc-table.default-grid th,
  body.dark-mobile .doc-table.default-grid td {
    border-color: #444038;
  }
  .page-break, .inline-page-break {
    display: none;
  }
  #mobile-doc img {
    max-width: 100% !important;
    height: auto !important;
    float: none !important;
    display: block;
    margin: 8pt auto !important;
  }
$SHARED_DOCX_CONTENT_CSS
</style>
</head>
<body class="$bodyClass">
  <div id="staging" style="display:none;">${doc.htmlBody}</div>
  <main id="mobile-doc"></main>
  <script>
    (function() {
      const staging = document.getElementById('staging');
      const mobileDoc = document.getElementById('mobile-doc');
      const sectionEls = Array.from(staging.querySelectorAll(':scope > section.doc-section'));
      const containers = sectionEls.length > 0 ? sectionEls : [staging];

      for (const container of containers) {
        container.querySelectorAll(':scope > template').forEach((tpl) => tpl.remove());
        while (container.firstChild) {
          mobileDoc.appendChild(container.firstChild);
        }
      }
      staging.remove();

      mobileDoc.querySelectorAll('table').forEach((tbl) => {
        if (tbl.parentElement && tbl.parentElement.classList.contains('mobile-table-wrap')) return;
        const wrap = document.createElement('div');
        wrap.className = 'mobile-table-wrap';
        tbl.parentNode.insertBefore(wrap, tbl);
        wrap.appendChild(tbl);
      });

      mobileDoc.querySelectorAll('.docx-field-page').forEach((el) => { el.textContent = '1'; });
      mobileDoc.querySelectorAll('.docx-field-numpages').forEach((el) => { el.textContent = '1'; });

      function saveOriginalColors() {
        mobileDoc.querySelectorAll('[style*="color"]').forEach((el) => {
          if (!el.hasAttribute('data-orig-color') && el.style.color) {
            el.setAttribute('data-orig-color', el.style.color);
          }
        });
      }

      function isVeryDarkCssColor(c) {
        const m = c.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i);
        if (!m) return false;
        const lum = 0.2126 * Number(m[1]) + 0.7152 * Number(m[2]) + 0.0722 * Number(m[3]);
        return lum < 72;
      }

      saveOriginalColors();

      window.opisApplyTheme = function(_deskHex, isDark) {
        document.body.classList.toggle('dark-mobile', Boolean(isDark));
        mobileDoc.querySelectorAll('[data-orig-color]').forEach((el) => {
          const orig = el.getAttribute('data-orig-color');
          if (!orig) return;
          if (isDark) {
            el.style.color = orig;
            const computed = getComputedStyle(el).color;
            if (isVeryDarkCssColor(computed) && !el.closest('td[style*="background"], th[style*="background"]')) {
              el.style.color = '#EDE9E0';
            }
          } else {
            el.style.color = orig;
          }
        });
      };

      window.opisApplyTheme('', ${if (isDarkSurface) "true" else "false"});

      let scrollTimer = null;
      window.addEventListener('scroll', () => {
        if (scrollTimer) return;
        scrollTimer = setTimeout(() => {
          scrollTimer = null;
          if (window.OpisBridge) {
            window.OpisBridge.onViewportChanged(0, 1, Math.round(window.scrollY), true);
          }
        }, 140);
      }, { passive: true });

      const targetScrollY = $initialScrollY;
      if (targetScrollY > 0) {
        setTimeout(() => {
          window.scrollTo(0, targetScrollY);
        }, 60);
      }
    })();
  </script>
</body>
</html>
    """.trimIndent()
}

private fun buildPaginatedPrintHtml(
    doc: PrintDocument,
    deskBgHex: String,
    initialScrollY: Int,
): String {
    val pageW = doc.pageWidthPt.coerceIn(240f, 1800f)
    val pageH = doc.pageHeightPt.coerceIn(300f, 2400f)
    val mTop = doc.marginTopPt.coerceIn(12f, 180f)
    val mRight = doc.marginRightPt.coerceIn(12f, 180f)
    val mBottom = doc.marginBottomPt.coerceIn(12f, 180f)
    val mLeft = doc.marginLeftPt.coerceIn(12f, 180f)
    val contentW = (pageW - mLeft - mRight).coerceAtLeast(120f)
    val viewportW = ((pageW * 96f / 72f) + 24f).toInt()
    val headerMarkup = doc.headerHtml.orEmpty()
    val footerMarkup = doc.footerHtml.orEmpty()
    val fontFacesCss = buildBundledFontFaceCss()

    return """
<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=$viewportW, initial-scale=1.0, maximum-scale=5.0, user-scalable=yes"/>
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
    background-color: var(--desk-bg);
    color: #111111;
    font-family: 'Calibri', 'Carlito', 'Roboto', 'Noto Sans', sans-serif;
    font-size: 11pt;
    line-height: 1.2;
    -webkit-text-size-adjust: 100%;
  }
  #desk {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 16pt 9pt 88pt 9pt;
    gap: 14pt;
    min-width: ${pageW + 18f}pt;
  }
  .page {
    width: ${pageW}pt;
    height: ${pageH}pt;
    background: #FFFFFF;
    color: #111111;
    padding: ${mTop}pt ${mRight}pt ${mBottom}pt ${mLeft}pt;
    border: 1px solid rgba(0, 0, 0, 0.12);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.14);
    border-radius: 1pt;
    position: relative;
    overflow: hidden;
  }
  .page-header {
    position: absolute;
    z-index: 2;
    pointer-events: auto;
    font-size: 9.5pt;
    overflow-wrap: break-word;
    word-wrap: break-word;
  }
  .page-header::after, .page-footer::after {
    content: "";
    display: block;
    clear: both;
  }
  .page-header p:last-child, .page-footer p:last-child {
    margin-bottom: 0;
  }
  .page-body {
    position: relative;
    z-index: 1;
    width: ${contentW}pt;
    overflow-wrap: break-word;
    word-wrap: break-word;
  }
  .page-body::after {
    content: "";
    display: block;
    clear: both;
  }
  .page-footer {
    position: absolute;
    z-index: 2;
    pointer-events: auto;
    font-size: 9.5pt;
    overflow-wrap: break-word;
    word-wrap: break-word;
  }
$SHARED_DOCX_CONTENT_CSS
  #staging {
    position: absolute;
    left: -99999px;
    top: 0;
    width: ${contentW}pt;
    visibility: hidden;
  }
  .page-break, .inline-page-break {
    display: block;
    height: 0;
    margin: 0;
    padding: 0;
  }
</style>
</head>
<body>
  <div id="staging">${doc.htmlBody}</div>
  <div id="desk"></div>
  <template id="hdr-tpl">$headerMarkup</template>
  <template id="ftr-tpl">$footerMarkup</template>
  <script>
    (function() {
      const desk = document.getElementById('desk');
      const staging = document.getElementById('staging');
      const defaultHdrHtml = document.getElementById('hdr-tpl').innerHTML.trim();
      const defaultFtrHtml = document.getElementById('ftr-tpl').innerHTML.trim();
      const PT_TO_PX = 96.0 / 72.0;

      window.opisApplyTheme = function(deskHex) {
        if (deskHex) {
          document.documentElement.style.setProperty('--desk-bg', deskHex);
        }
      };

      const defaults = {
        w: $pageW,
        h: $pageH,
        mt: $mTop,
        mr: $mRight,
        mb: $mBottom,
        ml: $mLeft,
        hdrDist: 36,
        ftrDist: 36,
        titlePg: false
      };

      function numAttr(el, name, fallback) {
        if (!el || !el.hasAttribute(name)) return fallback;
        const v = parseFloat(el.getAttribute(name));
        return Number.isFinite(v) ? v : fallback;
      }

      function readSectionSpec(secEl) {
        const w = Math.max(240, Math.min(2400, numAttr(secEl, 'data-w', defaults.w)));
        const h = Math.max(240, Math.min(2400, numAttr(secEl, 'data-h', defaults.h)));
        const mt = Math.max(12, Math.min(240, numAttr(secEl, 'data-mt', defaults.mt)));
        const mr = Math.max(12, Math.min(240, numAttr(secEl, 'data-mr', defaults.mr)));
        const mb = Math.max(12, Math.min(240, numAttr(secEl, 'data-mb', defaults.mb)));
        const ml = Math.max(12, Math.min(240, numAttr(secEl, 'data-ml', defaults.ml)));
        const hdrDist = Math.max(6, Math.min(mt, numAttr(secEl, 'data-hdr-dist', defaults.hdrDist)));
        const ftrDist = Math.max(6, Math.min(mb, numAttr(secEl, 'data-ftr-dist', defaults.ftrDist)));
        const titlePg = secEl && secEl.getAttribute('data-title-pg') === '1';

        const pageBg = secEl ? (secEl.getAttribute('data-page-bg') || '') : '';
        const pgBdrTop = secEl ? (secEl.getAttribute('data-page-bdr-top') || '') : '';
        const pgBdrRight = secEl ? (secEl.getAttribute('data-page-bdr-right') || '') : '';
        const pgBdrBottom = secEl ? (secEl.getAttribute('data-page-bdr-bottom') || '') : '';
        const pgBdrLeft = secEl ? (secEl.getAttribute('data-page-bdr-left') || '') : '';

        const hdrTpl = secEl ? secEl.querySelector(':scope > template.sec-hdr') : null;
        const hdrFirstTpl = secEl ? secEl.querySelector(':scope > template.sec-hdr-first') : null;
        const ftrTpl = secEl ? secEl.querySelector(':scope > template.sec-ftr') : null;
        const ftrFirstTpl = secEl ? secEl.querySelector(':scope > template.sec-ftr-first') : null;

        const hdrHtml = hdrTpl ? hdrTpl.innerHTML.trim() : defaultHdrHtml;
        const hdrFirstHtml = hdrFirstTpl ? hdrFirstTpl.innerHTML.trim() : (titlePg ? '' : hdrHtml);
        const ftrHtml = ftrTpl ? ftrTpl.innerHTML.trim() : defaultFtrHtml;
        const ftrFirstHtml = ftrFirstTpl ? ftrFirstTpl.innerHTML.trim() : (titlePg ? '' : ftrHtml);

        if (hdrTpl) hdrTpl.remove();
        if (hdrFirstTpl) hdrFirstTpl.remove();
        if (ftrTpl) ftrTpl.remove();
        if (ftrFirstTpl) ftrFirstTpl.remove();

        return {
          w,
          h,
          mt,
          mr,
          mb,
          ml,
          hdrDist,
          ftrDist,
          titlePg,
          pageBg,
          pgBdrTop,
          pgBdrRight,
          pgBdrBottom,
          pgBdrLeft,
          hdrHtml,
          hdrFirstHtml,
          ftrHtml,
          ftrFirstHtml,
          contentW: Math.max(120, w - ml - mr),
          contentH: Math.max(120, h - mt - mb),
          pageInSec: 0
        };
      }

      function createPage(sec) {
        const isFirstInSec = sec.pageInSec === 0;
        sec.pageInSec += 1;

        const page = document.createElement('div');
        page.className = 'page';
        page.style.width = sec.w + 'pt';
        page.style.height = sec.h + 'pt';
        page.style.padding = sec.mt + 'pt ' + sec.mr + 'pt ' + sec.mb + 'pt ' + sec.ml + 'pt';
        if (sec.pageBg) page.style.background = sec.pageBg;
        if (sec.pgBdrTop) page.style.borderTop = sec.pgBdrTop;
        if (sec.pgBdrRight) page.style.borderRight = sec.pgBdrRight;
        if (sec.pgBdrBottom) page.style.borderBottom = sec.pgBdrBottom;
        if (sec.pgBdrLeft) page.style.borderLeft = sec.pgBdrLeft;

        const hdrMarkup = (sec.titlePg && isFirstInSec) ? sec.hdrFirstHtml : sec.hdrHtml;
        let hdr = null;
        if (hdrMarkup) {
          hdr = document.createElement('div');
          hdr.className = 'page-header';
          hdr.style.top = sec.hdrDist + 'pt';
          hdr.style.left = sec.ml + 'pt';
          hdr.style.right = sec.mr + 'pt';
          hdr.innerHTML = hdrMarkup;
          page.appendChild(hdr);
        }

        const body = document.createElement('div');
        body.className = 'page-body';
        body.style.width = sec.contentW + 'pt';
        page.appendChild(body);

        const ftrMarkup = (sec.titlePg && isFirstInSec) ? sec.ftrFirstHtml : sec.ftrHtml;
        let ftr = null;
        if (ftrMarkup) {
          ftr = document.createElement('div');
          ftr.className = 'page-footer';
          ftr.style.bottom = sec.ftrDist + 'pt';
          ftr.style.left = sec.ml + 'pt';
          ftr.style.right = sec.mr + 'pt';
          ftr.innerHTML = ftrMarkup;
          page.appendChild(ftr);
        }

        desk.appendChild(page);
        const hdrH = hdr ? (hdr.getBoundingClientRect().height / PT_TO_PX) : 0;
        const ftrH = ftr ? (ftr.getBoundingClientRect().height / PT_TO_PX) : 0;
        const effTop = Math.max(sec.mt, hdr ? (sec.hdrDist + hdrH + 6) : sec.mt);
        const effBottom = Math.max(sec.mb, ftr ? (sec.ftrDist + ftrH + 6) : sec.mb);
        page.style.paddingTop = effTop + 'pt';
        page.style.paddingBottom = effBottom + 'pt';
        const maxBodyPx = Math.max(120, (sec.h - effTop - effBottom) * PT_TO_PX);
        return { page, body, maxBodyPx, sec };
      }

      function isKeepNext(el) {
        if (!el || el.nodeType !== 1) return false;
        if (el.getAttribute('data-keep-next') === '1') return true;
        return /^H[1-6]$/.test(el.tagName);
      }

      function hasVisibleContent(el) {
        if (!el) return false;
        if (el.textContent && el.textContent.trim().length > 0) return true;
        return Boolean(el.querySelector('img, svg, table, hr, .docx-textbox, .docx-field-page, .docx-field-numpages, .docx-math, .docx-math-block'));
      }

      function moveKeepNextTail(current) {
        const carry = [];
        while (current.body.children.length > 1) {
          const last = current.body.lastElementChild;
          if (isKeepNext(last)) {
            current.body.removeChild(last);
            carry.unshift(last);
          } else {
            break;
          }
        }
        return carry;
      }

      function pushNewPageWithCarry(current, sec) {
        const carry = moveKeepNextTail(current);
        const next = createPage(sec);
        for (const el of carry) {
          next.body.appendChild(el);
        }
        return next;
      }

      function appendSimpleNode(node, sec, current) {
        current.body.appendChild(node);
        if (current.body.scrollHeight > current.maxBodyPx + 1 && current.body.childNodes.length > 1) {
          current.body.removeChild(node);
          current = pushNewPageWithCarry(current, sec);
          current.body.appendChild(node);
        }
        return current;
      }

      function appendTableWithSplit(tableEl, sec, current) {
        current.body.appendChild(tableEl);
        if (current.body.scrollHeight <= current.maxBodyPx + 1) {
          return current;
        }
        current.body.removeChild(tableEl);

        const colgroup = tableEl.querySelector(':scope > colgroup');
        const thead = tableEl.querySelector(':scope > thead');
        const tfoot = tableEl.querySelector(':scope > tfoot');
        const tbodies = Array.from(tableEl.querySelectorAll(':scope > tbody'));
        const rows = tbodies.length > 0
          ? tbodies.flatMap((tb) => Array.from(tb.children).filter((c) => c.tagName === 'TR'))
          : Array.from(tableEl.children).filter((c) => c.tagName === 'TR');

        if (rows.length === 0) {
          return appendSimpleNode(tableEl, sec, current);
        }

        function createChunkTable(isContinuation) {
          const tbl = tableEl.cloneNode(false);
          if (isContinuation) tbl.removeAttribute('id');
          if (colgroup) tbl.appendChild(colgroup.cloneNode(true));
          if (thead) tbl.appendChild(thead.cloneNode(true));
          const tb = document.createElement('tbody');
          tbl.appendChild(tb);
          return { tbl, tb };
        }

        let chunk = createChunkTable(false);
        chunk.tb.appendChild(rows[0]);
        current.body.appendChild(chunk.tbl);

        if (current.body.scrollHeight > current.maxBodyPx + 1 && current.body.children.length > 1) {
          current.body.removeChild(chunk.tbl);
          current = pushNewPageWithCarry(current, sec);
          current.body.appendChild(chunk.tbl);
        }

        for (let i = 1; i < rows.length; i++) {
          chunk.tb.appendChild(rows[i]);
          if (current.body.scrollHeight > current.maxBodyPx + 1) {
            if (chunk.tb.children.length > 1) {
              chunk.tb.removeChild(rows[i]);
              current = createPage(sec);
              chunk = createChunkTable(true);
              chunk.tb.appendChild(rows[i]);
              current.body.appendChild(chunk.tbl);
            } else if (current.body.children.length > 1) {
              current.body.removeChild(chunk.tbl);
              current = pushNewPageWithCarry(current, sec);
              current.body.appendChild(chunk.tbl);
            }
          }
        }

        if (tfoot) {
          chunk.tbl.appendChild(tfoot.cloneNode(true));
        }
        return current;
      }

      function processNode(node, sec, current) {
        if (node.nodeType === 3 && !node.textContent.trim()) {
          return current;
        }
        if (node.nodeType === 1 && node.classList &&
            (node.classList.contains('page-break') || node.classList.contains('inline-page-break'))) {
          if (current.body.childNodes.length > 0) {
            current = createPage(sec);
          }
          return current;
        }

        if (node.nodeType === 1 && node.tagName === 'TABLE') {
          return appendTableWithSplit(node, sec, current);
        }

        if (node.nodeType === 1 && node.querySelector) {
          const brk = node.querySelector('.inline-page-break, .page-break');
          if (brk && node.tagName !== 'TABLE' && node.tagName !== 'THEAD' && node.tagName !== 'TBODY') {
            const originalId = node.getAttribute('id');
            const beforeRange = document.createRange();
            beforeRange.setStart(node, 0);
            beforeRange.setEndBefore(brk);
            const beforeEl = node.cloneNode(false);
            beforeEl.appendChild(beforeRange.cloneContents());

            const afterRange = document.createRange();
            afterRange.setStartAfter(brk);
            afterRange.setEnd(node, node.childNodes.length);
            const afterEl = node.cloneNode(false);
            afterEl.removeAttribute('id');
            afterEl.appendChild(afterRange.cloneContents());

            const beforeVisible = hasVisibleContent(beforeEl);
            if (beforeVisible) {
              current = appendSimpleNode(beforeEl, sec, current);
            } else if (originalId) {
              afterEl.setAttribute('id', originalId);
            }

            if (current.body.childNodes.length > 0 || beforeVisible) {
              current = createPage(sec);
            }

            if (hasVisibleContent(afterEl) || afterEl.querySelector('.inline-page-break, .page-break')) {
              current = processNode(afterEl, sec, current);
            }
            return current;
          }
        }

        return appendSimpleNode(node, sec, current);
      }

      function preloadAllImages() {
        const urls = new Set();
        function collect(root) {
          if (!root) return;
          root.querySelectorAll('img').forEach((img) => {
            const src = img.getAttribute('src');
            if (src) urls.add(src);
          });
        }
        collect(staging);
        staging.querySelectorAll('template').forEach((t) => collect(t.content));
        const hdrTpl = document.getElementById('hdr-tpl');
        const ftrTpl = document.getElementById('ftr-tpl');
        if (hdrTpl) collect(hdrTpl.content);
        if (ftrTpl) collect(ftrTpl.content);
        if (urls.size === 0) return Promise.resolve();
        const loaders = Array.from(urls).map((src) => new Promise((resolve) => {
          const probe = new Image();
          probe.onload = resolve;
          probe.onerror = resolve;
          probe.src = src;
          if (probe.complete) resolve();
        }));
        return Promise.race([
          Promise.all(loaders),
          new Promise((r) => setTimeout(r, 1500))
        ]);
      }

      async function runLayout() {
        if (document.fonts && document.fonts.ready) {
          await Promise.race([
            document.fonts.ready,
            new Promise((r) => setTimeout(r, 800))
          ]);
        }
        await preloadAllImages();

        const sectionEls = Array.from(staging.querySelectorAll(':scope > section.doc-section'));
        const sectionPlans = sectionEls.length > 0
          ? sectionEls.map((el) => ({ spec: readSectionSpec(el), container: el }))
          : [{ spec: readSectionSpec(null), container: staging }];

        let maxSectionW = defaults.w;
        let current = null;

        sectionPlans.forEach((plan, secIdx) => {
          const { spec, container } = plan;
          if (spec.w > maxSectionW) maxSectionW = spec.w;
          const nodes = Array.from(container.childNodes).filter(
            (n) => !(n.nodeType === 3 && !n.textContent.trim())
          );
          if (secIdx === 0 || nodes.length > 0) {
            current = createPage(spec);
          }
          for (const node of nodes) {
            current = processNode(node, spec, current);
          }
        });

        if (desk.children.length === 0) {
          createPage(sectionPlans[0].spec);
        }
        desk.style.minWidth = (maxSectionW + 18) + 'pt';

        staging.remove();

        const pages = Array.from(desk.querySelectorAll('.page'));
        const totalPages = Math.max(1, pages.length);
        pages.forEach((p, idx) => {
          p.querySelectorAll('.docx-field-page').forEach((el) => {
            el.textContent = String(idx + 1);
          });
          p.querySelectorAll('.docx-field-numpages').forEach((el) => {
            el.textContent = String(totalPages);
          });
        });

        function reportViewport(fromUserScroll) {
          const viewMid = window.scrollY + window.innerHeight * 0.35;
          let currentIdx = 0;
          for (let i = 0; i < pages.length; i++) {
            const top = pages[i].offsetTop;
            if (top <= viewMid) {
              currentIdx = i;
            } else {
              break;
            }
          }
          if (window.OpisBridge) {
            window.OpisBridge.onViewportChanged(currentIdx, totalPages, Math.round(window.scrollY), Boolean(fromUserScroll));
          }
        }

        let scrollTimer = null;
        window.addEventListener('scroll', () => {
          if (scrollTimer) return;
          scrollTimer = setTimeout(() => {
            scrollTimer = null;
            reportViewport(true);
          }, 120);
        }, { passive: true });

        const targetScrollY = $initialScrollY;
        if (targetScrollY > 0) {
          setTimeout(() => {
            window.scrollTo(0, targetScrollY);
            reportViewport(false);
          }, 60);
        } else {
          setTimeout(() => reportViewport(false), 60);
        }
      }

      runLayout();
    })();
  </script>
</body>
</html>
    """.trimIndent()
}
