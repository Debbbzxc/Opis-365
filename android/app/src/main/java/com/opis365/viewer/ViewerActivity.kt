package com.opis365.viewer

import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import android.print.PrintManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import com.opis365.viewer.ui.theme.Opis365Theme
import com.opis365.viewer.ui.viewer.ViewerScreen
import com.opis365.viewer.ui.viewer.ViewerViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream

class ViewerActivity : ComponentActivity() {

    companion object {
        const val EXTRA_FROM_HOME = "com.opis365.viewer.EXTRA_FROM_HOME"
        const val EXTRA_INTERNAL_URI = "com.opis365.viewer.EXTRA_INTERNAL_URI"
        const val EXTRA_INTERNAL_MIME = "com.opis365.viewer.EXTRA_INTERNAL_MIME"
    }

    private val app: OpisApplication by lazy { application as OpisApplication }
    private val viewModel: ViewerViewModel by viewModels {
        ViewerViewModel.factory(app)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        viewModel.openFromIntent(intent, forceReload = false)

        setContent {
            val uiState by viewModel.uiState.collectAsStateWithLifecycle()
            val prefs by viewModel.preferences.collectAsStateWithLifecycle()
            val isPinned by viewModel.isPinned.collectAsStateWithLifecycle()
            val launchedExternally by viewModel.launchedExternally.collectAsStateWithLifecycle()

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
                    onTogglePin = { viewModel.togglePin() },
                    onUnlockWithPassword = { password -> viewModel.unlockPdf(password) },
                    onShareFile = { path, mime -> shareLocalFile(path, mime) },
                    onPrintPdf = { path, name -> printPdfFile(path, name) },
                    onSelectTheme = { t -> viewModel.setReadingTheme(t) },
                    onToggleDynamicColor = { e -> viewModel.setDynamicColor(e) },
                    onToggleInvertPdf = { e -> viewModel.setInvertPdfInDark(e) },
                    onChangeFontScale = { s -> viewModel.setFontScale(s) },
                    onToggleWrapCode = { w -> viewModel.setWrapCodeLines(w) },
                    onSavePosition = { pos -> viewModel.savePosition(pos) },
                    onImmersiveChanged = { immersive -> applyImmersiveSystemBars(immersive) },
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        viewModel.openFromIntent(intent, forceReload = true)
    }

    private fun shareLocalFile(path: String, mimeType: String) {
        val src = File(path)
        if (!src.exists()) {
            Toast.makeText(this, "File is not available to share.", Toast.LENGTH_SHORT).show()
            return
        }
        lifecycleScope.launch(Dispatchers.IO) {
            val shareIntentResult = runCatching {
                val canonicalSrc = src.canonicalFile
                val openedDir = File(cacheDir, "opened_docs").apply { mkdirs() }.canonicalFile
                val unlockedDir = File(cacheDir, "unlocked_pdfs").canonicalFile
                val parent = canonicalSrc.parentFile
                val shareFile = if (parent == openedDir || parent == unlockedDir) {
                    canonicalSrc
                } else {
                    File(openedDir, canonicalSrc.name).also { canonicalSrc.copyTo(it, overwrite = true) }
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
                Intent.createChooser(sendIntent, "Share ${canonicalSrc.name}")
            }
            withContext(Dispatchers.Main) {
                shareIntentResult.onSuccess { chooser ->
                    runCatching { startActivity(chooser) }.onFailure {
                        Toast.makeText(
                            this@ViewerActivity,
                            "Unable to open share sheet.",
                            Toast.LENGTH_SHORT,
                        ).show()
                    }
                }.onFailure {
                    Toast.makeText(
                        this@ViewerActivity,
                        "Unable to share file.",
                        Toast.LENGTH_SHORT,
                    ).show()
                }
            }
        }
    }

    private fun printPdfFile(path: String, jobName: String) {
        val sourceFile = File(path)
        if (!sourceFile.exists() || !sourceFile.canRead()) {
            Toast.makeText(this, "Source PDF file is unavailable for printing.", Toast.LENGTH_SHORT).show()
            return
        }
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
                val src = File(path)
                if (!src.exists() || !src.canRead()) {
                    callback.onWriteFailed("Source PDF file is unavailable.")
                    return
                }
                if (cancellationSignal?.isCanceled == true) {
                    callback.onWriteCancelled()
                    return
                }
                try {
                    FileInputStream(src).use { input ->
                        FileOutputStream(destination.fileDescriptor).use { output ->
                            val buffer = ByteArray(16 * 1024)
                            while (true) {
                                if (cancellationSignal?.isCanceled == true) {
                                    callback.onWriteCancelled()
                                    return
                                }
                                val bytesRead = input.read(buffer)
                                if (bytesRead < 0) break
                                output.write(buffer, 0, bytesRead)
                            }
                            output.flush()
                        }
                    }
                    if (cancellationSignal?.isCanceled == true) {
                        callback.onWriteCancelled()
                    } else {
                        callback.onWriteFinished(arrayOf(PageRange.ALL_PAGES))
                    }
                } catch (e: Exception) {
                    if (cancellationSignal?.isCanceled == true) {
                        callback.onWriteCancelled()
                    } else {
                        callback.onWriteFailed(e.message)
                    }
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
