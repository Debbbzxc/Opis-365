package com.opis365.viewer

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.core.net.toUri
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
            runCatching {
                contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }
            val mime = runCatching { contentResolver.getType(uri) }.getOrNull()
            launchViewer(uri, mime)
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
        val uri = doc.uriString.toUri()
        launchViewer(uri, doc.mimeType)
    }

    private fun launchViewer(uri: Uri, mimeType: String?) {
        val intent = Intent(this, ViewerActivity::class.java).apply {
            action = Intent.ACTION_VIEW
            putExtra(ViewerActivity.EXTRA_FROM_HOME, true)
            putExtra(ViewerActivity.EXTRA_INTERNAL_URI, uri.toString())
            if (!mimeType.isNullOrBlank()) {
                putExtra(ViewerActivity.EXTRA_INTERNAL_MIME, mimeType)
            }
        }
        startActivity(intent)
    }
}
