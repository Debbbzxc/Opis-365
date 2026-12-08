package com.opis365.viewer

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.RecentDocument
import com.opis365.viewer.data.SUPPORTED_DOCUMENT_MIME_TYPES
import com.opis365.viewer.ui.home.HomeScreen
import com.opis365.viewer.ui.theme.Opis365Theme
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {

    private val app: OpisApplication by lazy { application as OpisApplication }

    private val openDocumentLauncher = registerForActivityResult(
        ActivityResultContracts.OpenDocument(),
    ) { uri: Uri? ->
        if (uri != null) {
            launchViewer(uri, contentResolver.getType(uri), fallbackPath = null)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        setContent {
            val prefs by app.repository.preferencesFlow.collectAsStateWithLifecycle(
                initialValue = AppPreferences(),
            )
            val recents by app.repository.recentDocumentsFlow.collectAsStateWithLifecycle(
                initialValue = emptyList(),
            )

            Opis365Theme(
                readingTheme = prefs.readingTheme,
                useDynamicColor = prefs.useDynamicColor,
            ) {
                HomeScreen(
                    recents = recents,
                    preferences = prefs,
                    onOpenDocumentPicker = { openDocumentLauncher.launch(SUPPORTED_DOCUMENT_MIME_TYPES) },
                    onOpenRecent = { doc -> openRecent(doc) },
                    onTogglePin = { doc ->
                        lifecycleScope.launch { app.repository.togglePin(doc.uriString) }
                    },
                    onRemoveRecent = { doc ->
                        lifecycleScope.launch { app.repository.removeRecent(doc.uriString) }
                    },
                    onSelectTheme = { theme ->
                        lifecycleScope.launch { app.repository.setReadingTheme(theme) }
                    },
                    onToggleDynamicColor = { enabled ->
                        lifecycleScope.launch { app.repository.setDynamicColor(enabled) }
                    },
                    onToggleInvertPdf = { enabled ->
                        lifecycleScope.launch { app.repository.setInvertPdfInDark(enabled) }
                    },
                    onChangeFontScale = { scale ->
                        lifecycleScope.launch { app.repository.setFontScale(scale) }
                    },
                )
            }
        }
    }

    private fun openRecent(doc: RecentDocument) {
        val uri = Uri.parse(doc.uriString)
        launchViewer(uri, doc.mimeType, doc.cachedFallbackPath)
    }

    private fun launchViewer(uri: Uri, mimeType: String?, fallbackPath: String?) {
        val intent = Intent(this, ViewerActivity::class.java).apply {
            action = Intent.ACTION_VIEW
            setDataAndType(uri, mimeType ?: "*/*")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            putExtra(ViewerActivity.EXTRA_FROM_HOME, true)
            if (fallbackPath != null) {
                putExtra(ViewerActivity.EXTRA_FALLBACK_PATH, fallbackPath)
            }
        }
        startActivity(intent)
    }
}
