package com.upscalestudio.app.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.CompareArrows
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.upscalestudio.app.data.AppLanguage
import com.upscalestudio.app.data.CompareData
import com.upscalestudio.app.data.Strings
import com.upscalestudio.app.ui.theme.UpsColors

@Composable
fun CompareDialog(
    lang: AppLanguage,
    data: CompareData,
    onDismiss: () -> Unit,
) {
    var splitFraction by remember { mutableFloatStateOf(0.5f) }
    var zoom by remember { mutableStateOf(1f) }
    var stageSize by remember { mutableStateOf(IntSize.Zero) }

    val beforeImg = remember(data.before) { data.before.asImageBitmap() }
    val afterImg = remember(data.after) { data.after.asImageBitmap() }
    val ratio = (data.after.width.toFloat() / data.after.height.coerceAtLeast(1).toFloat()).coerceIn(0.5f, 2.2f)

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth(0.95f)
                .clip(RoundedCornerShape(22.dp))
                .border(1.dp, UpsColors.Border, RoundedCornerShape(22.dp)),
            color = UpsColors.BgCard,
        ) {
            Column(
                modifier = Modifier.padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = Strings.compareTitle(lang),
                            color = UpsColors.Text,
                            fontSize = 16.sp,
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = data.label,
                            color = UpsColors.Muted,
                            fontSize = 12.sp,
                            maxLines = 1,
                        )
                    }
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Rounded.Close, contentDescription = Strings.closeBtn(lang), tint = UpsColors.Text)
                    }
                }

                // Always LTR inside the split-screen stage so Left=Before, Right=After consistently
                CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Ltr) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .aspectRatio(ratio)
                            .clip(RoundedCornerShape(14.dp))
                            .background(Color.Black)
                            .onSizeChanged { stageSize = it }
                            .pointerInput(Unit) {
                                detectHorizontalDragGestures { change, dragAmount ->
                                    change.consume()
                                    if (stageSize.width > 0) {
                                        splitFraction = (splitFraction + dragAmount / stageSize.width.toFloat())
                                            .coerceIn(0.02f, 0.98f)
                                    }
                                }
                            },
                    ) {
                        Image(
                            bitmap = afterImg,
                            contentDescription = "After",
                            contentScale = ContentScale.Crop,
                            modifier = Modifier
                                .fillMaxSize()
                                .graphicsLayer(scaleX = zoom, scaleY = zoom),
                        )

                        Box(
                            modifier = Modifier
                                .fillMaxWidth(splitFraction)
                                .fillMaxHeight()
                                .clipToBounds(),
                        ) {
                            Image(
                                bitmap = beforeImg,
                                contentDescription = "Before",
                                contentScale = ContentScale.Crop,
                                modifier = Modifier
                                    .fillMaxHeight()
                                    .width(
                                        with(androidx.compose.ui.platform.LocalDensity.current) {
                                            stageSize.width.toDp()
                                        }
                                    )
                                    .graphicsLayer(scaleX = zoom, scaleY = zoom),
                            )
                        }

                        // Divider line + handle
                        Box(
                            modifier = Modifier
                                .fillMaxHeight()
                                .fillMaxWidth(splitFraction),
                            contentAlignment = Alignment.CenterEnd,
                        ) {
                            Box(
                                modifier = Modifier
                                    .width(2.dp)
                                    .fillMaxHeight()
                                    .background(Color.White.copy(alpha = 0.9f)),
                            )
                            Box(
                                modifier = Modifier
                                    .size(34.dp)
                                    .clip(CircleShape)
                                    .background(
                                        Brush.linearGradient(listOf(UpsColors.Teal, UpsColors.Indigo, UpsColors.Violet))
                                    )
                                    .border(2.dp, Color.White, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    Icons.AutoMirrored.Rounded.CompareArrows,
                                    contentDescription = null,
                                    tint = Color.White,
                                    modifier = Modifier.size(18.dp),
                                )
                            }
                        }

                        // Before / After corner pills
                        Text(
                            text = Strings.beforeTag(lang),
                            color = Color.White,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier
                                .align(Alignment.TopStart)
                                .padding(10.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(Color.Black.copy(alpha = 0.65f))
                                .padding(horizontal = 10.dp, vertical = 3.dp),
                        )
                        Text(
                            text = Strings.afterTag(lang),
                            color = Color(0xFF052E2B),
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                            modifier = Modifier
                                .align(Alignment.TopEnd)
                                .padding(10.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(UpsColors.Teal)
                                .padding(horizontal = 10.dp, vertical = 3.dp),
                        )
                    }
                }

                // Zoom selector (1x / 2x / 4x)
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    listOf(1f to "1×", 2f to "2×", 4f to "4×").forEach { (z, lbl) ->
                        FilterChip(
                            selected = zoom == z,
                            onClick = { zoom = z },
                            label = { Text(lbl, fontWeight = FontWeight.SemiBold) },
                            modifier = Modifier.padding(horizontal = 4.dp),
                            colors = FilterChipDefaults.filterChipColors(
                                selectedContainerColor = UpsColors.Teal.copy(alpha = 0.25f),
                                selectedLabelColor = UpsColors.TealSoft,
                            ),
                        )
                    }
                }
            }
        }
    }
}
