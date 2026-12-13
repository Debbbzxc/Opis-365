package com.opis365.viewer.ui.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.opis365.viewer.R
import com.opis365.viewer.data.RecentDocument
import com.opis365.viewer.ui.theme.CategoryPalette
import com.opis365.viewer.ui.theme.LocalOpisExtendedColors
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.OutlineItem

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun categoryExpressiveShape(category: DocumentCategory): Shape {
    return when (category) {
        DocumentCategory.PDF -> MaterialShapes.Cookie7Sided.toShape()
        DocumentCategory.WORD -> MaterialShapes.Slanted.toShape()
        DocumentCategory.SPREADSHEET -> MaterialShapes.Clover4Leaf.toShape()
        DocumentCategory.PRESENTATION -> MaterialShapes.SoftBurst.toShape()
        DocumentCategory.TEXT, DocumentCategory.UNKNOWN -> MaterialShapes.Gem.toShape()
    }
}

@Composable
fun categoryPalette(category: DocumentCategory): CategoryPalette {
    val extended = LocalOpisExtendedColors.current
    return when (category) {
        DocumentCategory.PDF -> extended.pdf
        DocumentCategory.WORD -> extended.word
        DocumentCategory.SPREADSHEET -> extended.spreadsheet
        DocumentCategory.PRESENTATION -> extended.presentation
        DocumentCategory.TEXT, DocumentCategory.UNKNOWN -> extended.text
    }
}

@Composable
fun CategoryShapeBadge(
    category: DocumentCategory,
    badgeText: String,
    modifier: Modifier = Modifier,
    size: Dp = 48.dp,
) {
    val shape = categoryExpressiveShape(category)
    val palette = categoryPalette(category)
    val fontSize = when {
        badgeText.length >= 4 -> 10.sp
        badgeText.length == 3 -> 11.sp
        else -> 12.sp
    }
    Surface(
        modifier = modifier.size(size),
        shape = shape,
        color = palette.container,
        contentColor = palette.onContainer,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Text(
                text = badgeText,
                style = MaterialTheme.typography.labelSmall.copy(
                    fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold,
                    fontSize = fontSize,
                    letterSpacing = (-0.2).sp,
                ),
                maxLines = 1,
            )
        }
    }
}

fun segmentedItemShape(
    index: Int,
    count: Int,
    outer: Dp = 22.dp,
    inner: Dp = 6.dp,
): RoundedCornerShape {
    if (count <= 1) return RoundedCornerShape(outer)
    return when (index) {
        0 -> RoundedCornerShape(topStart = outer, topEnd = outer, bottomStart = inner, bottomEnd = inner)
        count - 1 -> RoundedCornerShape(topStart = inner, topEnd = inner, bottomStart = outer, bottomEnd = outer)
        else -> RoundedCornerShape(inner)
    }
}

@Composable
fun rememberResumeLocationLabel(doc: RecentDocument): String? {
    return when (doc.category) {
        DocumentCategory.PDF, DocumentCategory.WORD -> {
            if (doc.lastPageOrRow > 0) stringResource(R.string.home_resume_page, doc.lastPageOrRow + 1) else null
        }
        DocumentCategory.PRESENTATION -> {
            if (doc.lastPageOrRow > 0) stringResource(R.string.home_resume_slide, doc.lastPageOrRow + 1) else null
        }
        DocumentCategory.SPREADSHEET -> {
            if (doc.lastSheetIndex > 0) stringResource(R.string.home_resume_sheet, doc.lastSheetIndex + 1) else null
        }
        DocumentCategory.TEXT, DocumentCategory.UNKNOWN -> null
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ExpressiveVisualStateCard(
    @DrawableRes visualResId: Int,
    title: String,
    body: String,
    modifier: Modifier = Modifier,
    visualSize: Dp = 176.dp,
    visualShape: Shape = MaterialShapes.Cookie9Sided.toShape(),
    action: (@Composable ColumnScope.() -> Unit)? = null,
) {
    Column(
        modifier = modifier
            .widthIn(max = 440.dp)
            .padding(horizontal = 24.dp, vertical = 20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Surface(
            modifier = Modifier.size(visualSize),
            shape = visualShape,
            color = MaterialTheme.colorScheme.surfaceContainerHigh,
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.65f)),
            tonalElevation = 2.dp,
        ) {
            Image(
                painter = painterResource(id = visualResId),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier
                    .fillMaxSize()
                    .clip(visualShape),
            )
        }
        Spacer(Modifier.height(4.dp))
        Text(
            text = title,
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurface,
        )
        Text(
            text = body,
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (action != null) {
            Spacer(Modifier.height(4.dp))
            action()
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ExpressiveOutlineSheet(
    title: String,
    emptyMessage: String,
    items: List<OutlineItem>,
    subtitleForItem: (OutlineItem) -> String,
    onItemClick: (OutlineItem) -> Unit,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp)
                .padding(bottom = 28.dp),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 4.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.headlineSmall,
                )
                if (items.isNotEmpty()) {
                    Surface(
                        shape = CircleShape,
                        color = MaterialTheme.colorScheme.secondaryContainer,
                        contentColor = MaterialTheme.colorScheme.onSecondaryContainer,
                    ) {
                        Text(
                            text = items.size.toString(),
                            style = MaterialTheme.typography.labelSmall,
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                        )
                    }
                }
            }
            Spacer(Modifier.height(14.dp))
            if (items.isEmpty()) {
                ExpressiveVisualStateCard(
                    visualResId = R.drawable.visual_no_matches,
                    title = title,
                    body = emptyMessage,
                    visualSize = 132.dp,
                    visualShape = MaterialShapes.Clover4Leaf.toShape(),
                    modifier = Modifier.fillMaxWidth(),
                )
            } else {
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 360.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                    contentPadding = PaddingValues(bottom = 8.dp),
                ) {
                    itemsIndexed(items) { index, item ->
                        val indent = ((item.level.toInt() - 1).coerceIn(0, 4) * 14).dp
                        Surface(
                            shape = segmentedItemShape(index, items.size),
                            color = MaterialTheme.colorScheme.surfaceContainerLowest,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(segmentedItemShape(index, items.size))
                                .clickable { onItemClick(item) },
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(start = 16.dp + indent, end = 14.dp, top = 13.dp, bottom = 13.dp),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(
                                    text = item.title,
                                    style = MaterialTheme.typography.bodyLarge,
                                    fontWeight = if (item.level <= 1u) FontWeight.SemiBold else FontWeight.Normal,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier
                                        .weight(1f)
                                        .padding(end = 12.dp),
                                )
                                Surface(
                                    shape = CircleShape,
                                    color = MaterialTheme.colorScheme.surfaceContainerHigh,
                                    contentColor = MaterialTheme.colorScheme.onSurfaceVariant,
                                ) {
                                    Text(
                                        text = subtitleForItem(item),
                                        style = MaterialTheme.typography.labelSmall,
                                        modifier = Modifier.padding(horizontal = 9.dp, vertical = 4.dp),
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
