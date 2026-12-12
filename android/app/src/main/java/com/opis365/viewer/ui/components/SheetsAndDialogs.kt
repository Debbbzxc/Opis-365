package com.opis365.viewer.ui.components

import android.os.Build
import android.text.format.Formatter
import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Print
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.opis365.viewer.R
import com.opis365.viewer.data.AppPreferences
import com.opis365.viewer.data.ReadingTheme
import com.opis365.viewer.data.shortBadge
import uniffi.opis_core.DocumentCategory
import uniffi.opis_core.DocumentMetadata
import kotlin.math.roundToInt

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppearanceSheet(
    preferences: AppPreferences,
    onSelectTheme: (ReadingTheme) -> Unit,
    onToggleDynamicColor: (Boolean) -> Unit,
    onToggleInvertPdf: (Boolean) -> Unit,
    onChangeFontScale: (Float) -> Unit,
    showFontScale: Boolean = false,
    showInvertPdf: Boolean = true,
    onDismiss: () -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            Text(
                text = stringResource(R.string.sheet_appearance_title),
                style = MaterialTheme.typography.headlineSmall,
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .selectableGroup(),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                ReadingTheme.entries.forEach { theme ->
                    val selected = preferences.readingTheme == theme
                    val swatchColor = when (theme) {
                        ReadingTheme.SYSTEM -> MaterialTheme.colorScheme.surfaceContainerHigh
                        ReadingTheme.LIGHT -> Color(0xFFFAF8F4)
                        ReadingTheme.DARK -> Color(0xFF141311)
                    }
                    Surface(
                        modifier = Modifier
                            .weight(1f)
                            .clip(MaterialTheme.shapes.medium)
                            .selectable(
                                selected = selected,
                                role = Role.RadioButton,
                                onClick = { onSelectTheme(theme) },
                            ),
                        shape = MaterialTheme.shapes.medium,
                        color = if (selected) {
                            MaterialTheme.colorScheme.primaryContainer
                        } else {
                            MaterialTheme.colorScheme.surfaceContainerLow
                        },
                        border = BorderStroke(
                            width = if (selected) 2.dp else 1.dp,
                            color = if (selected) {
                                MaterialTheme.colorScheme.primary
                            } else {
                                MaterialTheme.colorScheme.outlineVariant
                            },
                        ),
                    ) {
                        Column(
                            modifier = Modifier.padding(vertical = 12.dp, horizontal = 8.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .size(22.dp)
                                    .clip(CircleShape)
                                    .background(swatchColor),
                            )
                            Text(
                                text = theme.label,
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
                                color = if (selected) {
                                    MaterialTheme.colorScheme.onPrimaryContainer
                                } else {
                                    MaterialTheme.colorScheme.onSurface
                                },
                            )
                        }
                    }
                }
            }

            if (showFontScale) {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = stringResource(R.string.sheet_reading_text_scale),
                            style = MaterialTheme.typography.titleSmall,
                        )
                        Text(
                            text = "${(preferences.fontScale * 100).roundToInt()}%",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.primary,
                        )
                    }
                    Slider(
                        value = preferences.fontScale,
                        onValueChange = onChangeFontScale,
                        valueRange = 0.8f..1.8f,
                        steps = 9,
                    )
                }
            }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 16.dp)) {
                        Text(
                            text = stringResource(R.string.sheet_dynamic_color_title),
                            style = MaterialTheme.typography.titleSmall,
                        )
                        Text(
                            text = stringResource(R.string.sheet_dynamic_color_desc),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(
                        checked = preferences.useDynamicColor,
                        onCheckedChange = onToggleDynamicColor,
                    )
                }
            }

            if (showInvertPdf) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f).padding(end = 16.dp)) {
                        Text(
                            text = stringResource(R.string.sheet_invert_pdf_title),
                            style = MaterialTheme.typography.titleSmall,
                        )
                        Text(
                            text = stringResource(R.string.sheet_invert_pdf_desc),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Switch(
                        checked = preferences.invertPdfInDark,
                        onCheckedChange = onToggleInvertPdf,
                    )
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DocumentInfoSheet(
    metadata: DocumentMetadata,
    onShare: () -> Unit,
    onPrint: (() -> Unit)?,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val formattedSize = remember(metadata.fileSizeBytes) {
        Formatter.formatFileSize(context, metadata.fileSizeBytes.toLong())
    }

    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 24.dp)
                .padding(bottom = 28.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(
                    text = metadata.fileName,
                    style = MaterialTheme.typography.headlineSmall,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(
                        R.string.info_subtitle,
                        metadata.format.shortBadge(),
                        formattedSize,
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                FilledTonalButton(
                    onClick = {
                        onDismiss()
                        onShare()
                    },
                    modifier = Modifier.weight(1f),
                ) {
                    Icon(Icons.Outlined.Share, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.viewer_share_copy))
                }
                if (onPrint != null) {
                    FilledTonalButton(
                        onClick = {
                            onDismiss()
                            onPrint()
                        },
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Outlined.Print, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.info_print))
                    }
                }
            }

            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)

            metadata.title?.let { InfoRow(stringResource(R.string.info_title), it) }
            metadata.author?.let { InfoRow(stringResource(R.string.info_author), it) }
            InfoRow(stringResource(R.string.info_format), metadata.format.shortBadge())
            InfoRow(stringResource(R.string.info_size), formattedSize)
            InfoRow(stringResource(R.string.info_mime_type), metadata.mimeType, mono = true)
            InfoRow(
                label = stringResource(R.string.info_encryption),
                value = if (metadata.isEncrypted) {
                    stringResource(R.string.info_encrypted_yes)
                } else {
                    stringResource(R.string.info_encrypted_no)
                },
            )

            metadata.pageOrSheetLabel()?.let { (labelRes, value) ->
                InfoRow(stringResource(labelRes), value)
            }
            metadata.wordOrRowLabel()?.let { (labelRes, value) ->
                InfoRow(stringResource(labelRes), value)
            }
        }
    }
}

@StringRes
private fun DocumentMetadata.pageOrSheetLabel(): Pair<Int, String>? {
    val count = pageOrSheetCount ?: return null
    val labelRes = when (category) {
        DocumentCategory.PDF -> R.string.info_pages
        DocumentCategory.SPREADSHEET -> R.string.info_sheets
        DocumentCategory.PRESENTATION -> R.string.info_slides
        else -> return null
    }
    return labelRes to count.toString()
}

@StringRes
private fun DocumentMetadata.wordOrRowLabel(): Pair<Int, String>? {
    val count = wordOrRowCount ?: return null
    val labelRes = when (category) {
        DocumentCategory.WORD -> R.string.info_words
        DocumentCategory.SPREADSHEET -> R.string.info_rows
        DocumentCategory.TEXT -> if (format.name == "MD") R.string.info_words else R.string.info_lines
        else -> return null
    }
    return labelRes to count.toString()
}

@Composable
private fun InfoRow(label: String, value: String, mono: Boolean = false) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.Top,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(100.dp),
        )
        Text(
            text = value,
            style = if (mono) {
                MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace)
            } else {
                MaterialTheme.typography.bodyMedium
            },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
fun PasswordUnlockDialog(
    fileName: String,
    errorText: String?,
    isSubmitting: Boolean,
    onUnlock: (String) -> Unit,
    onCancel: () -> Unit,
) {
    var password by remember { mutableStateOf("") }
    var visible by remember { mutableStateOf(false) }

    AlertDialog(
        onDismissRequest = onCancel,
        icon = { Icon(Icons.Outlined.Lock, contentDescription = null) },
        title = { Text(stringResource(R.string.password_dialog_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = stringResource(R.string.password_dialog_prompt, fileName),
                    style = MaterialTheme.typography.bodyMedium,
                )
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text(stringResource(R.string.password_label)) },
                    singleLine = true,
                    enabled = !isSubmitting,
                    isError = errorText != null,
                    supportingText = errorText?.let { err -> { Text(err) } },
                    visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(
                        keyboardType = KeyboardType.Password,
                        imeAction = ImeAction.Done,
                    ),
                    keyboardActions = KeyboardActions(
                        onDone = { if (password.isNotEmpty() && !isSubmitting) onUnlock(password) },
                    ),
                    trailingIcon = {
                        IconButton(onClick = { visible = !visible }) {
                            Icon(
                                imageVector = if (visible) Icons.Outlined.VisibilityOff else Icons.Outlined.Visibility,
                                contentDescription = stringResource(
                                    if (visible) R.string.password_hide_cd else R.string.password_show_cd,
                                ),
                            )
                        }
                    },
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        },
        confirmButton = {
            Button(
                onClick = { onUnlock(password) },
                enabled = password.isNotEmpty() && !isSubmitting,
            ) {
                Text(
                    stringResource(
                        if (isSubmitting) R.string.password_unlocking else R.string.password_unlock,
                    ),
                )
            }
        },
        dismissButton = {
            TextButton(onClick = onCancel, enabled = !isSubmitting) {
                Text(stringResource(R.string.action_cancel))
            }
        },
    )
}
