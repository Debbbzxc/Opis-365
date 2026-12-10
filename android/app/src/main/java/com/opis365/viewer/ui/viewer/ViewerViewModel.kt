package com.opis365.viewer.ui.viewer

import android.content.Intent
import android.net.Uri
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
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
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
    private var loadJob: Job? = null
    private var hasInitialized = false

    fun openFromIntent(intent: Intent?, forceReload: Boolean = false) {
        if (hasInitialized && !forceReload) return
        hasInitialized = true

        loadJob?.cancel()
        destroyContentHandles(_uiState.value)

        val safeIntent = intent ?: run {
            _currentUriString.value = null
            resolvedFile = null
            _uiState.value = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            return
        }

        @Suppress("DEPRECATION")
        val uri: Uri? = safeIntent.data ?: safeIntent.getParcelableExtra(Intent.EXTRA_STREAM)
        if (uri == null) {
            _currentUriString.value = null
            resolvedFile = null
            _uiState.value = ViewerUiState.Error(
                title = "No document provided",
                detail = "Choose a file from Opis 365 or tap a file in another app and select Open with Opis 365.",
            )
            return
        }

        _launchedExternally.value = !safeIntent.getBooleanExtra(ViewerActivity.EXTRA_FROM_HOME, false)
        val fallbackPath = safeIntent.getStringExtra(ViewerActivity.EXTRA_FALLBACK_PATH)
        val mimeHint = safeIntent.type
        _currentUriString.value = uri.toString()
        resolvedFile = null
        _uiState.value = ViewerUiState.Loading(uri.lastPathSegment?.substringAfterLast('/') ?: "document")

        loadJob = viewModelScope.launch {
            var openedContent: LoadedDocumentContent? = null
            try {
                val resolved = repository.resolveUriToLocalFile(uri, mimeHint, fallbackPath)
                resolvedFile = resolved
                _uiState.value = ViewerUiState.Loading(resolved.displayName)

                val meta = engine.inspectMeta(resolved.localPath, resolved.mimeType)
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
                destroyHandles(openedContent)
                throw ce
            } catch (_: OpisException.PasswordRequired) {
                destroyHandles(openedContent)
                _uiState.value = ViewerUiState.PasswordPrompt(
                    fileName = resolvedFile?.displayName ?: "Document",
                )
            } catch (e: Exception) {
                destroyHandles(openedContent)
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
        destroyContentHandles(_uiState.value)
        super.onCleared()
    }

    private fun destroyContentHandles(state: ViewerUiState) {
        destroyHandles((state as? ViewerUiState.Ready)?.content)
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
