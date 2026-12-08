package com.opis365.viewer

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.ResolvedDocumentFile
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.ui.theme.Opis365Theme
import com.opis365.viewer.ui.viewer.LoadedDocumentContent
import com.opis365.viewer.ui.viewer.ViewerScreen
import com.opis365.viewer.ui.viewer.ViewerUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.OpisException
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

class ViewerActivity : ComponentActivity() {

    companion object {
        const val EXTRA_FROM_HOME = "com.opis365.viewer.EXTRA_FROM_HOME"
        const val EXTRA_FALLBACK_PATH = "com.opis365.viewer.EXTRA_FALLBACK_PATH"
    }

    private val app: OpisApplication by lazy { application as OpisApplication }

    private var uiState by mutableStateOf<ViewerUiState>(ViewerUiState.Loading("document"))
    private var currentUriString by mutableStateOf<String?>(null)
    private var resolvedFile: ResolvedDocumentFile? = null
    private var launchedExternally by mutableStateOf(true)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        handleIntent(intent)

        setContent {
            val prefs by app.repository.preferencesFlow.collectAsStateWithLifecycle(
                initialValue = AppPreferences(),
            )
            val recents by app.repository.recentDocumentsFlow.collectAsStateWithLifecycle(
                initialValue = emptyList(),
            )
            val isPinned = recents.any { it.uriString == currentUriString && it.isPinned }

            Opis365Theme(
                readingTheme = prefs.readingTheme,
                useDynamicColor = prefs.useDynamicColor,
            ) {
                ViewerScreen(
                    state = uiState,
                    preferences = prefs,
                    launchedExternally = launchedExternally,
                    isPinned = isPinned,
                    engine = app.engine,
                    onNavigateBack = { finish() },
                    onOpenHome = {
                        val home = Intent(this, MainActivity::class.java).apply {
                            addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                        }
                        startActivity(home)
                    },
                    onTogglePin = {
                        val uriStr = currentUriString ?: return@ViewerScreen
                        lifecycleScope.launch { app.repository.togglePin(uriStr) }
                    },
                    onUnlockWithPassword = { password -> unlockCurrentPdf(password) },
                    onShareFile = { path, mime -> shareLocalFile(path, mime) },
                    onPrintPdf = { path, name -> printPdfFile(path, name) },
                    onSelectTheme = { t -> lifecycleScope.launch { app.repository.setReadingTheme(t) } },
                    onToggleDynamicColor = { e -> lifecycleScope.launch { app.repository.setDynamicColor(e) } },
                    onToggleInvertPdf = { e -> lifecycleScope.launch { app.repository.setInvertPdfInDark(e) } },
                    onChangeFontScale = { s -> lifecycleScope.launch { app.repository.setFontScale(s) } },
                    onToggleWrapCode = { w -> lifecycleScope.launch { app.repository.setWrapCodeLines(w) } },
                    onSavePosition = { pos ->
                        val uriStr = currentUriString ?: return@ViewerScreen
                        lifecycleScope.launch { app.repository.saveReadingPosition(uriStr, pos) }
                    },
                    onImmersiveChanged = { immersive -> applyImmersiveSystemBars(immersive) },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIntent(intent)
    }

    override fun onDestroy() {
        val current = (uiState as? ViewerUiState.Ready)?.content
        if (current is LoadedDocumentContent.Sheet) {
            runCatching { current.handle.destroy() }
        } else if (current is LoadedDocumentContent.PlainCode) {
            runCatching { current.handle.destroy() }
        }
        super.onDestroy()
    }

    private fun handleIntent(intent: Intent?) {
        val safeIntent = intent ?: run {
            uiState = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            return
        }
        @Suppress("DEPRECATION")
        val uri: Uri? = safeIntent.data ?: safeIntent.getParcelableExtra(Intent.EXTRA_STREAM)
        if (uri == null) {
            uiState = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            return
        }

        launchedExternally = !safeIntent.getBooleanExtra(EXTRA_FROM_HOME, false)
        val fallbackPath = safeIntent.getStringExtra(EXTRA_FALLBACK_PATH)
        val mimeHint = safeIntent.type
        currentUriString = uri.toString()
        uiState = ViewerUiState.Loading(uri.lastPathSegment?.substringAfterLast('/') ?: "document")

        lifecycleScope.launch {
            try {
                val resolved = app.repository.resolveUriToLocalFile(uri, mimeHint, fallbackPath)
                resolvedFile = resolved
                uiState = ViewerUiState.Loading(resolved.displayName)

                val meta = app.engine.inspectMeta(resolved.localPath, resolved.mimeType)
                val readyContent: LoadedDocumentContent = when (meta.format) {
                    DocumentFormat.PDF -> {
                        val info = app.engine.loadPdfInfo(resolved.localPath)
                        if (info.isEncrypted) {
                            uiState = ViewerUiState.PasswordPrompt(fileName = resolved.displayName)
                            return@launch
                        }
                        LoadedDocumentContent.Pdf(resolved.localPath, info)
                    }
                    DocumentFormat.DOCX, DocumentFormat.ODT, DocumentFormat.RTF -> {
                        LoadedDocumentContent.PrintDoc(app.engine.loadWordPrint(resolved.localPath))
                    }
                    DocumentFormat.MD -> {
                        LoadedDocumentContent.RichText(app.engine.loadMarkdown(resolved.localPath))
                    }
                    DocumentFormat.XLSX, DocumentFormat.XLS, DocumentFormat.ODS,
                    DocumentFormat.CSV, DocumentFormat.TSV -> {
                        LoadedDocumentContent.Sheet(app.engine.openSheetHandle(resolved.localPath))
                    }
                    DocumentFormat.PPTX, DocumentFormat.ODP -> {
                        LoadedDocumentContent.Slides(app.engine.loadPresentation(resolved.localPath))
                    }
                    DocumentFormat.TXT, DocumentFormat.JSON, DocumentFormat.XML, DocumentFormat.LOG -> {
                        LoadedDocumentContent.PlainCode(app.engine.openTextHandle(resolved.localPath))
                    }
                    DocumentFormat.UNKNOWN -> {
                        uiState = ViewerUiState.Error(
                            title = "Unsupported file format",
                            detail = "${resolved.displayName} is not one of the supported document formats.",
                        )
                        return@launch
                    }
                }

                val rawMeta = when (readyContent) {
                    is LoadedDocumentContent.Pdf -> readyContent.info.metadata
                    is LoadedDocumentContent.PrintDoc -> readyContent.doc.metadata
                    is LoadedDocumentContent.RichText -> readyContent.doc.metadata
                    is LoadedDocumentContent.Sheet -> readyContent.handle.metadata()
                    is LoadedDocumentContent.Slides -> readyContent.presentation.metadata
                    is LoadedDocumentContent.PlainCode -> readyContent.handle.metadata()
                }
                val finalMeta = rawMeta.copy(fileName = resolved.displayName)
                val savedPos = app.repository.getSavedPosition(resolved.uriString)

                app.repository.recordOpenedDocument(resolved, finalMeta)
                uiState = ViewerUiState.Ready(
                    localPath = resolved.localPath,
                    metadata = finalMeta,
                    content = readyContent,
                    initialPosition = savedPos,
                )
            } catch (e: OpisException.PasswordRequired) {
                uiState = ViewerUiState.PasswordPrompt(
                    fileName = resolvedFile?.displayName ?: "Document",
                )
            } catch (e: Exception) {
                uiState = ViewerUiState.Error(
                    title = "Unable to open document",
                    detail = e.localizedMessage ?: "The file may be damaged or inaccessible.",
                )
            }
        }
    }

    private fun unlockCurrentPdf(password: String) {
        val resolved = resolvedFile ?: return
        uiState = ViewerUiState.PasswordPrompt(
            fileName = resolved.displayName,
            errorText = null,
            isSubmitting = true,
        )
        lifecycleScope.launch {
            try {
                val (unlockedPath, info) = app.engine.unlockPdf(resolved.localPath, password)
                val finalMeta = info.metadata.copy(fileName = resolved.displayName)
                val savedPos = app.repository.getSavedPosition(resolved.uriString)
                app.repository.recordOpenedDocument(resolved, finalMeta)
                uiState = ViewerUiState.Ready(
                    localPath = unlockedPath,
                    metadata = finalMeta,
                    content = LoadedDocumentContent.Pdf(unlockedPath, info, unlockedPassword = password),
                    initialPosition = savedPos,
                )
            } catch (_: OpisException.InvalidPassword) {
                uiState = ViewerUiState.PasswordPrompt(
                    fileName = resolved.displayName,
                    errorText = "Incorrect password. Try again.",
                    isSubmitting = false,
                )
            } catch (e: Exception) {
                uiState = ViewerUiState.PasswordPrompt(
                    fileName = resolved.displayName,
                    errorText = e.localizedMessage ?: "Could not decrypt PDF.",
                    isSubmitting = false,
                )
            }
        }
    }

    private fun shareLocalFile(path: String, mimeType: String) {
        val src = File(path)
        if (!src.exists()) return
        lifecycleScope.launch(Dispatchers.IO) {
            val shareDir = File(cacheDir, "opened_docs").apply { mkdirs() }
            val shareFile = if (src.parentFile == shareDir) src else {
                File(shareDir, src.name).also { src.copyTo(it, overwrite = true) }
            }
            val uri = FileProvider.getUriForFile(
                this@ViewerActivity,
                "${packageName}.fileprovider",
                shareFile,
            )
            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = mimeType
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            startActivity(Intent.createChooser(sendIntent, "Share ${src.name}"))
        }
    }

    private fun printPdfFile(path: String, jobName: String) {
        val printManager = getSystemService(Context.PRINT_SERVICE) as PrintManager
        val adapter = object : PrintDocumentAdapter() {
            override fun onLayout(
                oldAttributes: PrintAttributes?,
                newAttributes: PrintAttributes,
                cancellationSignal: CancellationSignal?,
                callback: LayoutResultCallback,
                extras: Bundle?,
            ) {
                if (cancellationSignal?.isCanceled == true) {
                    callback.onLayoutCancelled()
                    return
                }
                val info = PrintDocumentInfo.Builder(jobName)
                    .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
                    .build()
                callback.onLayoutFinished(info, true)
            }

            override fun onWrite(
                pages: Array<out PageRange>?,
                destination: ParcelFileDescriptor,
                cancellationSignal: CancellationSignal?,
                callback: WriteResultCallback,
            ) {
                try {
                    FileInputStream(File(path)).use { input ->
                        FileOutputStream(destination.fileDescriptor).use { output ->
                            input.copyTo(output)
                        }
                    }
                    callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
                } catch (e: Exception) {
                    callback.onWriteFailed(e.message)
                }
            }
        }
        printManager.print(jobName, adapter, PrintAttributes.Builder().build())
    }

    private fun applyImmersiveSystemBars(immersive: Boolean) {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (immersive) {
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }
}
