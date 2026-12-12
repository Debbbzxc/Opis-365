package com.opis365.viewer.ui.viewer

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.Article
import androidx.compose.material.icons.automirrored.outlined.FormatListBulleted
import androidx.compose.material.icons.automirrored.outlined.WrapText
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.Home
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.KeyboardArrowUp
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PhoneAndroid
import androidx.compose.material.icons.outlined.Print
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FloatingToolbarDefaults
import androidx.compose.material3.HorizontalFloatingToolbar
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.opis365.viewer.R
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.RustDocumentEngine
import com.opis365.viewer.data.SavedReadingPosition
import com.opis365.viewer.data.shortBadge
import com.opis365.viewer.ui.components.AppearanceSheet
import com.opis365.viewer.ui.components.DocumentInfoSheet
import com.opis365.viewer.ui.components.PasswordUnlockDialog
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.opis_core.DocumentFormat
import uniffi.opis_core.DocumentMetadata
import uniffi.opis_core.PdfInfo
import uniffi.opis_core.PdfSearchHit
import uniffi.opis_core.PresentationDocument
import uniffi.opis_core.PrintDocument
import uniffi.opis_core.SheetSearchHit
import uniffi.opis_core.SpreadsheetHandle
import uniffi.opis_core.TextHandle
import uniffi.opis_core.TextSearchHit
import uniffi.opis_core.WordDocument

sealed interface LoadedDocumentContent {
    data class Pdf(val path: String, val info: PdfInfo, val unlockedPassword: String? = null) : LoadedDocumentContent
    data class PrintDoc(val doc: PrintDocument) : LoadedDocumentContent
    data class RichText(val doc: WordDocument) : LoadedDocumentContent
    data class Sheet(val handle: SpreadsheetHandle) : LoadedDocumentContent
    data class Slides(val presentation: PresentationDocument) : LoadedDocumentContent
    data class PlainCode(val handle: TextHandle) : LoadedDocumentContent
}

sealed interface ViewerUiState {
    data class Loading(val displayName: String) : ViewerUiState
    data class PasswordPrompt(
        val fileName: String,
        val errorText: String? = null,
        val isSubmitting: Boolean = false,
    ) : ViewerUiState
    data class Error(val title: String, val detail: String) : ViewerUiState
    data class Ready(
        val localPath: String,
        val metadata: DocumentMetadata,
        val content: LoadedDocumentContent,
        val initialPosition: SavedReadingPosition = SavedReadingPosition(),
    ) : ViewerUiState
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ViewerScreen(
    state: ViewerUiState,
    preferences: AppPreferences,
    launchedExternally: Boolean,
    isPinned: Boolean,
    engine: RustDocumentEngine,
    onNavigateBack: () -> Unit,
    onOpenHome: () -> Unit,
    onTogglePin: () -> Unit,
    onUnlockWithPassword: (String) -> Unit,
    onShareFile: (String, String) -> Unit,
    onPrintPdf: ((String, String) -> Unit)?,
    onSelectTheme: (ReadingTheme) -> Unit,
    onToggleDynamicColor: (Boolean) -> Unit,
    onToggleInvertPdf: (Boolean) -> Unit,
    onChangeFontScale: (Float) -> Unit,
    onToggleWrapCode: (Boolean) -> Unit,
    onSavePosition: (SavedReadingPosition) -> Unit,
    onImmersiveChanged: (Boolean) -> Unit,
) {
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val systemDark = isSystemInDarkTheme()
    val isDarkSurface = when (preferences.readingTheme) {
        ReadingTheme.DARK -> true
        ReadingTheme.LIGHT -> false
        ReadingTheme.SYSTEM -> systemDark
    }

    var activeDocPath by rememberSaveable { mutableStateOf<String?>(null) }
    var immersiveMode by rememberSaveable { mutableStateOf(false) }
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var showInfoSheet by rememberSaveable { mutableStateOf(false) }
    var showAppearanceSheet by rememberSaveable { mutableStateOf(false) }
    var showOutlineOrNotes by rememberSaveable { mutableStateOf(false) }
    var mobileView by rememberSaveable { mutableStateOf(false) }

    // Search match tracking per viewer type
    var pdfHits by remember { mutableStateOf<List<PdfSearchHit>>(emptyList()) }
    var sheetHits by remember { mutableStateOf<List<SheetSearchHit>>(emptyList()) }
    var textHits by remember { mutableStateOf<List<TextSearchHit>>(emptyList()) }
    var wordBlockHits by remember { mutableStateOf<List<Int>>(emptyList()) }
    var slideHits by remember { mutableStateOf<List<Int>>(emptyList()) }
    var printMatchActiveIdx by remember { mutableIntStateOf(0) }
    var printMatchTotal by remember { mutableIntStateOf(0) }
    var printStepRequest by remember { mutableStateOf<Pair<Boolean, Long>?>(null) }

    var activeMatchIdx by remember { mutableIntStateOf(0) }
    var jumpRequestSeq by remember { mutableLongStateOf(0L) }
    var searchJob by remember { mutableStateOf<Job?>(null) }

    var pdfPageBadge by remember { mutableStateOf<String?>(null) }
    var slideHasNotes by remember { mutableStateOf(false) }

    val searchFocusRequester = remember { FocusRequester() }

    LaunchedEffect(immersiveMode) {
        onImmersiveChanged(immersiveMode)
    }

    LaunchedEffect(searchOpen, showInfoSheet, showAppearanceSheet, showOutlineOrNotes) {
        if (searchOpen || showInfoSheet || showAppearanceSheet || showOutlineOrNotes) {
            immersiveMode = false
        }
    }

    // Clear transient viewer state when leaving Ready state
    LaunchedEffect(state) {
        if (state !is ViewerUiState.Ready) {
            searchJob?.cancel()
            searchJob = null
            pdfHits = emptyList()
            sheetHits = emptyList()
            textHits = emptyList()
            wordBlockHits = emptyList()
            slideHits = emptyList()
            printMatchActiveIdx = 0
            printMatchTotal = 0
            printStepRequest = null
            activeMatchIdx = 0
            pdfPageBadge = null
            slideHasNotes = false
            immersiveMode = false
        }
    }

    fun toggleImmersive() {
        if (state is ViewerUiState.Ready && !searchOpen && !showInfoSheet && !showAppearanceSheet && !showOutlineOrNotes) {
            immersiveMode = !immersiveMode
        }
    }

    fun runSearch(query: String, immediate: Boolean = false) {
        searchJob?.cancel()
        searchJob = null
        val ready = state as? ViewerUiState.Ready ?: return
        activeMatchIdx = 0
        if (query.isBlank()) {
            pdfHits = emptyList()
            sheetHits = emptyList()
            textHits = emptyList()
            wordBlockHits = emptyList()
            slideHits = emptyList()
            printMatchActiveIdx = 0
            printMatchTotal = 0
            return
        }
        when (val content = ready.content) {
            is LoadedDocumentContent.PrintDoc -> {
                // Handled directly inside PrintDocumentViewer via WebView.findAllAsync
            }
            is LoadedDocumentContent.RichText -> {
                wordBlockHits = extractWordSearchBlocks(content.doc, query)
            }
            is LoadedDocumentContent.Slides -> {
                slideHits = extractSlideSearchHits(content.presentation, query)
                jumpRequestSeq++
            }
            is LoadedDocumentContent.Pdf -> {
                searchJob = scope.launch {
                    if (!immediate) delay(250)
                    pdfHits = runCatching {
                        engine.searchPdf(content.path, query, content.unlockedPassword)
                    }.getOrDefault(emptyList())
                    jumpRequestSeq++
                }
            }
            is LoadedDocumentContent.Sheet -> {
                searchJob = scope.launch {
                    if (!immediate) delay(250)
                    sheetHits = runCatching {
                        engine.searchSheet(content.handle, query)
                    }.getOrDefault(emptyList())
                }
            }
            is LoadedDocumentContent.PlainCode -> {
                searchJob = scope.launch {
                    if (!immediate) delay(250)
                    textHits = runCatching {
                        engine.searchText(content.handle, query)
                    }.getOrDefault(emptyList())
                }
            }
        }
    }

    val readyState = state as? ViewerUiState.Ready
    val readyLocalPath = readyState?.localPath
    val readyContent = readyState?.content

    LaunchedEffect(readyLocalPath) {
        if (readyLocalPath == null) return@LaunchedEffect
        if (activeDocPath != null && activeDocPath != readyLocalPath) {
            searchJob?.cancel()
            searchJob = null
            searchOpen = false
            searchQuery = ""
            showInfoSheet = false
            showAppearanceSheet = false
            showOutlineOrNotes = false
            mobileView = false
            pdfPageBadge = null
            slideHasNotes = false
            pdfHits = emptyList()
            sheetHits = emptyList()
            textHits = emptyList()
            wordBlockHits = emptyList()
            slideHits = emptyList()
            printMatchActiveIdx = 0
            printMatchTotal = 0
            printStepRequest = null
            activeMatchIdx = 0
        } else if (searchOpen && searchQuery.isNotBlank()) {
            runSearch(searchQuery, immediate = true)
        }
        activeDocPath = readyLocalPath
    }

    LaunchedEffect(readyContent) {
        when (readyContent) {
            is LoadedDocumentContent.RichText,
            is LoadedDocumentContent.Sheet,
            is LoadedDocumentContent.PlainCode,
            null -> pdfPageBadge = null
            is LoadedDocumentContent.Pdf,
            is LoadedDocumentContent.PrintDoc,
            is LoadedDocumentContent.Slides -> Unit
        }
    }

    val totalMatches = when (readyContent) {
        is LoadedDocumentContent.Pdf -> pdfHits.size
        is LoadedDocumentContent.PrintDoc -> printMatchTotal
        is LoadedDocumentContent.RichText -> wordBlockHits.size
        is LoadedDocumentContent.Sheet -> sheetHits.size
        is LoadedDocumentContent.Slides -> slideHits.size
        is LoadedDocumentContent.PlainCode -> textHits.size
        null -> 0
    }
    val displayActiveMatchIdx = if (readyContent is LoadedDocumentContent.PrintDoc) {
        printMatchActiveIdx
    } else {
        activeMatchIdx
    }

    fun stepMatch(delta: Int) {
        if (totalMatches == 0) return
        if (readyContent is LoadedDocumentContent.PrintDoc) {
            jumpRequestSeq++
            printStepRequest = (delta > 0) to jumpRequestSeq
        } else {
            activeMatchIdx = ((activeMatchIdx + delta) % totalMatches + totalMatches) % totalMatches
            jumpRequestSeq++
        }
    }

    Scaffold(
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            AnimatedVisibility(
                visible = !immersiveMode || searchOpen || state !is ViewerUiState.Ready,
                enter = fadeIn() + expandVertically(),
                exit = fadeOut() + shrinkVertically(),
            ) {
                Column {
                    val ready = state as? ViewerUiState.Ready
                    TopAppBar(
                        colors = TopAppBarDefaults.topAppBarColors(
                            containerColor = MaterialTheme.colorScheme.background,
                        ),
                        navigationIcon = {
                            IconButton(onClick = onNavigateBack) {
                                Icon(
                                    imageVector = Icons.AutoMirrored.Outlined.ArrowBack,
                                    contentDescription = stringResource(
                                        if (launchedExternally) R.string.viewer_back_external_cd else R.string.viewer_back_cd,
                                    ),
                                )
                            }
                        },
                        title = {
                            val titleText = when (state) {
                                is ViewerUiState.Loading -> state.displayName
                                is ViewerUiState.PasswordPrompt -> state.fileName
                                is ViewerUiState.Ready -> state.metadata.fileName
                                is ViewerUiState.Error -> stringResource(R.string.viewer_cannot_open_title)
                            }
                            Column {
                                Text(
                                    text = titleText,
                                    style = MaterialTheme.typography.titleMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                if (ready != null) {
                                    val badge = if (ready.content is LoadedDocumentContent.PrintDoc && mobileView) {
                                        stringResource(
                                            R.string.viewer_badge_mobile_view,
                                            ready.metadata.format.shortBadge(),
                                        )
                                    } else {
                                        pdfPageBadge ?: ready.metadata.format.shortBadge()
                                    }
                                    Text(
                                        text = badge,
                                        style = MaterialTheme.typography.labelSmall,
                                        fontFamily = FontFamily.Monospace,
                                        color = MaterialTheme.colorScheme.primary,
                                    )
                                }
                            }
                        },
                        actions = {
                            if (ready != null) {
                                if (ready.content is LoadedDocumentContent.PrintDoc) {
                                    IconButton(onClick = { mobileView = !mobileView }) {
                                        Icon(
                                            imageVector = if (mobileView) Icons.AutoMirrored.Outlined.Article else Icons.Outlined.PhoneAndroid,
                                            contentDescription = stringResource(
                                                if (mobileView) {
                                                    R.string.viewer_switch_print_layout_cd
                                                } else {
                                                    R.string.viewer_switch_mobile_view_cd
                                                },
                                            ),
                                        )
                                    }
                                }
                                IconButton(onClick = {
                                    searchOpen = !searchOpen
                                    if (!searchOpen) {
                                        searchQuery = ""
                                        runSearch("")
                                    }
                                }) {
                                    Icon(
                                        imageVector = if (searchOpen) Icons.Outlined.Close else Icons.Outlined.Search,
                                        contentDescription = stringResource(
                                            if (searchOpen) R.string.home_close_search_cd else R.string.viewer_search_in_doc_cd,
                                        ),
                                    )
                                }
                                IconButton(onClick = onTogglePin) {
                                    Icon(
                                        imageVector = if (isPinned) Icons.Filled.PushPin else Icons.Outlined.PushPin,
                                        contentDescription = stringResource(
                                            if (isPinned) R.string.viewer_unpin_cd else R.string.viewer_pin_cd,
                                        ),
                                        tint = if (isPinned) MaterialTheme.colorScheme.secondary else MaterialTheme.colorScheme.onSurface,
                                    )
                                }
                            }
                            if (launchedExternally) {
                                IconButton(onClick = onOpenHome) {
                                    Icon(
                                        imageVector = Icons.Outlined.Home,
                                        contentDescription = stringResource(R.string.viewer_home_cd),
                                    )
                                }
                            }
                        },
                    )

                    if (searchOpen && ready != null) {
                        LaunchedEffect(searchOpen) {
                            if (searchOpen) {
                                runCatching { searchFocusRequester.requestFocus() }
                            }
                        }
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 14.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            OutlinedTextField(
                                value = searchQuery,
                                onValueChange = {
                                    searchQuery = it
                                    runSearch(it)
                                },
                                placeholder = { Text(stringResource(R.string.viewer_find_placeholder)) },
                                singleLine = true,
                                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                                keyboardActions = KeyboardActions(
                                    onSearch = {
                                        if (totalMatches > 0) {
                                            stepMatch(1)
                                        } else if (searchQuery.isNotBlank()) {
                                            runSearch(searchQuery, immediate = true)
                                        }
                                    },
                                ),
                                shape = RoundedCornerShape(14.dp),
                                suffix = {
                                    if (searchQuery.isNotBlank()) {
                                        Text(
                                            text = if (totalMatches == 0) {
                                                stringResource(R.string.viewer_search_zero)
                                            } else {
                                                stringResource(
                                                    R.string.viewer_search_progress,
                                                    displayActiveMatchIdx + 1,
                                                    totalMatches,
                                                )
                                            },
                                            style = MaterialTheme.typography.labelSmall,
                                        )
                                    }
                                },
                                modifier = Modifier
                                    .weight(1f)
                                    .focusRequester(searchFocusRequester),
                            )
                            IconButton(onClick = { stepMatch(-1) }, enabled = totalMatches > 0) {
                                Icon(
                                    Icons.Outlined.KeyboardArrowUp,
                                    contentDescription = stringResource(R.string.viewer_prev_match_cd),
                                )
                            }
                            IconButton(onClick = { stepMatch(1) }, enabled = totalMatches > 0) {
                                Icon(
                                    Icons.Outlined.KeyboardArrowDown,
                                    contentDescription = stringResource(R.string.viewer_next_match_cd),
                                )
                            }
                        }
                    }
                }
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .background(MaterialTheme.colorScheme.background),
        ) {
            when (state) {
                is ViewerUiState.Loading -> {
                    Column(
                        modifier = Modifier.align(Alignment.Center),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        LoadingIndicator()
                        Text(
                            text = stringResource(R.string.viewer_opening_file, state.displayName),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }

                is ViewerUiState.PasswordPrompt -> {
                    PasswordUnlockDialog(
                        fileName = state.fileName,
                        errorText = state.errorText,
                        isSubmitting = state.isSubmitting,
                        onUnlock = onUnlockWithPassword,
                        onCancel = onNavigateBack,
                    )
                }

                is ViewerUiState.Error -> {
                    Column(
                        modifier = Modifier
                            .align(Alignment.Center)
                            .padding(28.dp),
                        horizontalAlignment = Alignment.Start,
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Text(state.title, style = MaterialTheme.typography.headlineSmall)
                        Text(
                            text = state.detail,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Spacer(Modifier.height(6.dp))
                        Button(onClick = onNavigateBack) {
                            Text(stringResource(R.string.viewer_go_back))
                        }
                    }
                }

                is ViewerUiState.Ready -> {
                    val contentModifier = Modifier.fillMaxSize()
                    key(state.localPath) {
                        when (val content = state.content) {
                            is LoadedDocumentContent.Pdf -> {
                                val targetPage = pdfHits.getOrNull(activeMatchIdx)?.pageIndex?.toInt()
                                PdfViewer(
                                    localPath = content.path,
                                    pdfInfo = content.info,
                                    isDarkSurface = isDarkSurface,
                                    invertInDark = preferences.invertPdfInDark,
                                    initialPosition = state.initialPosition,
                                    jumpToPageRequest = targetPage?.let { it to jumpRequestSeq },
                                    showOutlineSheet = showOutlineOrNotes,
                                    onDismissOutline = { showOutlineOrNotes = false },
                                    onPageChanged = { idx, total ->
                                        pdfPageBadge = resources.getString(
                                            R.string.viewer_badge_pdf_page,
                                            idx + 1,
                                            total,
                                        )
                                    },
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }

                            is LoadedDocumentContent.PrintDoc -> {
                                PrintDocumentViewer(
                                    document = content.doc,
                                    isDarkSurface = isDarkSurface,
                                    mobileView = mobileView,
                                    fontScale = preferences.fontScale,
                                    searchQuery = searchQuery,
                                    searchStepRequest = printStepRequest,
                                    initialPosition = state.initialPosition,
                                    showOutlineSheet = showOutlineOrNotes,
                                    onDismissOutline = { showOutlineOrNotes = false },
                                    onPageChanged = { idx, total ->
                                        pdfPageBadge = resources.getString(
                                            R.string.viewer_badge_doc_page,
                                            state.metadata.format.shortBadge(),
                                            idx + 1,
                                            total,
                                        )
                                    },
                                    onSearchMatchesUpdated = { active, total ->
                                        printMatchActiveIdx = active
                                        printMatchTotal = total
                                    },
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }

                            is LoadedDocumentContent.RichText -> {
                                RichDocumentViewer(
                                    document = content.doc,
                                    fontScale = preferences.fontScale,
                                    searchQuery = searchQuery,
                                    activeMatchBlockIndex = wordBlockHits.getOrNull(activeMatchIdx),
                                    initialPosition = state.initialPosition,
                                    showOutlineSheet = showOutlineOrNotes,
                                    onDismissOutline = { showOutlineOrNotes = false },
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }

                            is LoadedDocumentContent.Sheet -> {
                                SpreadsheetViewer(
                                    handle = content.handle,
                                    engine = engine,
                                    fontScale = preferences.fontScale,
                                    activeSearchHit = sheetHits.getOrNull(activeMatchIdx),
                                    initialPosition = state.initialPosition,
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }

                            is LoadedDocumentContent.Slides -> {
                                PresentationViewer(
                                    presentation = content.presentation,
                                    isDarkSurface = isDarkSurface,
                                    searchQuery = searchQuery,
                                    immersiveMode = immersiveMode,
                                    initialPosition = state.initialPosition,
                                    jumpToSlideRequest = slideHits.getOrNull(activeMatchIdx)?.let { it to jumpRequestSeq },
                                    showNotesSheet = showOutlineOrNotes,
                                    onDismissNotes = { showOutlineOrNotes = false },
                                    onSlideChanged = { idx, total, hasNotes ->
                                        slideHasNotes = hasNotes
                                        pdfPageBadge = resources.getString(
                                            R.string.viewer_badge_slide,
                                            state.metadata.format.shortBadge(),
                                            idx + 1,
                                            total,
                                        )
                                    },
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }

                            is LoadedDocumentContent.PlainCode -> {
                                CodeTextViewer(
                                    handle = content.handle,
                                    engine = engine,
                                    fontScale = preferences.fontScale,
                                    wrapLines = preferences.wrapCodeLines,
                                    searchQuery = searchQuery,
                                    activeSearchHit = textHits.getOrNull(activeMatchIdx),
                                    initialPosition = state.initialPosition,
                                    onPositionChanged = onSavePosition,
                                    onToggleImmersive = { toggleImmersive() },
                                    modifier = contentModifier,
                                )
                            }
                        }
                    }

                    // Material 3 Expressive HorizontalFloatingToolbar
                    AnimatedVisibility(
                        visible = !immersiveMode,
                        enter = fadeIn() + slideInVertically { it / 2 },
                        exit = fadeOut() + slideOutVertically { it / 2 },
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .navigationBarsPadding()
                            .padding(bottom = 12.dp),
                    ) {
                        HorizontalFloatingToolbar(
                            expanded = true,
                            colors = FloatingToolbarDefaults.vibrantFloatingToolbarColors(),
                        ) {
                            when (state.content) {
                                is LoadedDocumentContent.Pdf,
                                is LoadedDocumentContent.PrintDoc,
                                is LoadedDocumentContent.RichText -> {
                                    IconButton(onClick = { showOutlineOrNotes = true }) {
                                        Icon(
                                            Icons.AutoMirrored.Outlined.FormatListBulleted,
                                            contentDescription = stringResource(R.string.viewer_outline_cd),
                                        )
                                    }
                                }
                                is LoadedDocumentContent.Slides -> {
                                    IconButton(onClick = { showOutlineOrNotes = true }) {
                                        Icon(
                                            Icons.Outlined.Description,
                                            contentDescription = stringResource(
                                                if (slideHasNotes) {
                                                    R.string.viewer_speaker_notes_cd
                                                } else {
                                                    R.string.viewer_no_notes_cd
                                                },
                                            ),
                                        )
                                    }
                                }
                                is LoadedDocumentContent.PlainCode -> {
                                    IconButton(onClick = { onToggleWrapCode(!preferences.wrapCodeLines) }) {
                                        Icon(
                                            Icons.AutoMirrored.Outlined.WrapText,
                                            contentDescription = stringResource(
                                                if (preferences.wrapCodeLines) {
                                                    R.string.viewer_disable_wrap_cd
                                                } else {
                                                    R.string.viewer_wrap_lines_cd
                                                },
                                            ),
                                        )
                                    }
                                }
                                is LoadedDocumentContent.Sheet -> {}
                            }

                            IconButton(onClick = { showAppearanceSheet = true }) {
                                Icon(
                                    Icons.Outlined.Palette,
                                    contentDescription = stringResource(R.string.home_appearance_cd),
                                )
                            }

                            IconButton(onClick = { showInfoSheet = true }) {
                                Icon(
                                    Icons.Outlined.Info,
                                    contentDescription = stringResource(R.string.viewer_doc_info_cd),
                                )
                            }

                            IconButton(onClick = { onShareFile(state.localPath, state.metadata.mimeType) }) {
                                Icon(
                                    Icons.Outlined.Share,
                                    contentDescription = stringResource(R.string.viewer_share_copy),
                                )
                            }

                            if (state.metadata.format == DocumentFormat.PDF && onPrintPdf != null) {
                                IconButton(onClick = { onPrintPdf(state.localPath, state.metadata.fileName) }) {
                                    Icon(
                                        Icons.Outlined.Print,
                                        contentDescription = stringResource(R.string.viewer_print_pdf_cd),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if (showAppearanceSheet) {
        val showFontScale = readyState?.content is LoadedDocumentContent.RichText ||
            readyState?.content is LoadedDocumentContent.PlainCode ||
            readyState?.content is LoadedDocumentContent.Sheet ||
            (readyState?.content is LoadedDocumentContent.PrintDoc && mobileView)
        val isPdf = readyState?.content is LoadedDocumentContent.Pdf
        AppearanceSheet(
            preferences = preferences,
            onSelectTheme = onSelectTheme,
            onToggleDynamicColor = onToggleDynamicColor,
            onToggleInvertPdf = onToggleInvertPdf,
            onChangeFontScale = onChangeFontScale,
            showFontScale = showFontScale,
            showInvertPdf = isPdf,
            onDismiss = { showAppearanceSheet = false },
        )
    }

    if (showInfoSheet && readyState != null) {
        DocumentInfoSheet(
            metadata = readyState.metadata,
            onShare = { onShareFile(readyState.localPath, readyState.metadata.mimeType) },
            onPrint = if (readyState.metadata.format == DocumentFormat.PDF && onPrintPdf != null) {
                { onPrintPdf(readyState.localPath, readyState.metadata.fileName) }
            } else {
                null
            },
            onDismiss = { showInfoSheet = false },
        )
    }
}
