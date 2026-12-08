package com.opis365.viewer.ui.viewer

import android.annotation.SuppressLint
import android.content.Intent
import android.net.Uri
import android.view.GestureDetector
import android.view.MotionEvent
import android.view.ViewGroup
import android.webkit.JavascriptInterface
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.SavedReadingPosition
import uniffi.opis_core.PrintDocument
import java.io.File

@OptIn(ExperimentalMaterial3Api::class)
@SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility")
@Composable
fun PrintDocumentViewer(
    document: PrintDocument,
    readingTheme: ReadingTheme,
    isDarkSurface: Boolean,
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

    val deskBgHex = remember(readingTheme, isDarkSurface) {
        when {
            isDarkSurface -> "#141414"
            readingTheme == ReadingTheme.SEPIA -> "#E2D8C0"
            else -> "#E6E3DC"
        }
    }

    val fullHtml = remember(document, deskBgHex) {
        buildPaginatedPrintHtml(
            doc = document,
            deskBgHex = deskBgHex,
            initialScrollY = initialPosition.scrollOffset,
        )
    }

    var webViewRef by remember { mutableStateOf<WebView?>(null) }
    var baselineScale by remember { mutableFloatStateOf(0f) }
    var currentScale by remember { mutableFloatStateOf(0f) }

    val zoomRatio = if (baselineScale > 0f && currentScale > 0f) {
        (currentScale / baselineScale).coerceAtLeast(0.5f)
    } else {
        1f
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
                        fun onViewportChanged(pageZero: Int, totalPages: Int, scrollY: Int) {
                            post {
                                latestOnPageChanged(pageZero, totalPages.coerceAtLeast(1))
                                latestOnPositionChanged(
                                    SavedReadingPosition(
                                        pageOrRow = pageZero.coerceAtLeast(0),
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

                    val baseUri = Uri.fromFile(File(document.imageCacheDir)).toString().trimEnd('/') + "/"
                    loadDataWithBaseURL(baseUri, fullHtml, "text/html", "UTF-8", null)
                    webViewRef = this
                }
            },
            update = { wv ->
                wv.evaluateJavascript(
                    "document.documentElement.style.setProperty('--desk-bg', '$deskBgHex');",
                    null,
                )
            },
        )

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
    val headerMarkup = doc.headerHtml.orEmpty()
    val footerMarkup = doc.footerHtml.orEmpty()

    return """
<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1.0, maximum-scale=5.0, user-scalable=yes"/>
<style>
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
    font-family: Georgia, 'Times New Roman', serif;
    font-size: 11pt;
    line-height: 1.2;
    -webkit-text-size-adjust: 100%;
  }
  #desk {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 16pt 12pt 88pt 12pt;
    gap: 14pt;
    min-width: ${pageW + 24f}pt;
  }
  .page {
    width: ${pageW}pt;
    min-height: ${pageH}pt;
    background: #FFFFFF;
    color: #111111;
    padding: ${mTop}pt ${mRight}pt ${mBottom}pt ${mLeft}pt;
    box-shadow: 0 3px 12px rgba(0, 0, 0, 0.24);
    border-radius: 2pt;
    position: relative;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .page-header {
    font-size: 9pt;
    color: #555555;
    padding-bottom: 6pt;
    margin-bottom: 6pt;
    border-bottom: 0.5pt solid #e5e7eb;
  }
  .page-body {
    flex: 1;
    width: ${contentW}pt;
    overflow-wrap: break-word;
    word-wrap: break-word;
  }
  .page-footer {
    font-size: 8.5pt;
    color: #555555;
    padding-top: 6pt;
    margin-top: 8pt;
    border-top: 0.5pt solid #e5e7eb;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 8pt;
  }
  .page-footer-content {
    flex: 1;
  }
  .page-num {
    font-family: sans-serif;
    font-size: 8pt;
    color: #777777;
    white-space: nowrap;
  }
  .doc-table {
    width: 100%;
    border-collapse: collapse;
    margin: 8pt 0;
    font-size: 10pt;
  }
  .doc-table th, .doc-table td {
    border: 0.6pt solid #9ca3af;
    padding: 4pt 6pt;
    text-align: left;
    vertical-align: top;
    overflow-wrap: break-word;
  }
  .doc-table p {
    margin-top: 0;
    margin-bottom: 2pt;
  }
  img {
    max-width: 100%;
    height: auto;
  }
  a {
    color: #1a56db;
  }
  #staging {
    position: absolute;
    left: -99999px;
    top: 0;
    width: ${contentW}pt;
    visibility: hidden;
  }
  .page-break {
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
      const hdrHtml = document.getElementById('hdr-tpl').innerHTML.trim();
      const ftrHtml = document.getElementById('ftr-tpl').innerHTML.trim();

      const ptToPx = 96.0 / 72.0;
      const pageHeightPx = ${pageH} * ptToPx;
      const verticalChromePx = (${mTop} + ${mBottom}) * ptToPx;
      const approxHeaderPx = hdrHtml ? 34 : 0;
      const approxFooterPx = 30;
      const maxBodyHeightPx = Math.max(180, pageHeightPx - verticalChromePx - approxHeaderPx - approxFooterPx);

      function createPage() {
        const page = document.createElement('div');
        page.className = 'page';
        if (hdrHtml) {
          const hdr = document.createElement('div');
          hdr.className = 'page-header';
          hdr.innerHTML = hdrHtml;
          page.appendChild(hdr);
        }
        const body = document.createElement('div');
        body.className = 'page-body';
        page.appendChild(body);
        const ftr = document.createElement('div');
        ftr.className = 'page-footer';
        const ftrContent = document.createElement('div');
        ftrContent.className = 'page-footer-content';
        ftrContent.innerHTML = ftrHtml;
        const pageNum = document.createElement('div');
        pageNum.className = 'page-num';
        ftr.appendChild(ftrContent);
        ftr.appendChild(pageNum);
        page.appendChild(ftr);
        desk.appendChild(page);
        return { page, body, pageNum };
      }

      const nodes = Array.from(staging.childNodes);
      let current = createPage();

      for (const node of nodes) {
        if (node.nodeType === 3 && !node.textContent.trim()) {
          continue;
        }
        if (node.nodeType === 1 && node.classList && node.classList.contains('page-break')) {
          if (current.body.childNodes.length > 0) {
            current = createPage();
          }
          continue;
        }
        current.body.appendChild(node);
        // Check if node contains an internal page-break div
        if (node.nodeType === 1 && node.querySelector && node.querySelector('.page-break')) {
          // Allow natural continuation after explicit break
        }
        if (current.body.scrollHeight > maxBodyHeightPx && current.body.childNodes.length > 1) {
          current.body.removeChild(node);
          current = createPage();
          current.body.appendChild(node);
        }
      }

      staging.remove();

      const pages = Array.from(desk.querySelectorAll('.page'));
      const totalPages = Math.max(1, pages.length);
      pages.forEach((p, idx) => {
        const numEl = p.querySelector('.page-num');
        if (numEl) {
          numEl.textContent = (idx + 1) + ' / ' + totalPages;
        }
      });

      function reportViewport() {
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
          window.OpisBridge.onViewportChanged(currentIdx, totalPages, Math.round(window.scrollY));
        }
      }

      let scrollTimer = null;
      window.addEventListener('scroll', () => {
        if (scrollTimer) return;
        scrollTimer = setTimeout(() => {
          scrollTimer = null;
          reportViewport();
        }, 120);
      }, { passive: true });

      const targetScrollY = $initialScrollY;
      if (targetScrollY > 0) {
        setTimeout(() => {
          window.scrollTo(0, targetScrollY);
          reportViewport();
        }, 60);
      } else {
        setTimeout(reportViewport, 60);
      }
    })();
  </script>
</body>
</html>
    """.trimIndent()
}
