package com.opis365.viewer.ui.home

import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.FolderOpen
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.opis365.viewer.R
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.HomeCategoryFilter
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.RecentDocument
import com.opis365.viewer.data.shortBadge
import com.opis365.viewer.ui.components.AppearanceSheet
import com.opis365.viewer.ui.components.OpisBrandMark
import uniffi.opis_core.DocumentCategory

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    recents: List<RecentDocument>,
    preferences: AppPreferences,
    onOpenDocumentPicker: () -> Unit,
    onOpenRecent: (RecentDocument) -> Unit,
    onTogglePin: (RecentDocument) -> Unit,
    onRemoveRecent: (RecentDocument) -> Unit,
    onSelectTheme: (ReadingTheme) -> Unit,
    onToggleDynamicColor: (Boolean) -> Unit,
    onToggleInvertPdf: (Boolean) -> Unit,
    onChangeFontScale: (Float) -> Unit,
) {
    var activeFilter by rememberSaveable { mutableStateOf(HomeCategoryFilter.ALL) }
    var searchOpen by rememberSaveable { mutableStateOf(false) }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var showAppearanceSheet by rememberSaveable { mutableStateOf(false) }
    var nowMillis by remember { mutableLongStateOf(System.currentTimeMillis()) }

    LifecycleResumeEffect(Unit) {
        nowMillis = System.currentTimeMillis()
        onPauseOrDispose { }
    }

    val searchFocusRequester = remember { FocusRequester() }
    val keyboardController = LocalSoftwareKeyboardController.current

    val filteredDocs = remember(recents, activeFilter, searchQuery) {
        recents.filter { doc ->
            val catOk = activeFilter.category == null || doc.category == activeFilter.category
            val queryOk = searchQuery.isBlank() ||
                doc.displayName.contains(searchQuery.trim(), ignoreCase = true)
            catOk && queryOk
        }
    }

    val pinnedDocs = remember(filteredDocs) { filteredDocs.filter { it.isPinned } }
    val unpinnedDocs = remember(filteredDocs) { filteredDocs.filterNot { it.isPinned } }

    Scaffold(
        contentWindowInsets = WindowInsets.safeDrawing,
        topBar = {
            Column {
                TopAppBar(
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = MaterialTheme.colorScheme.background,
                    ),
                    title = {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            OpisBrandMark(size = 26.dp)
                            Text(
                                text = stringResource(R.string.app_name),
                                style = MaterialTheme.typography.titleLarge,
                            )
                        }
                    },
                    actions = {
                        if (recents.isNotEmpty()) {
                            IconButton(onClick = {
                                searchOpen = !searchOpen
                                if (!searchOpen) searchQuery = ""
                            }) {
                                Icon(
                                    imageVector = if (searchOpen) Icons.Outlined.Close else Icons.Outlined.Search,
                                    contentDescription = stringResource(
                                        if (searchOpen) R.string.home_close_search_cd else R.string.home_filter_recent_cd,
                                    ),
                                )
                            }
                        }
                        IconButton(onClick = { showAppearanceSheet = true }) {
                            Icon(
                                imageVector = Icons.Outlined.Palette,
                                contentDescription = stringResource(R.string.home_appearance_cd),
                            )
                        }
                    },
                )

                if (recents.isNotEmpty() && searchOpen) {
                    LaunchedEffect(Unit) {
                        runCatching { searchFocusRequester.requestFocus() }
                    }
                    OutlinedTextField(
                        value = searchQuery,
                        onValueChange = { searchQuery = it },
                        placeholder = { Text(stringResource(R.string.home_search_placeholder)) },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                        keyboardActions = KeyboardActions(
                            onSearch = { keyboardController?.hide() },
                        ),
                        shape = RoundedCornerShape(14.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 6.dp)
                            .focusRequester(searchFocusRequester),
                    )
                }

                if (recents.isNotEmpty()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState())
                            .padding(horizontal = 16.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        HomeCategoryFilter.entries.forEach { filter ->
                            FilterChip(
                                selected = activeFilter == filter,
                                onClick = { activeFilter = filter },
                                label = { Text(filter.label) },
                            )
                        }
                    }
                }
            }
        },
        floatingActionButton = {
            if (recents.isNotEmpty()) {
                ExtendedFloatingActionButton(
                    onClick = onOpenDocumentPicker,
                    icon = { Icon(Icons.Outlined.FolderOpen, contentDescription = null) },
                    text = { Text(stringResource(R.string.home_open_file)) },
                    containerColor = MaterialTheme.colorScheme.primaryContainer,
                    contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                )
            }
        },
    ) { innerPadding ->
        if (recents.isEmpty()) {
            EmptyReadingRoom(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .padding(horizontal = 28.dp),
                onOpenDocumentPicker = onOpenDocumentPicker,
            )
        } else if (filteredDocs.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .padding(32.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.home_no_matches_title),
                        style = MaterialTheme.typography.titleMedium,
                    )
                    Text(
                        text = stringResource(R.string.home_no_matches_body),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        } else {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding),
                contentPadding = PaddingValues(bottom = 96.dp),
            ) {
                if (pinnedDocs.isNotEmpty()) {
                    item(key = "header_pinned") {
                        SectionHeading(text = stringResource(R.string.home_section_pinned))
                    }
                    items(pinnedDocs, key = { "pin_${it.uriString}" }) { doc ->
                        DocumentListRow(
                            doc = doc,
                            nowMillis = nowMillis,
                            onClick = { onOpenRecent(doc) },
                            onTogglePin = { onTogglePin(doc) },
                            onRemove = { onRemoveRecent(doc) },
                        )
                        HorizontalDivider(
                            modifier = Modifier.padding(start = 72.dp, end = 16.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                        )
                    }
                }

                if (unpinnedDocs.isNotEmpty()) {
                    item(key = "header_recent") {
                        SectionHeading(text = stringResource(R.string.home_section_recent))
                    }
                    items(unpinnedDocs, key = { "rec_${it.uriString}" }) { doc ->
                        DocumentListRow(
                            doc = doc,
                            nowMillis = nowMillis,
                            onClick = { onOpenRecent(doc) },
                            onTogglePin = { onTogglePin(doc) },
                            onRemove = { onRemoveRecent(doc) },
                        )
                        HorizontalDivider(
                            modifier = Modifier.padding(start = 72.dp, end = 16.dp),
                            color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f),
                        )
                    }
                }
            }
        }
    }

    if (showAppearanceSheet) {
        AppearanceSheet(
            preferences = preferences,
            onSelectTheme = onSelectTheme,
            onToggleDynamicColor = onToggleDynamicColor,
            onToggleInvertPdf = onToggleInvertPdf,
            onChangeFontScale = onChangeFontScale,
            showFontScale = false,
            showInvertPdf = true,
            onDismiss = { showAppearanceSheet = false },
        )
    }
}

@Composable
private fun SectionHeading(text: String) {
    Text(
        text = text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 6.dp),
    )
}

@Composable
private fun DocumentListRow(
    doc: RecentDocument,
    nowMillis: Long,
    onClick: () -> Unit,
    onTogglePin: () -> Unit,
    onRemove: () -> Unit,
) {
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val sizeText = remember(doc.sizeBytes) {
        if (doc.sizeBytes > 0) Formatter.formatShortFileSize(context, doc.sizeBytes) else ""
    }
    val timeText = remember(doc.lastOpenedMillis, nowMillis) {
        DateUtils.getRelativeTimeSpanString(
            doc.lastOpenedMillis,
            nowMillis,
            DateUtils.MINUTE_IN_MILLIS,
            DateUtils.FORMAT_ABBREV_RELATIVE,
        ).toString()
    }
    val badgeText = doc.format.shortBadge()
    val pinnedLabel = stringResource(R.string.home_pinned_cd)
    val rowDescription = remember(doc.displayName, badgeText, sizeText, timeText, doc.isPinned, pinnedLabel) {
        buildList {
            add(doc.displayName)
            add(badgeText)
            if (sizeText.isNotEmpty()) add(sizeText)
            add(timeText)
            if (doc.isPinned) add(pinnedLabel)
        }.joinToString(", ")
    }

    val (spineColor, spineTextColor) = formatAccentColors(doc.category)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(
                onClickLabel = stringResource(R.string.home_action_open_doc),
                onClick = onClick,
            )
            .padding(start = 16.dp, top = 12.dp, bottom = 12.dp, end = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .weight(1f)
                .semantics(mergeDescendants = true) {
                    contentDescription = rowDescription
                },
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // Editorial folio spine tab — crisp typographic format label instead of generic icon tile
            Box(
                modifier = Modifier
                    .width(44.dp)
                    .height(48.dp)
                    .clip(RoundedCornerShape(topStart = 4.dp, bottomStart = 4.dp, topEnd = 10.dp, bottomEnd = 10.dp))
                    .background(spineColor),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = badgeText,
                    style = MaterialTheme.typography.labelSmall,
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    color = spineTextColor,
                )
            }

            Spacer(Modifier.width(12.dp))

            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                Text(
                    text = doc.displayName,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (sizeText.isNotEmpty()) {
                        Text(
                            text = sizeText,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Text(
                        text = timeText,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            if (doc.isPinned) {
                Icon(
                    imageVector = Icons.Filled.PushPin,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.secondary,
                    modifier = Modifier
                        .padding(end = 4.dp)
                        .size(16.dp),
                )
            }
        }

        var menuOpen by remember { mutableStateOf(false) }
        Box {
            IconButton(onClick = { menuOpen = true }) {
                Icon(
                    imageVector = Icons.Outlined.MoreVert,
                    contentDescription = stringResource(R.string.home_doc_actions_cd, doc.displayName),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            DropdownMenu(
                expanded = menuOpen,
                onDismissRequest = { menuOpen = false },
            ) {
                DropdownMenuItem(
                    text = {
                        Text(
                            stringResource(
                                if (doc.isPinned) R.string.home_action_unpin else R.string.home_action_pin,
                            ),
                        )
                    },
                    leadingIcon = {
                        Icon(
                            imageVector = if (doc.isPinned) Icons.Filled.PushPin else Icons.Outlined.PushPin,
                            contentDescription = null,
                        )
                    },
                    onClick = {
                        menuOpen = false
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onTogglePin()
                    },
                )
                DropdownMenuItem(
                    text = { Text(stringResource(R.string.home_action_remove)) },
                    leadingIcon = {
                        Icon(Icons.Outlined.DeleteOutline, contentDescription = null)
                    },
                    onClick = {
                        menuOpen = false
                        onRemove()
                    },
                )
            }
        }
    }
}

@Composable
private fun formatAccentColors(category: DocumentCategory): Pair<Color, Color> {
    return when (category) {
        DocumentCategory.PDF ->
            MaterialTheme.colorScheme.secondaryContainer to MaterialTheme.colorScheme.onSecondaryContainer
        DocumentCategory.WORD ->
            MaterialTheme.colorScheme.primaryContainer to MaterialTheme.colorScheme.onPrimaryContainer
        DocumentCategory.SPREADSHEET ->
            MaterialTheme.colorScheme.tertiaryContainer to MaterialTheme.colorScheme.onTertiaryContainer
        DocumentCategory.PRESENTATION ->
            MaterialTheme.colorScheme.secondaryContainer to MaterialTheme.colorScheme.onSecondaryContainer
        DocumentCategory.TEXT, DocumentCategory.UNKNOWN ->
            MaterialTheme.colorScheme.surfaceContainerHigh to MaterialTheme.colorScheme.onSurfaceVariant
    }
}

@Composable
private fun EmptyReadingRoom(
    modifier: Modifier = Modifier,
    onOpenDocumentPicker: () -> Unit,
) {
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.Start,
    ) {
        OpisBrandMark(size = 52.dp)
        Spacer(Modifier.height(20.dp))
        Text(
            text = stringResource(R.string.home_empty_title),
            style = MaterialTheme.typography.headlineMedium,
        )
        Spacer(Modifier.height(10.dp))
        Text(
            text = stringResource(R.string.home_empty_body),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Spacer(Modifier.height(22.dp))
        Button(onClick = onOpenDocumentPicker) {
            Icon(Icons.Outlined.FolderOpen, contentDescription = null, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(stringResource(R.string.home_choose_file))
        }
    }
}
