package com.opis365.viewer.ui.viewer

import android.content.Intent
import android.net.Uri
import androidx.core.content.IntentCompat
import androidx.core.net.toUri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.viewModelScope
import com.opis365.viewer.OpisApplication
import com.opis365.viewer.ViewerActivity
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.DocumentRepository
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.ResolvedDocumentFile
import com.opis365.viewer.data.RustDocumentEngine
import com.opis365.viewer.data.SavedReadingPosition
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.OpisException

class ViewerViewModel(
    private val repository: DocumentRepository,
    private val engine: RustDocumentEngine,
) : ViewModel() {

    private val _uiState = MutableStateFlow<ViewerUiState>(ViewerUiState.Loading("document"))
    val uiState: StateFlow<ViewerUiState> = _uiState.asStateFlow()

    private val _currentUriString = MutableStateFlow<String?>(null)
    val currentUriString: StateFlow<String?> = _currentUriString.asStateFlow()

    private val _launchedExternally = MutableStateFlow(true)
    val launchedExternally: StateFlow<Boolean> = _launchedExternally.asStateFlow()

    val preferences: StateFlow<AppPreferences> = repository.preferencesFlow.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = AppPreferences(),
    )

    val isPinned: StateFlow<Boolean> = combine(
        _currentUriString,
        repository.recentDocumentsFlow,
    ) { uriStr, recents ->
        uriStr != null && recents.any { it.uriString == uriStr && it.isPinned }
    }.stateIn(
        scope = viewModelScope,
        started = SharingStarted.WhileSubscribed(5_000),
        initialValue = false,
    )

    private var resolvedFile: ResolvedDocumentFile? = null
    private var activeUnlockedPdfPath: String? = null
    private var loadJob: Job? = null
    private var hasInitialized = false
    private val cleanupScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    fun openFromIntent(intent: Intent?, forceReload: Boolean = false) {
        if (hasInitialized && !forceReload) return
        hasInitialized = true

        loadJob?.cancel()
        val previousState = _uiState.value
        val unlockedToDelete = activeUnlockedPdfPath
        activeUnlockedPdfPath = null

        val safeIntent = intent ?: run {
            _currentUriString.value = null
            resolvedFile = null
            _uiState.value = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            cleanupPreviousDocument(previousState, unlockedToDelete)
            return
        }

        val uri: Uri? = safeIntent.data
            ?: safeIntent.getStringExtra(ViewerActivity.EXTRA_INTERNAL_URI)
                ?.takeIf { it.isNotBlank() }
                ?.toUri()
            ?: IntentCompat.getParcelableExtra(safeIntent, Intent.EXTRA_STREAM, Uri::class.java)
        if (uri == null) {
            _currentUriString.value = null
            resolvedFile = null
            _uiState.value = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            cleanupPreviousDocument(previousState, unlockedToDelete)
            return
        }

        _launchedExternally.value = !safeIntent.getBooleanExtra(ViewerActivity.EXTRA_FROM_HOME, false)
        val mimeHint = safeIntent.type ?: safeIntent.getStringExtra(ViewerActivity.EXTRA_INTERNAL_MIME)
        _currentUriString.value = uri.toString()
        resolvedFile = null
        _uiState.value = ViewerUiState.Loading(uri.lastPathSegment?.substringAfterLast('/') ?: "document")
        cleanupPreviousDocument(previousState, unlockedToDelete)

        loadJob = viewModelScope.launch {
            var openedContent: LoadedDocumentContent? = null
            var detectedFormat: DocumentFormat? = null
            try {
                val resolved = repository.resolveUriToLocalFile(uri, mimeHint)
                resolvedFile = resolved
                _uiState.value = ViewerUiState.Loading(resolved.displayName)

                val meta = engine.inspectMeta(resolved.localPath, resolved.mimeType)
                detectedFormat = meta.format
                val readyContent: LoadedDocumentContent = when (meta.format) {
                    DocumentFormat.PDF -> {
                        val info = engine.loadPdfInfo(resolved.localPath)
                        if (info.isEncrypted) {
                            _uiState.value = ViewerUiState.PasswordPrompt(fileName = resolved.displayName)
                            return@launch
                        }
                        LoadedDocumentContent.Pdf(resolved.localPath, info)
                    }
                    DocumentFormat.DOC, DocumentFormat.DOCX, DocumentFormat.ODT, DocumentFormat.RTF -> {
                        LoadedDocumentContent.PrintDoc(engine.loadWordPrint(resolved.localPath))
                    }
                    DocumentFormat.MD -> {
                        LoadedDocumentContent.RichText(engine.loadMarkdown(resolved.localPath))
                    }
                    DocumentFormat.XLSX, DocumentFormat.XLS, DocumentFormat.ODS,
                    DocumentFormat.CSV, DocumentFormat.TSV -> {
                        LoadedDocumentContent.Sheet(engine.openSheetHandle(resolved.localPath))
                    }
                    DocumentFormat.PPTX, DocumentFormat.ODP -> {
                        LoadedDocumentContent.Slides(engine.loadPresentation(resolved.localPath))
                    }
                    DocumentFormat.TXT, DocumentFormat.JSON, DocumentFormat.XML, DocumentFormat.LOG -> {
                        LoadedDocumentContent.PlainCode(engine.openTextHandle(resolved.localPath))
                    }
                    DocumentFormat.UNKNOWN -> {
                        _uiState.value = ViewerUiState.Error(
                            title = "Unsupported file format",
                            detail = "${resolved.displayName} is not one of the supported document formats.",
                        )
                        return@launch
                    }
                }
                openedContent = readyContent

                val rawMeta = when (readyContent) {
                    is LoadedDocumentContent.Pdf -> readyContent.info.metadata
                    is LoadedDocumentContent.PrintDoc -> readyContent.doc.metadata
                    is LoadedDocumentContent.RichText -> readyContent.doc.metadata
                    is LoadedDocumentContent.Sheet -> readyContent.handle.metadata()
                    is LoadedDocumentContent.Slides -> readyContent.presentation.metadata
                    is LoadedDocumentContent.PlainCode -> readyContent.handle.metadata()
                }
                val finalMeta = rawMeta.copy(fileName = resolved.displayName)
                val savedPos = repository.getSavedPosition(resolved.uriString)

                repository.recordOpenedDocument(resolved, finalMeta)
                _uiState.value = ViewerUiState.Ready(
                    localPath = resolved.localPath,
                    metadata = finalMeta,
                    content = readyContent,
                    initialPosition = savedPos,
                )
            } catch (ce: CancellationException) {
                cleanupHandlesAsync(openedContent)
                throw ce
            } catch (_: OpisException.PasswordRequired) {
                cleanupHandlesAsync(openedContent)
                if (detectedFormat == DocumentFormat.PDF) {
                    _uiState.value = ViewerUiState.PasswordPrompt(
                        fileName = resolvedFile?.displayName ?: "Document",
                    )
                } else {
                    _uiState.value = ViewerUiState.Error(
                        title = "Encrypted document not supported",
                        detail = "Password-protected Office and OpenDocument files cannot be decrypted yet.",
                    )
                }
            } catch (e: SecurityException) {
                cleanupHandlesAsync(openedContent)
                val isPrivateRejection = e.message?.contains("private application files", ignoreCase = true) == true
                _uiState.value = if (isPrivateRejection) {
                    ViewerUiState.Error(
                        title = "Unable to open document",
                        detail = e.localizedMessage ?: "Access to private application files is not permitted.",
                    )
                } else {
                    ViewerUiState.Error(
                        title = "Permission expired",
                        detail = "Access to this file has expired. Reopen it from your file manager or use Open file in Opis 365.",
                    )
                }
            } catch (e: Exception) {
                cleanupHandlesAsync(openedContent)
                _uiState.value = ViewerUiState.Error(
                    title = "Unable to open document",
                    detail = e.localizedMessage ?: "The file may be damaged or inaccessible.",
                )
            }
        }
    }

    fun unlockPdf(password: String) {
        val resolved = resolvedFile ?: return
        _uiState.value = ViewerUiState.PasswordPrompt(
            fileName = resolved.displayName,
            errorText = null,
            isSubmitting = true,
        )
        loadJob?.cancel()
        loadJob = viewModelScope.launch {
            try {
                val (unlockedPath, info) = engine.unlockPdf(resolved.localPath, password)
                val previousUnlocked = activeUnlockedPdfPath
                activeUnlockedPdfPath = unlockedPath
                if (previousUnlocked != null && previousUnlocked != unlockedPath) {
                    cleanupScope.launch { engine.deleteUnlockedPdf(previousUnlocked) }
                }
                val finalMeta = info.metadata.copy(fileName = resolved.displayName)
                val savedPos = repository.getSavedPosition(resolved.uriString)
                repository.recordOpenedDocument(resolved, finalMeta)
                _uiState.value = ViewerUiState.Ready(
                    localPath = unlockedPath,
                    metadata = finalMeta,
                    content = LoadedDocumentContent.Pdf(unlockedPath, info, unlockedPassword = password),
                    initialPosition = savedPos,
                )
            } catch (ce: CancellationException) {
                throw ce
            } catch (_: OpisException.InvalidPassword) {
                _uiState.value = ViewerUiState.PasswordPrompt(
                    fileName = resolved.displayName,
                    errorText = "Incorrect password. Try again.",
                    isSubmitting = false,
                )
            } catch (e: Exception) {
                _uiState.value = ViewerUiState.PasswordPrompt(
                    fileName = resolved.displayName,
                    errorText = e.localizedMessage ?: "Could not decrypt PDF.",
                    isSubmitting = false,
                )
            }
        }
    }

    fun togglePin() {
        val uriStr = _currentUriString.value ?: return
        viewModelScope.launch { repository.togglePin(uriStr) }
    }

    fun savePosition(position: SavedReadingPosition) {
        val uriStr = _currentUriString.value ?: return
        viewModelScope.launch {
            withContext(NonCancellable) {
                repository.saveReadingPosition(uriStr, position)
            }
        }
    }

    fun setReadingTheme(theme: ReadingTheme) {
        viewModelScope.launch { repository.setReadingTheme(theme) }
    }

    fun setDynamicColor(enabled: Boolean) {
        viewModelScope.launch { repository.setDynamicColor(enabled) }
    }

    fun setInvertPdfInDark(enabled: Boolean) {
        viewModelScope.launch { repository.setInvertPdfInDark(enabled) }
    }

    fun setFontScale(scale: Float) {
        viewModelScope.launch { repository.setFontScale(scale) }
    }

    fun setWrapCodeLines(wrap: Boolean) {
        viewModelScope.launch { repository.setWrapCodeLines(wrap) }
    }

    override fun onCleared() {
        loadJob?.cancel()
        val previousState = _uiState.value
        val unlockedToDelete = activeUnlockedPdfPath
        activeUnlockedPdfPath = null
        cleanupPreviousDocument(previousState, unlockedToDelete)
        super.onCleared()
    }

    private fun cleanupPreviousDocument(previousState: ViewerUiState, unlockedPdfPath: String?) {
        val previousContent = (previousState as? ViewerUiState.Ready)?.content
        if (previousContent == null && unlockedPdfPath == null) return
        cleanupScope.launch {
            destroyHandles(previousContent)
            unlockedPdfPath?.let { engine.deleteUnlockedPdf(it) }
        }
    }

    private fun cleanupHandlesAsync(content: LoadedDocumentContent?) {
        if (content == null) return
        cleanupScope.launch {
            destroyHandles(content)
        }
    }

    private fun destroyHandles(content: LoadedDocumentContent?) {
        when (content) {
            is LoadedDocumentContent.Sheet -> runCatching { content.handle.destroy() }
            is LoadedDocumentContent.PlainCode -> runCatching { content.handle.destroy() }
            else -> Unit
        }
    }

    companion object {
        fun factory(app: OpisApplication): ViewModelProvider.Factory =
            object : ViewModelProvider.Factory {
                @Suppress("UNCHECKED_CAST")
                override fun <T : ViewModel> create(modelClass: Class<T>): T {
                    return ViewerViewModel(app.repository, app.engine) as T
                }
            }
    }
}
