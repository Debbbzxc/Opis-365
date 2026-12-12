package com.opis365.viewer.ui.viewer

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import java.io.ByteArrayInputStream
import java.io.File
import java.net.URLConnection

internal const val VIRTUAL_APP_HOST = "appassets.androidplatform.net"
internal const val VIRTUAL_APP_ORIGIN = "https://$VIRTUAL_APP_HOST/"
internal const val VIRTUAL_FONTS_BASE_URL = "${VIRTUAL_APP_ORIGIN}assets/fonts/"
internal const val VIRTUAL_MEDIA_BASE_URL = "${VIRTUAL_APP_ORIGIN}doc_media/"

private const val VIRTUAL_FONTS_PATH_PREFIX = "/assets/fonts/"
private const val VIRTUAL_MEDIA_PATH_PREFIX = "/doc_media/"

/**
 * Defensive click interceptor injected into WebView HTML to drop non-allowlisted link schemes
 * (`javascript:`, `file:`, `content:`, `intent:`, etc.) before navigation begins.
 */
internal val DEFENSIVE_LINK_CLICK_JS = """
    document.addEventListener('click', function(ev) {
      const anchor = ev.target && ev.target.closest ? ev.target.closest('a[href]') : null;
      if (!anchor) return;
      const rawHref = (anchor.getAttribute('href') || '').trim();
      const normalized = rawHref.replace(/[\u0000-\u0020]+/g, '').toLowerCase();
      if (!normalized || normalized.startsWith('#') ||
          normalized.startsWith('http://') ||
          normalized.startsWith('https://') ||
          normalized.startsWith('mailto:')) {
        return;
      }
      ev.preventDefault();
      ev.stopPropagation();
    }, true);
""".trimIndent()

/**
 * Tracks WebView zoom scale via [WebViewClient.onScaleChanged] without reading the
 * deprecated [WebView.getScale] property.
 */
@Stable
class WebViewScaleState {
    var baselineScale by mutableFloatStateOf(0f)
        private set
    var currentScale by mutableFloatStateOf(0f)
        private set

    val zoomRatio: Float
        get() = if (baselineScale > 0f && currentScale > 0f) {
            (currentScale / baselineScale).coerceAtLeast(0.5f)
        } else {
            1f
        }

    fun onScaleChanged(oldScale: Float, newScale: Float) {
        if (newScale <= 0f) return
        if (baselineScale <= 0f) {
            baselineScale = if (oldScale > 0f && newScale > oldScale) oldScale else newScale
        } else if (newScale < baselineScale) {
            baselineScale = newScale
        }
        currentScale = newScale
    }

    fun onZoomReset() {
        if (baselineScale > 0f) {
            currentScale = baselineScale
        }
    }

    fun reset() {
        baselineScale = 0f
        currentScale = 0f
    }
}

@Composable
fun rememberWebViewScaleState(): WebViewScaleState = remember { WebViewScaleState() }

/**
 * Resets WebView pinch zoom back to the tracked baseline scale (or overview fit).
 */
fun resetWebViewZoom(
    webView: WebView?,
    scaleState: WebViewScaleState,
) {
    val wv = webView ?: return
    val baseline = scaleState.baselineScale
    val current = scaleState.currentScale
    if (baseline > 0f && current > baseline) {
        val factor = (baseline / current).coerceIn(0.05f, 1.0f)
        wv.zoomBy(factor)
        scaleState.onZoomReset()
    } else {
        var steps = 0
        while (steps < 20 && wv.zoomOut()) {
            steps++
        }
        scaleState.onZoomReset()
    }
}

/**
 * Configures a hardened document [WebView] backed by the virtual origin
 * `https://appassets.androidplatform.net/` so bundled fonts and extracted media load
 * without enabling `file://` access or arbitrary network requests.
 */
@SuppressLint("SetJavaScriptEnabled")
fun configureSecureDocumentWebView(
    webView: WebView,
    imageCacheDirProvider: () -> String,
    scaleState: WebViewScaleState,
    onPageFinished: ((WebView) -> Unit)? = null,
) {
    val appContext = webView.context.applicationContext
    webView.settings.apply {
        javaScriptEnabled = true
        allowFileAccess = false
        allowContentAccess = false
        // Network requests are strictly blocked in shouldInterceptRequest below;
        // blockNetworkLoads must remain false so WebView forwards https://appassets.androidplatform.net/
        // to shouldInterceptRequest.
        blockNetworkLoads = false
        builtInZoomControls = true
        displayZoomControls = false
        useWideViewPort = true
        loadWithOverviewMode = true
        setSupportZoom(true)
        textZoom = 100
    }

    webView.webViewClient = object : WebViewClient() {
        override fun shouldOverrideUrlLoading(
            view: WebView?,
            request: WebResourceRequest?,
        ): Boolean = shouldOverrideSafeExternalUrl(webView.context, request?.url)

        override fun shouldInterceptRequest(
            view: WebView?,
            request: WebResourceRequest?,
        ): WebResourceResponse = interceptVirtualAssetRequest(
            context = appContext,
            imageCacheDir = imageCacheDirProvider(),
            url = request?.url,
        )

        override fun onScaleChanged(view: WebView?, oldScale: Float, newScale: Float) {
            super.onScaleChanged(view, oldScale, newScale)
            scaleState.onScaleChanged(oldScale, newScale)
        }

        override fun onPageFinished(view: WebView?, url: String?) {
            super.onPageFinished(view, url)
            if (view != null) {
                onPageFinished?.invoke(view)
            }
        }
    }
}

/**
 * Handles navigation requests from a document WebView: opens `http`, `https`, and `mailto`
 * links externally via [Intent.ACTION_VIEW] (excluding the internal virtual origin) and blocks
 * all other schemes. Always returns `true` so WebView never navigates away from the document.
 */
fun shouldOverrideSafeExternalUrl(
    context: Context,
    url: Uri?,
): Boolean {
    if (url == null) return true
    val scheme = url.scheme?.lowercase()
    if (scheme == "http" || scheme == "https" || scheme == "mailto") {
        if (scheme == "https" && url.host.equals(VIRTUAL_APP_HOST, ignoreCase = true)) {
            return true
        }
        runCatching {
            val intent = Intent(Intent.ACTION_VIEW, url).apply {
                if (context !is Activity) {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
            }
            context.startActivity(intent)
        }
    }
    return true
}

/**
 * Serves only bundled fonts under `/assets/fonts/` and canonical files inside [imageCacheDir]
 * under `/doc_media/` on `https://appassets.androidplatform.net/`. Every URL outside the
 * virtual origin receives an empty 403 [WebResourceResponse].
 */
fun interceptVirtualAssetRequest(
    context: Context,
    imageCacheDir: String,
    url: Uri?,
): WebResourceResponse {
    if (url == null) return emptyWebResourceResponse(403, "Forbidden")
    val isVirtualOrigin = url.scheme.equals("https", ignoreCase = true) &&
        url.host.equals(VIRTUAL_APP_HOST, ignoreCase = true) &&
        url.port == -1 &&
        url.userInfo == null
    if (!isVirtualOrigin) {
        return emptyWebResourceResponse(403, "Forbidden")
    }

    val rawPath = url.path ?: return emptyWebResourceResponse(404, "Not Found")
    return when {
        rawPath.startsWith(VIRTUAL_FONTS_PATH_PREFIX) -> {
            val relPath = rawPath.removePrefix(VIRTUAL_FONTS_PATH_PREFIX)
            if (!isSafeRelativePath(relPath)) {
                return emptyWebResourceResponse(403, "Forbidden")
            }
            val stream = runCatching { context.assets.open("fonts/$relPath") }.getOrNull()
                ?: return emptyWebResourceResponse(404, "Not Found")
            WebResourceResponse(
                guessAssetMimeType(relPath),
                null,
                200,
                "OK",
                emptyMap(),
                stream,
            )
        }

        rawPath.startsWith(VIRTUAL_MEDIA_PATH_PREFIX) -> {
            val relPath = rawPath.removePrefix(VIRTUAL_MEDIA_PATH_PREFIX)
            if (!isSafeRelativePath(relPath)) {
                return emptyWebResourceResponse(403, "Forbidden")
            }
            val trimmedCacheDir = imageCacheDir.trim()
            if (trimmedCacheDir.isEmpty()) {
                return emptyWebResourceResponse(404, "Not Found")
            }
            val cacheRoot = runCatching { File(trimmedCacheDir).canonicalFile }.getOrNull()
                ?: return emptyWebResourceResponse(404, "Not Found")
            val targetFile = runCatching { File(cacheRoot, relPath).canonicalFile }.getOrNull()
                ?: return emptyWebResourceResponse(403, "Forbidden")
            val rootPrefix = if (cacheRoot.path.endsWith(File.separator)) {
                cacheRoot.path
            } else {
                cacheRoot.path + File.separator
            }
            if (!targetFile.path.startsWith(rootPrefix)) {
                return emptyWebResourceResponse(403, "Forbidden")
            }
            if (!targetFile.isFile || !targetFile.canRead()) {
                return emptyWebResourceResponse(404, "Not Found")
            }
            val stream = runCatching { targetFile.inputStream() }.getOrNull()
                ?: return emptyWebResourceResponse(404, "Not Found")
            WebResourceResponse(
                guessAssetMimeType(targetFile.name),
                null,
                200,
                "OK",
                emptyMap(),
                stream,
            )
        }

        else -> emptyWebResourceResponse(404, "Not Found")
    }
}

/**
 * Generates `@font-face` rules for the bundled OFL fonts (`Carlito`, `Caladea`,
 * `Liberation Sans`, `Liberation Serif`, `Liberation Mono`) mapped to common Office font
 * family names.
 */
fun buildBundledFontFaceCss(
    fontBaseUrl: String = VIRTUAL_FONTS_BASE_URL,
): String {
    val normalizedBase = if (fontBaseUrl.endsWith("/")) fontBaseUrl else "$fontBaseUrl/"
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
                        "  @font-face { font-family: '$family'; src: url('${normalizedBase}${v.file}') format('truetype'); font-weight: ${v.weight}; font-style: ${v.style}; }",
                    )
                }
            }
        }
    }
}

private fun isSafeRelativePath(relativePath: String): Boolean {
    if (relativePath.isEmpty()) return false
    if (relativePath.contains('\u0000') || relativePath.contains('\\')) return false
    if (relativePath.startsWith('/')) return false
    return relativePath.split('/').all { segment ->
        segment.isNotEmpty() && segment != "." && segment != ".."
    }
}

private fun guessAssetMimeType(fileName: String): String {
    val ext = fileName.substringAfterLast('.', "").lowercase()
    return when (ext) {
        "ttf" -> "font/ttf"
        "otf" -> "font/otf"
        "woff" -> "font/woff"
        "woff2" -> "font/woff2"
        "png" -> "image/png"
        "jpg", "jpeg" -> "image/jpeg"
        "gif" -> "image/gif"
        "webp" -> "image/webp"
        "svg" -> "image/svg+xml"
        "bmp" -> "image/bmp"
        "ico" -> "image/x-icon"
        "tif", "tiff" -> "image/tiff"
        "avif" -> "image/avif"
        "css" -> "text/css"
        "js" -> "application/javascript"
        "html", "htm" -> "text/html"
        else -> URLConnection.guessContentTypeFromName(fileName) ?: "application/octet-stream"
    }
}

private fun emptyWebResourceResponse(
    statusCode: Int,
    reasonPhrase: String,
): WebResourceResponse = WebResourceResponse(
    "text/plain",
    "UTF-8",
    statusCode,
    reasonPhrase,
    emptyMap(),
    ByteArrayInputStream(ByteArray(0)),
)
