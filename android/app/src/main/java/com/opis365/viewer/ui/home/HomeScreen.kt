package com.opis365.viewer.ui.home

import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Article
import androidx.compose.material.icons.automirrored.outlined.MenuBook
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Code
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Description
import androidx.compose.material.icons.outlined.FolderOpen
import androidx.compose.material.icons.outlined.GridOn
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.outlined.MoreVert
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PictureAsPdf
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.PushPin
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Shield
import androidx.compose.material.icons.outlined.Slideshow
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MediumExtendedFloatingActionButton
import androidx.compose.material3.MediumFlexibleTopAppBar
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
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
import com.opis365.viewer.ui.components.CategoryShapeBadge
import com.opis365.viewer.ui.components.ExpressiveVisualStateCard
import com.opis365.viewer.ui.components.OpisBrandMark
import com.opis365.viewer.ui.components.categoryPalette
import com.opis365.viewer.ui.components.rememberResumeLocationLabel
import com.opis365.viewer.ui.components.segmentedItemShape
import uniffi.opis_core.DocumentCategory

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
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
    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    val listState = rememberLazyListState()
    val fabExpanded by remember {
        derivedStateOf {
            listState.firstVisibleItemIndex == 0 && listState.firstVisibleItemScrollOffset < 80
        }
    }

    val categoryCounts = remember(recents) {
        buildMap {
            put(HomeCategoryFilter.ALL, recents.size)
            HomeCategoryFilter.entries.forEach { filter ->
                if (filter.category != null) {
                    put(filter, recents.count { it.category == filter.category })
                }
            }
        }
    }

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
    val latestDoc = remember(recents) { recents.maxByOrNull { it.lastOpenedMillis } }

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        contentWindowInsets = WindowInsets.safeDrawing,
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            Column(modifier = Modifier.background(MaterialTheme.colorScheme.background)) {
                MediumFlexibleTopAppBar(
                    scrollBehavior = scrollBehavior,
                    colors = TopAppBarDefaults.topAppBarColors(
                        containerColor = MaterialTheme.colorScheme.background,
                        scrolledContainerColor = MaterialTheme.colorScheme.surfaceContainerLow,
                    ),
                    title = {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            OpisBrandMark(size = 28.dp)
                            Text(
                                text = stringResource(R.string.app_name),
                                style = MaterialTheme.typography.headlineMedium,
                            )
                        }
                    },
                    subtitle = {
                        val subtitleText = if (recents.isEmpty()) {
                            stringResource(R.string.home_subtitle_empty)
                        } else {
                            pluralStringResource(R.plurals.home_subtitle_count, recents.size, recents.size)
                        }
                        Text(
                            text = subtitleText,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    },
                    actions = {
                        if (recents.isNotEmpty()) {
                            FilledTonalIconButton(
                                onClick = {
                                    searchOpen = !searchOpen
                                    if (!searchOpen) searchQuery = ""
                                },
                                colors = IconButtonDefaults.filledTonalIconButtonColors(
                                    containerColor = if (searchOpen) {
                                        MaterialTheme.colorScheme.primaryContainer
                                    } else {
                                        MaterialTheme.colorScheme.surfaceContainerHigh
                                    },
                                    contentColor = if (searchOpen) {
                                        MaterialTheme.colorScheme.onPrimaryContainer
                                    } else {
                                        MaterialTheme.colorScheme.onSurface
                                    },
                                ),
                            ) {
                                Icon(
                                    imageVector = if (searchOpen) Icons.Outlined.Close else Icons.Outlined.Search,
                                    contentDescription = stringResource(
                                        if (searchOpen) R.string.home_close_search_cd else R.string.home_filter_recent_cd,
                                    ),
                                )
                            }
                        }
                        Spacer(Modifier.width(4.dp))
                        FilledTonalIconButton(
                            onClick = { showAppearanceSheet = true },
                            colors = IconButtonDefaults.filledTonalIconButtonColors(
                                containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
                                contentColor = MaterialTheme.colorScheme.onSurface,
                            ),
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.Palette,
                                contentDescription = stringResource(R.string.home_appearance_cd),
                            )
                        }
                        Spacer(Modifier.width(4.dp))
                    },
                )

                AnimatedVisibility(
                    visible = recents.isNotEmpty() && searchOpen,
                    enter = fadeIn() + expandVertically(),
                    exit = fadeOut() + shrinkVertically(),
                ) {
                    LaunchedEffect(Unit) {
                        runCatching { searchFocusRequester.requestFocus() }
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        ExpressivePillSearchBar(
                            query = searchQuery,
                            onQueryChange = { searchQuery = it },
                            placeholder = stringResource(R.string.home_search_placeholder),
                            focusRequester = searchFocusRequester,
                            onSearchAction = { keyboardController?.hide() },
                            modifier = Modifier
                                .fillMaxWidth()
                                .widthIn(max = 840.dp),
                        )
                    }
                }
            }
        },
        floatingActionButton = {
            if (recents.isNotEmpty()) {
                MediumExtendedFloatingActionButton(
                    onClick = onOpenDocumentPicker,
                    expanded = fabExpanded,
                    icon = { Icon(Icons.Outlined.FolderOpen, contentDescription = null) },
                    text = { Text(stringResource(R.string.home_open_file)) },
                    containerColor = MaterialTheme.colorScheme.primary,
                    contentColor = MaterialTheme.colorScheme.onPrimary,
                )
            }
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
            contentAlignment = Alignment.TopCenter,
        ) {
            if (recents.isEmpty()) {
                EmptyReadingRoom(
                    modifier = Modifier
                        .fillMaxSize()
                        .widthIn(max = 640.dp),
                    onOpenDocumentPicker = onOpenDocumentPicker,
                )
            } else {
                LazyColumn(
                    state = listState,
                    modifier = Modifier
                        .fillMaxSize()
                        .widthIn(max = 840.dp),
                    contentPadding = PaddingValues(top = 6.dp, bottom = 112.dp),
                ) {
                    if (latestDoc != null && (!searchOpen || searchQuery.isBlank())) {
                        item(key = "hero_spotlight") {
                            HeroSanctuarySpotlightCard(
                                doc = latestDoc,
                                onResume = { onOpenRecent(latestDoc) },
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 6.dp),
                            )
                        }
                    }

                    item(key = "category_rail") {
                        ExpressiveCategoryFilterRail(
                            activeFilter = activeFilter,
                            counts = categoryCounts,
                            onSelectFilter = { activeFilter = it },
                            modifier = Modifier.padding(top = 8.dp, bottom = 6.dp),
                        )
                    }

                    if (filteredDocs.isEmpty()) {
                        item(key = "no_matches") {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(top = 20.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                ExpressiveVisualStateCard(
                                    visualResId = R.drawable.visual_no_matches,
                                    title = stringResource(R.string.home_no_matches_title),
                                    body = stringResource(R.string.home_no_matches_body),
                                    visualSize = 164.dp,
                                    visualShape = MaterialShapes.Clover4Leaf.toShape(),
                                    action = {
                                        FilledTonalButton(
                                            onClick = {
                                                activeFilter = HomeCategoryFilter.ALL
                                                searchQuery = ""
                                            },
                                            shape = CircleShape,
                                        ) {
                                            Text(stringResource(R.string.home_clear_filters))
                                        }
                                    },
                                )
                            }
                        }
                    } else {
                        if (pinnedDocs.isNotEmpty()) {
                            item(key = "header_pinned") {
                                ExpressiveSectionHeading(
                                    text = stringResource(R.string.home_section_pinned),
                                    count = pinnedDocs.size,
                                    icon = Icons.Filled.PushPin,
                                    accentColor = MaterialTheme.colorScheme.secondary,
                                )
                            }
                            item(key = "pinned_carousel") {
                                LazyRow(
                                    contentPadding = PaddingValues(horizontal = 16.dp),
                                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                                    modifier = Modifier.padding(bottom = 8.dp),
                                ) {
                                    items(pinnedDocs, key = { "pin_${it.uriString}" }) { doc ->
                                        PinnedFolioCard(
                                            doc = doc,
                                            nowMillis = nowMillis,
                                            onClick = { onOpenRecent(doc) },
                                            onTogglePin = { onTogglePin(doc) },
                                            onRemove = { onRemoveRecent(doc) },
                                        )
                                    }
                                }
                            }
                        }

                        if (unpinnedDocs.isNotEmpty()) {
                            item(key = "header_recent") {
                                ExpressiveSectionHeading(
                                    text = stringResource(R.string.home_section_recent),
                                    count = unpinnedDocs.size,
                                    icon = Icons.AutoMirrored.Outlined.MenuBook,
                                    accentColor = MaterialTheme.colorScheme.primary,
                                )
                            }
                            itemsIndexed(
                                items = unpinnedDocs,
                                key = { _, doc -> "rec_${doc.uriString}" },
                            ) { index, doc ->
                                val itemShape = segmentedItemShape(index, unpinnedDocs.size)
                                DocumentSegmentedRow(
                                    doc = doc,
                                    nowMillis = nowMillis,
                                    shape = itemShape,
                                    onClick = { onOpenRecent(doc) },
                                    onTogglePin = { onTogglePin(doc) },
                                    onRemove = { onRemoveRecent(doc) },
                                    modifier = Modifier.padding(
                                        start = 16.dp,
                                        end = 16.dp,
                                        bottom = if (index < unpinnedDocs.lastIndex) 2.dp else 0.dp,
                                    ),
                                )
                            }
                        }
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
private fun ExpressivePillSearchBar(
    query: String,
    onQueryChange: (String) -> Unit,
    placeholder: String,
    focusRequester: FocusRequester,
    onSearchAction: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        modifier = modifier.heightIn(min = 52.dp),
        shape = CircleShape,
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Icon(
                imageVector = Icons.Outlined.Search,
                contentDescription = null,
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(20.dp),
            )
            Box(
                modifier = Modifier.weight(1f),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (query.isEmpty()) {
                    Text(
                        text = placeholder,
                        style = MaterialTheme.typography.bodyLarge,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                BasicTextField(
                    value = query,
                    onValueChange = onQueryChange,
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(
                        color = MaterialTheme.colorScheme.onSurface,
                    ),
                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { onSearchAction() }),
                    modifier = Modifier
                        .fillMaxWidth()
                        .focusRequester(focusRequester),
                )
            }
            if (query.isNotEmpty()) {
                IconButton(onClick = { onQueryChange("") }) {
                    Icon(
                        imageVector = Icons.Outlined.Close,
                        contentDescription = stringResource(R.string.home_clear_search_cd),
                    )
                }
            }
        }
    }
}

@Composable
private fun HeroSanctuarySpotlightCard(
    doc: RecentDocument,
    onResume: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val resumeLabel = rememberResumeLocationLabel(doc)
    val badgeText = doc.format.shortBadge()
    val palette = categoryPalette(doc.category)

    Surface(
        modifier = modifier
            .clip(RoundedCornerShape(28.dp))
            .clickable(
                onClickLabel = stringResource(R.string.home_action_open_doc),
                onClick = onResume,
            ),
        shape = RoundedCornerShape(28.dp),
        color = MaterialTheme.colorScheme.surfaceContainerHigh,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f)),
        tonalElevation = 2.dp,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(178.dp),
        ) {
            Image(
                painter = painterResource(id = R.drawable.visual_home_banner),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )

            // High-contrast editorial scrim so light overlay copy remains >= 4.5:1 over bright paper artwork
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .background(
                        Brush.verticalGradient(
                            colorStops = arrayOf(
                                0.0f to Color(0x45121216),
                                0.45f to Color(0x70121216),
                                1.0f to Color(0xE8121216),
                            ),
                        ),
                    ),
            )

            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(18.dp),
                verticalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Surface(
                        shape = CircleShape,
                        color = Color(0xCC18171C),
                        contentColor = Color(0xFFF9F6F1),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 11.dp, vertical = 5.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.Shield,
                                contentDescription = null,
                                modifier = Modifier.size(13.dp),
                            )
                            Text(
                                text = stringResource(R.string.home_hero_offline_badge),
                                style = MaterialTheme.typography.labelMedium,
                            )
                        }
                    }

                    Surface(
                        shape = CircleShape,
                        color = palette.container,
                        contentColor = palette.onContainer,
                    ) {
                        Text(
                            text = badgeText,
                            style = MaterialTheme.typography.labelSmall,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp),
                        )
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(
                        modifier = Modifier.weight(1f),
                        verticalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        Text(
                            text = if (resumeLabel != null) {
                                "${stringResource(R.string.home_continue_reading)} · $resumeLabel"
                            } else {
                                stringResource(R.string.home_continue_reading)
                            },
                            style = MaterialTheme.typography.labelMedium,
                            color = Color(0xFFD8E4FF),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Text(
                            text = doc.displayName,
                            style = MaterialTheme.typography.titleLarge,
                            color = Color(0xFFFFFFFF),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }

                    FilledTonalButton(
                        onClick = onResume,
                        shape = CircleShape,
                        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = Color(0xFFF9F6F1),
                            contentColor = Color(0xFF18171C),
                        ),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.PlayArrow,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(4.dp))
                        Text(
                            text = stringResource(R.string.home_resume_action),
                            style = MaterialTheme.typography.labelLarge,
                        )
                    }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ExpressiveCategoryFilterRail(
    activeFilter: HomeCategoryFilter,
    counts: Map<HomeCategoryFilter, Int>,
    onSelectFilter: (HomeCategoryFilter) -> Unit,
    modifier: Modifier = Modifier,
) {
    LazyRow(
        modifier = modifier.fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(HomeCategoryFilter.entries) { filter ->
            val selected = activeFilter == filter
            val count = counts[filter] ?: 0
            val cornerRadius by animateDpAsState(
                targetValue = if (selected) 24.dp else 14.dp,
                animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
                label = "filterPillRadius",
            )
            val shape = RoundedCornerShape(cornerRadius)

            Surface(
                modifier = Modifier
                    .heightIn(min = 44.dp)
                    .clip(shape)
                    .semantics { role = Role.Tab }
                    .clickable { onSelectFilter(filter) },
                shape = shape,
                color = if (selected) {
                    MaterialTheme.colorScheme.primary
                } else {
                    MaterialTheme.colorScheme.surfaceContainerHigh
                },
                contentColor = if (selected) {
                    MaterialTheme.colorScheme.onPrimary
                } else {
                    MaterialTheme.colorScheme.onSurfaceVariant
                },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Icon(
                        imageVector = filterIcon(filter),
                        contentDescription = null,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = filter.label,
                        style = MaterialTheme.typography.labelLarge,
                    )
                    if (count > 0) {
                        Surface(
                            shape = CircleShape,
                            color = if (selected) {
                                MaterialTheme.colorScheme.onPrimary.copy(alpha = 0.2f)
                            } else {
                                MaterialTheme.colorScheme.surfaceContainerLowest
                            },
                            contentColor = if (selected) {
                                MaterialTheme.colorScheme.onPrimary
                            } else {
                                MaterialTheme.colorScheme.onSurface
                            },
                        ) {
                            Text(
                                text = count.toString(),
                                style = MaterialTheme.typography.labelSmall,
                                modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp),
                            )
                        }
                    }
                }
            }
        }
    }
}

private fun filterIcon(filter: HomeCategoryFilter): ImageVector = when (filter) {
    HomeCategoryFilter.ALL -> Icons.Outlined.Layers
    HomeCategoryFilter.PDF -> Icons.Outlined.PictureAsPdf
    HomeCategoryFilter.DOCS -> Icons.AutoMirrored.Outlined.Article
    HomeCategoryFilter.SHEETS -> Icons.Outlined.GridOn
    HomeCategoryFilter.SLIDES -> Icons.Outlined.Slideshow
    HomeCategoryFilter.TEXT -> Icons.Outlined.Code
}

@Composable
private fun ExpressiveSectionHeading(
    text: String,
    count: Int,
    icon: ImageVector,
    accentColor: Color,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(start = 18.dp, end = 18.dp, top = 18.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = accentColor,
            modifier = Modifier.size(16.dp),
        )
        Text(
            text = text,
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Surface(
            shape = CircleShape,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
        ) {
            Text(
                text = count.toString(),
                style = MaterialTheme.typography.labelSmall,
                modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
            )
        }
    }
}

@Composable
private fun PinnedFolioCard(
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
    val resumeLabel = rememberResumeLocationLabel(doc)
    val palette = categoryPalette(doc.category)

    var menuOpen by remember { mutableStateOf(false) }

    Surface(
        modifier = Modifier
            .width(232.dp)
            .clip(RoundedCornerShape(24.dp))
            .clickable(
                onClickLabel = stringResource(R.string.home_action_open_doc),
                onClick = onClick,
            ),
        shape = RoundedCornerShape(24.dp),
        color = MaterialTheme.colorScheme.surfaceContainerLowest,
        border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.55f)),
        tonalElevation = 1.dp,
    ) {
        Column(
            modifier = Modifier.padding(start = 14.dp, top = 12.dp, end = 6.dp, bottom = 14.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CategoryShapeBadge(
                    category = doc.category,
                    badgeText = badgeText,
                    size = 44.dp,
                )

                Row(verticalAlignment = Alignment.CenterVertically) {
                    if (resumeLabel != null) {
                        Surface(
                            shape = CircleShape,
                            color = palette.container.copy(alpha = 0.7f),
                            contentColor = palette.onContainer,
                        ) {
                            Text(
                                text = resumeLabel,
                                style = MaterialTheme.typography.labelSmall,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
                            )
                        }
                    }
                    Box {
                        IconButton(onClick = { menuOpen = true }) {
                            Icon(
                                imageVector = Icons.Outlined.MoreVert,
                                contentDescription = stringResource(R.string.home_doc_actions_cd, doc.displayName),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        DocumentActionDropdown(
                            expanded = menuOpen,
                            isPinned = doc.isPinned,
                            onDismiss = { menuOpen = false },
                            onTogglePin = {
                                menuOpen = false
                                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                                onTogglePin()
                            },
                            onRemove = {
                                menuOpen = false
                                onRemove()
                            },
                        )
                    }
                }
            }

            Column(
                modifier = Modifier.padding(end = 8.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = doc.displayName,
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    minLines = 2,
                )
                Text(
                    text = listOfNotNull(
                        sizeText.takeIf { it.isNotEmpty() },
                        timeText,
                    ).joinToString(" · "),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
private fun DocumentSegmentedRow(
    doc: RecentDocument,
    nowMillis: Long,
    shape: RoundedCornerShape,
    onClick: () -> Unit,
    onTogglePin: () -> Unit,
    onRemove: () -> Unit,
    modifier: Modifier = Modifier,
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
    val resumeLabel = rememberResumeLocationLabel(doc)
    val palette = categoryPalette(doc.category)
    val pinnedLabel = stringResource(R.string.home_pinned_cd)
    val rowDescription = remember(doc.displayName, badgeText, sizeText, timeText, doc.isPinned, pinnedLabel, resumeLabel) {
        buildList {
            add(doc.displayName)
            add(badgeText)
            if (sizeText.isNotEmpty()) add(sizeText)
            add(timeText)
            if (resumeLabel != null) add(resumeLabel)
            if (doc.isPinned) add(pinnedLabel)
        }.joinToString(", ")
    }

    Surface(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .clickable(
                onClickLabel = stringResource(R.string.home_action_open_doc),
                onClick = onClick,
            ),
        shape = shape,
        color = MaterialTheme.colorScheme.surfaceContainerLow,
        tonalElevation = 1.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 14.dp, top = 12.dp, bottom = 12.dp, end = 4.dp),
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
                CategoryShapeBadge(
                    category = doc.category,
                    badgeText = badgeText,
                    size = 46.dp,
                )

                Spacer(Modifier.width(14.dp))

                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = doc.displayName,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = listOfNotNull(
                                sizeText.takeIf { it.isNotEmpty() },
                                timeText,
                            ).joinToString(" · "),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        if (resumeLabel != null) {
                            Surface(
                                shape = CircleShape,
                                color = palette.container.copy(alpha = 0.7f),
                                contentColor = palette.onContainer,
                            ) {
                                Text(
                                    text = resumeLabel,
                                    style = MaterialTheme.typography.labelSmall,
                                    modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                                )
                            }
                        }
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
                DocumentActionDropdown(
                    expanded = menuOpen,
                    isPinned = doc.isPinned,
                    onDismiss = { menuOpen = false },
                    onTogglePin = {
                        menuOpen = false
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        onTogglePin()
                    },
                    onRemove = {
                        menuOpen = false
                        onRemove()
                    },
                )
            }
        }
    }
}

@Composable
private fun DocumentActionDropdown(
    expanded: Boolean,
    isPinned: Boolean,
    onDismiss: () -> Unit,
    onTogglePin: () -> Unit,
    onRemove: () -> Unit,
) {
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(18.dp),
    ) {
        DropdownMenuItem(
            text = {
                Text(
                    stringResource(
                        if (isPinned) R.string.home_action_unpin else R.string.home_action_pin,
                    ),
                )
            },
            leadingIcon = {
                Icon(
                    imageVector = if (isPinned) Icons.Filled.PushPin else Icons.Outlined.PushPin,
                    contentDescription = null,
                )
            },
            onClick = onTogglePin,
        )
        DropdownMenuItem(
            text = { Text(stringResource(R.string.home_action_remove)) },
            leadingIcon = {
                Icon(Icons.Outlined.DeleteOutline, contentDescription = null)
            },
            onClick = onRemove,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
@Composable
private fun EmptyReadingRoom(
    modifier: Modifier = Modifier,
    onOpenDocumentPicker: () -> Unit,
) {
    val formatBadges = listOf(
        "PDF" to DocumentCategory.PDF,
        "DOCX / ODT" to DocumentCategory.WORD,
        "XLSX / CSV" to DocumentCategory.SPREADSHEET,
        "PPTX / ODP" to DocumentCategory.PRESENTATION,
        "MD / CODE" to DocumentCategory.TEXT,
    )

    Column(
        modifier = modifier
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 24.dp, vertical = 20.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Surface(
            modifier = Modifier.size(216.dp),
            shape = MaterialShapes.Cookie9Sided.toShape(),
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.6f)),
            tonalElevation = 2.dp,
        ) {
            Image(
                painter = painterResource(id = R.drawable.visual_empty_library),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .fillMaxSize()
                    .clip(MaterialShapes.Cookie9Sided.toShape()),
            )
        }

        Spacer(Modifier.height(24.dp))

        Text(
            text = stringResource(R.string.home_empty_title),
            style = MaterialTheme.typography.headlineLarge,
            textAlign = TextAlign.Center,
        )

        Spacer(Modifier.height(10.dp))

        Text(
            text = stringResource(R.string.home_empty_body),
            style = MaterialTheme.typography.bodyLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
        )

        Spacer(Modifier.height(20.dp))

        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            formatBadges.forEach { (label, category) ->
                val palette = categoryPalette(category)
                Surface(
                    shape = CircleShape,
                    color = palette.container,
                    contentColor = palette.onContainer,
                ) {
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall,
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                    )
                }
            }
        }

        Spacer(Modifier.height(28.dp))

        Button(
            onClick = onOpenDocumentPicker,
            shape = CircleShape,
            contentPadding = PaddingValues(horizontal = 28.dp, vertical = 16.dp),
            modifier = Modifier.heightIn(min = 54.dp),
        ) {
            Icon(Icons.Outlined.FolderOpen, contentDescription = null, modifier = Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp))
            Text(
                text = stringResource(R.string.home_choose_file),
                style = MaterialTheme.typography.labelLarge,
            )
        }
    }
}
