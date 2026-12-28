package com.upscalestudio.app.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.CompareArrows
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bolt
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Memory
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material.icons.rounded.SystemUpdate
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.upscalestudio.app.data.AiResourceProfile
import com.upscalestudio.app.data.AppLanguage
import com.upscalestudio.app.data.MediaItem
import com.upscalestudio.app.data.MediaTab
import com.upscalestudio.app.data.PhotoOutputFormat
import com.upscalestudio.app.data.ProcessingMode
import com.upscalestudio.app.data.QueueItemStatus
import com.upscalestudio.app.data.ScaleFactor
import com.upscalestudio.app.data.Strings
import com.upscalestudio.app.data.VideoTargetRes
import com.upscalestudio.app.engine.ModelManager
import com.upscalestudio.app.ui.theme.UpsColors
import com.upscalestudio.app.ui.theme.UpscaleStudioTheme

@Composable
fun MainScreen(
    ui: UiState,
    onSetLang: (AppLanguage) -> Unit,
    onSetTab: (MediaTab) -> Unit,
    onPickMedia: (append: Boolean) -> Unit,
    onRemoveItem: (Int) -> Unit,
    onClearQueue: () -> Unit,
    onSetScale: (ScaleFactor) -> Unit,
    onSetPhotoFormat: (PhotoOutputFormat) -> Unit,
    onSetVideoRes: (VideoTargetRes) -> Unit,
    onSetMode: (ProcessingMode) -> Unit,
    onSetResourceProfile: (AiResourceProfile) -> Unit,
    onSelectModel: (String) -> Unit,
    onToggleModelGuide: (Boolean) -> Unit,
    onDownloadModel: (String) -> Unit,
    onStart: () -> Unit,
    onCancel: () -> Unit,
    onCompare: (MediaItem) -> Unit,
    onCloseCompare: () -> Unit,
    onShare: (MediaItem) -> Unit,
    onCheckUpdates: () -> Unit = {},
    onDismissUpdate: () -> Unit = {},
    onOpenUrl: (String) -> Unit = {},
) {
    val dir = if (ui.language == AppLanguage.FA) LayoutDirection.Rtl else LayoutDirection.Ltr
    val lang = ui.language
    val isPhoto = ui.tab == MediaTab.PHOTO

    CompositionLocalProvider(LocalLayoutDirection provides dir) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        listOf(Color(0xFF0A1024), UpsColors.Bg, Color(0xFF04070E))
                    )
                )
                .statusBarsPadding(),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                TopHeader(
                    lang = lang,
                    onSetLang = onSetLang,
                    onCheckUpdates = onCheckUpdates,
                )

                MediaTabSwitcher(
                    lang = lang,
                    activeTab = ui.tab,
                    enabled = !ui.isBusy,
                    onSelect = onSetTab,
                )

                PickerAndQueueCard(
                    lang = lang,
                    isPhoto = isPhoto,
                    queue = ui.activeQueue,
                    isBusy = ui.isBusy,
                    onPick = { onPickMedia(false) },
                    onAddMore = { onPickMedia(true) },
                    onRemove = onRemoveItem,
                    onClear = onClearQueue,
                )

                if (isPhoto) {
                    PhotoSettingsSection(
                        lang = lang,
                        firstItem = ui.activeQueue.firstOrNull(),
                        scale = ui.scale,
                        format = ui.photoFormat,
                        enabled = !ui.isBusy,
                        onSetScale = onSetScale,
                        onSetFormat = onSetPhotoFormat,
                    )
                } else {
                    VideoSettingsSection(
                        lang = lang,
                        targetRes = ui.videoTargetRes,
                        enabled = !ui.isBusy,
                        onSetRes = onSetVideoRes,
                    )
                }

                ProcessingModeCard(
                    lang = lang,
                    mode = ui.mode,
                    gpuName = ui.vulkanGpuName,
                    selectedModelId = ui.selectedModelId,
                    installedModelIds = ui.installedModelIds,
                    resourceProfile = ui.resourceProfile,
                    enabled = !ui.isBusy,
                    onSetMode = onSetMode,
                    onSetProfile = onSetResourceProfile,
                    onSelectModel = onSelectModel,
                    onOpenModelGuide = { onToggleModelGuide(true) },
                )

                ui.bannerMessage?.let { msg ->
                    Surface(
                        color = UpsColors.Warn.copy(alpha = 0.12f),
                        shape = RoundedCornerShape(14.dp),
                        border = BorderStroke(1.dp, UpsColors.Warn.copy(alpha = 0.35f)),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = msg,
                            color = Color(0xFFFDE68A),
                            fontSize = 12.sp,
                            modifier = Modifier.padding(12.dp),
                        )
                    }
                }

                ActionPanel(
                    ui = ui,
                    onStart = onStart,
                    onCancel = onCancel,
                    onCompare = onCompare,
                    onShare = onShare,
                    onNew = onClearQueue,
                )

                Text(
                    text = Strings.footerOffline(lang),
                    color = UpsColors.Muted2,
                    fontSize = 11.sp,
                    modifier = Modifier
                        .align(Alignment.CenterHorizontally)
                        .padding(top = 4.dp, bottom = 18.dp),
                )
            }

            if (ui.compareLoading) {
                Box(
                    modifier = Modifier
                        .fillMaxSize()
                        .background(Color.Black.copy(alpha = 0.65f)),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(color = UpsColors.Teal)
                }
            }

            ui.compareData?.let { cmp ->
                CompareDialog(
                    lang = lang,
                    data = cmp,
                    onDismiss = onCloseCompare,
                )
            }

            if (ui.showModelGuide) {
                ModelGuideDialog(
                    lang = lang,
                    selectedModelId = ui.selectedModelId,
                    installedIds = ui.installedModelIds,
                    downloadingIds = ui.downloadingModelIds,
                    onSelect = {
                        onSelectModel(it)
                        onToggleModelGuide(false)
                    },
                    onDownload = onDownloadModel,
                    onDismiss = { onToggleModelGuide(false) },
                )
            }

            if (ui.showUpdateDialog) {
                UpdateDialog(
                    lang = lang,
                    checking = ui.updateChecking,
                    info = ui.updateInfo,
                    error = ui.updateError,
                    onDownload = { url -> onOpenUrl(url) },
                    onDismiss = onDismissUpdate,
                )
            }
        }
    }
}

@Composable
private fun TopHeader(
    lang: AppLanguage,
    onSetLang: (AppLanguage) -> Unit,
    onCheckUpdates: () -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier.weight(1f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(Brush.linearGradient(listOf(UpsColors.Teal, UpsColors.Indigo, UpsColors.Violet))),
                contentAlignment = Alignment.Center,
            ) {
                Icon(Icons.Rounded.AutoAwesome, contentDescription = null, tint = Color.White, modifier = Modifier.size(22.dp))
            }
            Column {
                Text(
                    text = "UpscaleStudio",
                    color = UpsColors.Text,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.ExtraBold,
                )
                Text(
                    text = Strings.tagline(lang),
                    color = UpsColors.Muted,
                    fontSize = 11.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            // Optional Check for Updates button (100% opt-in, no background network calls)
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(Color.White.copy(alpha = 0.06f))
                    .border(1.dp, UpsColors.Border, RoundedCornerShape(10.dp))
                    .clickable(onClick = onCheckUpdates),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.SystemUpdate,
                    contentDescription = Strings.checkUpdateTitle(lang),
                    tint = UpsColors.TealSoft,
                    modifier = Modifier.size(18.dp),
                )
            }

            // FA / EN pill toggle
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(10.dp))
                    .background(Color.White.copy(alpha = 0.06f))
                    .border(1.dp, UpsColors.Border, RoundedCornerShape(10.dp))
                    .padding(3.dp),
                horizontalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                listOf(AppLanguage.FA to "FA", AppLanguage.EN to "EN").forEach { (l, label) ->
                    val active = l == lang
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(7.dp))
                            .background(if (active) UpsColors.Teal.copy(alpha = 0.25f) else Color.Transparent)
                            .clickable { onSetLang(l) }
                            .padding(horizontal = 9.dp, vertical = 5.dp),
                    ) {
                        Text(
                            text = label,
                            color = if (active) UpsColors.TealSoft else UpsColors.Muted,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun UpdateDialog(
    lang: AppLanguage,
    checking: Boolean,
    info: com.upscalestudio.app.engine.UpdateInfo?,
    error: String?,
    onDownload: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    Dialog(onDismissRequest = onDismiss) {
        Surface(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(20.dp))
                .border(1.dp, UpsColors.Border, RoundedCornerShape(20.dp)),
            color = UpsColors.BgCard,
        ) {
            Column(
                modifier = Modifier.padding(18.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = Strings.checkUpdateTitle(lang),
                        color = UpsColors.Text,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.Bold,
                    )
                    IconButton(onClick = onDismiss, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = Strings.closeBtn(lang), tint = UpsColors.Muted)
                    }
                }

                when {
                    checking -> {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            CircularProgressIndicator(color = UpsColors.Teal, modifier = Modifier.size(22.dp), strokeWidth = 2.5.dp)
                            Text(Strings.checkingUpdate(lang), color = UpsColors.Muted, fontSize = 13.sp)
                        }
                    }
                    error != null -> {
                        Text(Strings.updateError(lang), color = UpsColors.Danger, fontSize = 13.sp)
                    }
                    info != null && info.hasUpdate -> {
                        Text(Strings.updateAvailable(lang, info.latestVersion), color = UpsColors.Ok, fontSize = 14.sp, fontWeight = FontWeight.Bold)
                        Text(Strings.updateCurrentLabel(lang, info.currentVersion), color = UpsColors.Muted, fontSize = 12.sp)
                        Button(
                            onClick = { onDownload(info.apkDownloadUrl) },
                            modifier = Modifier.fillMaxWidth(),
                            colors = ButtonDefaults.buttonColors(containerColor = UpsColors.Teal, contentColor = Color(0xFF042622)),
                            shape = RoundedCornerShape(11.dp),
                        ) {
                            Icon(Icons.Rounded.Download, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(Strings.updateDownloadBtn(lang), fontWeight = FontWeight.Bold)
                        }
                    }
                    info != null -> {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Icon(Icons.Rounded.CheckCircle, contentDescription = null, tint = UpsColors.Ok, modifier = Modifier.size(20.dp))
                            Text(Strings.updateUpToDate(lang, info.currentVersion), color = UpsColors.Text, fontSize = 13.5.sp)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MediaTabSwitcher(
    lang: AppLanguage,
    activeTab: MediaTab,
    enabled: Boolean,
    onSelect: (MediaTab) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(UpsColors.BgCard)
            .border(1.dp, UpsColors.Border, RoundedCornerShape(14.dp))
            .padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        TabItem(
            modifier = Modifier.weight(1f),
            icon = Icons.Rounded.Image,
            label = Strings.tabPhoto(lang),
            active = activeTab == MediaTab.PHOTO,
            enabled = enabled,
            onClick = { onSelect(MediaTab.PHOTO) },
        )
        TabItem(
            modifier = Modifier.weight(1f),
            icon = Icons.Rounded.Movie,
            label = Strings.tabVideo(lang),
            active = activeTab == MediaTab.VIDEO,
            enabled = enabled,
            onClick = { onSelect(MediaTab.VIDEO) },
        )
    }
}

@Composable
private fun TabItem(
    modifier: Modifier,
    icon: ImageVector,
    label: String,
    active: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val bg = if (active) {
        Brush.linearGradient(listOf(UpsColors.Teal.copy(alpha = 0.24f), UpsColors.Indigo.copy(alpha = 0.28f)))
    } else {
        Brush.linearGradient(listOf(Color.Transparent, Color.Transparent))
    }
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(bg)
            .border(
                1.dp,
                if (active) UpsColors.BorderActive else Color.Transparent,
                RoundedCornerShape(10.dp),
            )
            .clickable(enabled = enabled, onClick = onClick)
            .padding(vertical = 10.dp),
        horizontalArrangement = Arrangement.Center,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = if (active) UpsColors.TealSoft else UpsColors.Muted,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(7.dp))
        Text(
            text = label,
            color = if (active) Color.White else UpsColors.Muted,
            fontSize = 14.sp,
            fontWeight = FontWeight.Bold,
        )
    }
}

@Composable
private fun PickerAndQueueCard(
    lang: AppLanguage,
    isPhoto: Boolean,
    queue: List<MediaItem>,
    isBusy: Boolean,
    onPick: () -> Unit,
    onAddMore: () -> Unit,
    onRemove: (Int) -> Unit,
    onClear: () -> Unit,
) {
    GlassCard {
        if (queue.isEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(enabled = !isBusy, onClick = onPick)
                    .padding(vertical = 18.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(48.dp)
                        .clip(RoundedCornerShape(14.dp))
                        .background(UpsColors.Teal.copy(alpha = 0.14f))
                        .border(1.dp, UpsColors.Teal.copy(alpha = 0.35f), RoundedCornerShape(14.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = if (isPhoto) Icons.Rounded.Image else Icons.Rounded.Movie,
                        contentDescription = null,
                        tint = UpsColors.TealSoft,
                        modifier = Modifier.size(26.dp),
                    )
                }
                Text(
                    text = if (isPhoto) Strings.pickPhotoTitle(lang) else Strings.pickVideoTitle(lang),
                    color = UpsColors.Text,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = if (isPhoto) Strings.pickPhotoSub(lang) else Strings.pickVideoSub(lang),
                    color = UpsColors.Muted,
                    fontSize = 11.5.sp,
                )
            }
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(Strings.queueTitle(lang), color = UpsColors.Text, fontWeight = FontWeight.Bold, fontSize = 13.5.sp)
                        Box(
                            modifier = Modifier
                                .clip(CircleShape)
                                .background(UpsColors.Teal)
                                .padding(horizontal = 8.dp, vertical = 1.dp),
                        ) {
                            Text(Strings.fmtNum(lang, queue.size), color = Color(0xFF052E2B), fontSize = 11.sp, fontWeight = FontWeight.Bold)
                        }
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        OutlinedButton(
                            onClick = onAddMore,
                            enabled = !isBusy,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            border = BorderStroke(1.dp, UpsColors.Teal.copy(alpha = 0.45f)),
                            shape = RoundedCornerShape(9.dp),
                        ) {
                            Text(Strings.addMore(lang), color = UpsColors.TealSoft, fontSize = 11.5.sp)
                        }
                        TextButton(
                            onClick = onClear,
                            enabled = !isBusy,
                            contentPadding = PaddingValues(horizontal = 8.dp, vertical = 4.dp),
                        ) {
                            Text(Strings.clearQueue(lang), color = UpsColors.Muted, fontSize = 11.5.sp)
                        }
                    }
                }

                queue.forEachIndexed { idx, item ->
                    QueueRow(
                        lang = lang,
                        item = item,
                        canRemove = !isBusy,
                        onRemove = { onRemove(idx) },
                    )
                }
            }
        }
    }
}

@Composable
private fun QueueRow(
    lang: AppLanguage,
    item: MediaItem,
    canRemove: Boolean,
    onRemove: () -> Unit,
) {
    val thumbBmp = remember(item.thumbnail) { item.thumbnail?.asImageBitmap() }
    val statusColor = when (item.status) {
        QueueItemStatus.DONE -> UpsColors.Ok
        QueueItemStatus.RUNNING -> UpsColors.Teal
        QueueItemStatus.ERROR -> UpsColors.Danger
        else -> UpsColors.Muted
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(Color.White.copy(alpha = 0.035f))
            .border(1.dp, UpsColors.Border, RoundedCornerShape(12.dp))
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(
            modifier = Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(Color.Black.copy(alpha = 0.4f)),
            contentAlignment = Alignment.Center,
        ) {
            if (thumbBmp != null) {
                Image(thumbBmp, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            } else {
                Icon(Icons.Rounded.Image, contentDescription = null, tint = UpsColors.Muted2)
            }
        }
        Column(modifier = Modifier.weight(1f)) {
            Text(item.name, color = UpsColors.Text, fontSize = 13.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val dims = "${Strings.fmtNum(lang, item.width)}×${Strings.fmtNum(lang, item.height)}"
            val extra = if (item.durationMs > 0) " · ${Strings.formatDuration(lang, item.durationMs)}" else " · ${item.formatLabel}"
            Text("$dims$extra · ${Strings.formatBytes(lang, item.sizeBytes)}", color = UpsColors.Muted, fontSize = 11.sp, maxLines = 1)
        }
        Text(
            text = Strings.statusLabel(lang, item.status),
            color = statusColor,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
        )
        if (canRemove) {
            IconButton(onClick = onRemove, modifier = Modifier.size(26.dp)) {
                Icon(Icons.Rounded.Close, contentDescription = "Remove", tint = UpsColors.Muted, modifier = Modifier.size(16.dp))
            }
        }
    }
}

@Composable
private fun PhotoSettingsSection(
    lang: AppLanguage,
    firstItem: MediaItem?,
    scale: ScaleFactor,
    format: PhotoOutputFormat,
    enabled: Boolean,
    onSetScale: (ScaleFactor) -> Unit,
    onSetFormat: (PhotoOutputFormat) -> Unit,
) {
    GlassCard {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            StepTitle(Strings.fmtNum(lang, 1), Strings.stepScale(lang))
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                ScaleFactor.entries.forEach { sf ->
                    val sub = if (firstItem != null) {
                        "${Strings.fmtNum(lang, firstItem.width * sf.factor)}×${Strings.fmtNum(lang, firstItem.height * sf.factor)}"
                    } else if (sf == ScaleFactor.X2) {
                        if (lang == AppLanguage.EN) "Fast & natural" else "سریع و طبیعی"
                    } else {
                        if (lang == AppLanguage.EN) "Max detail" else "حداکثر جزئیات"
                    }
                    SegOption(
                        modifier = Modifier.weight(1f),
                        title = "${sf.factor}×",
                        sub = sub,
                        active = sf == scale,
                        enabled = enabled,
                        onClick = { onSetScale(sf) },
                    )
                }
            }

            StepTitle(Strings.fmtNum(lang, 2), Strings.stepFormat(lang))
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                PhotoOutputFormat.entries.forEach { fmt ->
                    val sub = when (fmt) {
                        PhotoOutputFormat.PNG -> if (lang == AppLanguage.EN) "Lossless" else "بدون افت"
                        PhotoOutputFormat.JPG -> if (lang == AppLanguage.EN) "95%" else "کم‌حجم ۹۵٪"
                        PhotoOutputFormat.WEBP -> if (lang == AppLanguage.EN) "Modern" else "مدرن"
                    }
                    SegOption(
                        modifier = Modifier.weight(1f),
                        title = fmt.label,
                        sub = sub,
                        active = fmt == format,
                        enabled = enabled,
                        onClick = { onSetFormat(fmt) },
                    )
                }
            }
        }
    }
}

@Composable
private fun VideoSettingsSection(
    lang: AppLanguage,
    targetRes: VideoTargetRes,
    enabled: Boolean,
    onSetRes: (VideoTargetRes) -> Unit,
) {
    GlassCard {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            StepTitle(Strings.fmtNum(lang, 1), Strings.stepTargetRes(lang))
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                VideoTargetRes.entries.forEach { res ->
                    SegOption(
                        modifier = Modifier.weight(1f),
                        title = res.label,
                        sub = res.sub,
                        active = res == targetRes,
                        enabled = enabled,
                        onClick = { onSetRes(res) },
                    )
                }
            }
        }
    }
}

@Composable
private fun ProcessingModeCard(
    lang: AppLanguage,
    mode: ProcessingMode,
    gpuName: String,
    selectedModelId: String,
    installedModelIds: Set<String>,
    resourceProfile: AiResourceProfile,
    enabled: Boolean,
    onSetMode: (ProcessingMode) -> Unit,
    onSetProfile: (AiResourceProfile) -> Unit,
    onSelectModel: (String) -> Unit,
    onOpenModelGuide: () -> Unit,
) {
    GlassCard {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                StepTitle(Strings.fmtNum(lang, 3), Strings.stepMode(lang))
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(if (gpuName.isNotBlank()) UpsColors.Ok.copy(alpha = 0.14f) else Color.White.copy(alpha = 0.06f))
                        .border(1.dp, if (gpuName.isNotBlank()) UpsColors.Ok.copy(alpha = 0.35f) else UpsColors.Border, RoundedCornerShape(999.dp))
                        .padding(horizontal = 9.dp, vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Icon(
                        Icons.Rounded.Memory,
                        contentDescription = null,
                        tint = if (gpuName.isNotBlank()) UpsColors.Ok else UpsColors.Muted,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        text = if (gpuName.isNotBlank()) gpuName.take(22) else Strings.gpuCpuOnly(lang),
                        color = if (gpuName.isNotBlank()) UpsColors.TealSoft else UpsColors.Muted,
                        fontSize = 10.5.sp,
                        maxLines = 1,
                    )
                }
            }

            ModeTile(
                icon = Icons.Rounded.Bolt,
                iconTint = UpsColors.TealSoft,
                title = Strings.modeFastTitle(lang),
                badge = Strings.modeFastBadge(lang),
                badgeBg = UpsColors.Teal,
                badgeFg = Color(0xFF052E2B),
                desc = Strings.modeFastDesc(lang),
                active = mode == ProcessingMode.FAST,
                enabled = enabled,
                onClick = { onSetMode(ProcessingMode.FAST) },
            )
            ModeTile(
                icon = Icons.Rounded.Tune,
                iconTint = UpsColors.IndigoSoft,
                title = Strings.modeSmartTitle(lang),
                badge = Strings.modeSmartBadge(lang),
                badgeBg = UpsColors.Indigo,
                badgeFg = Color.White,
                desc = Strings.modeSmartDesc(lang),
                active = mode == ProcessingMode.SMART,
                enabled = enabled,
                onClick = { onSetMode(ProcessingMode.SMART) },
            )
            ModeTile(
                icon = Icons.Rounded.AutoAwesome,
                iconTint = UpsColors.VioletSoft,
                title = Strings.modeAiTitle(lang),
                badge = Strings.modeAiBadge(lang),
                badgeBg = UpsColors.Violet,
                badgeFg = Color.White,
                desc = Strings.modeAiDesc(lang),
                active = mode == ProcessingMode.AI,
                enabled = enabled,
                onClick = { onSetMode(ProcessingMode.AI) },
            )

            if (mode == ProcessingMode.AI) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(12.dp))
                        .background(UpsColors.Warn.copy(alpha = 0.06f))
                        .border(1.dp, UpsColors.Warn.copy(alpha = 0.22f), RoundedCornerShape(12.dp))
                        .padding(10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    val activeSpec = ModelManager.CURATED_MODELS.find { it.id == selectedModelId }
                        ?: ModelManager.CURATED_MODELS.first()
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(Strings.aiModelLabel(lang), color = UpsColors.Muted, fontSize = 11.sp)
                            Text(activeSpec.name, color = UpsColors.Text, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                        }
                        OutlinedButton(
                            onClick = onOpenModelGuide,
                            enabled = enabled,
                            border = BorderStroke(1.dp, UpsColors.Violet.copy(alpha = 0.55f)),
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                            shape = RoundedCornerShape(9.dp),
                        ) {
                            Text(Strings.modelGuideBtn(lang), color = UpsColors.VioletSoft, fontSize = 11.5.sp)
                        }
                    }

                    // Installed models quick switcher if >1 installed
                    if (installedModelIds.size > 1) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            ModelManager.CURATED_MODELS.filter { installedModelIds.contains(it.id) }.forEach { m ->
                                val act = m.id == selectedModelId
                                Box(
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(8.dp))
                                        .background(if (act) UpsColors.Violet.copy(alpha = 0.28f) else Color.White.copy(alpha = 0.05f))
                                        .clickable(enabled = enabled) { onSelectModel(m.id) }
                                        .padding(horizontal = 8.dp, vertical = 4.dp),
                                ) {
                                    Text(m.name.substringBefore(" ("), color = if (act) Color.White else UpsColors.Muted, fontSize = 11.sp)
                                }
                            }
                        }
                    }

                    Text(Strings.aiTileLabel(lang), color = UpsColors.Muted, fontSize = 11.sp)
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf(
                            AiResourceProfile.AUTO to Strings.tileAuto(lang),
                            AiResourceProfile.LIGHT to Strings.tileLight(lang),
                            AiResourceProfile.ECO to Strings.tileEco(lang),
                        ).forEach { (prof, lbl) ->
                            SegOption(
                                modifier = Modifier.weight(1f),
                                title = lbl,
                                sub = "",
                                active = prof == resourceProfile,
                                enabled = enabled,
                                onClick = { onSetProfile(prof) },
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ModeTile(
    icon: ImageVector,
    iconTint: Color,
    title: String,
    badge: String,
    badgeBg: Color,
    badgeFg: Color,
    desc: String,
    active: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(13.dp))
            .background(if (active) UpsColors.Teal.copy(alpha = 0.11f) else Color.White.copy(alpha = 0.025f))
            .border(1.dp, if (active) UpsColors.BorderActive else UpsColors.Border, RoundedCornerShape(13.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(11.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            modifier = Modifier
                .size(34.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(iconTint.copy(alpha = 0.16f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(icon, contentDescription = null, tint = iconTint, modifier = Modifier.size(18.dp))
        }
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(title, color = UpsColors.Text, fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
                Box(
                    modifier = Modifier
                        .clip(RoundedCornerShape(999.dp))
                        .background(badgeBg)
                        .padding(horizontal = 7.dp, vertical = 1.dp),
                ) {
                    Text(badge, color = badgeFg, fontSize = 9.5.sp, fontWeight = FontWeight.Bold)
                }
            }
            Text(desc, color = UpsColors.Muted, fontSize = 11.5.sp, lineHeight = 17.sp)
        }
    }
}

@Composable
private fun ActionPanel(
    ui: UiState,
    onStart: () -> Unit,
    onCancel: () -> Unit,
    onCompare: (MediaItem) -> Unit,
    onShare: (MediaItem) -> Unit,
    onNew: () -> Unit,
) {
    val lang = ui.language
    val isPhoto = ui.tab == MediaTab.PHOTO

    GlassCard {
        when {
            ui.isBusy -> {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(ui.progress.stageText, color = UpsColors.Text, fontWeight = FontWeight.Bold, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(ui.progress.detailText, color = UpsColors.Muted, fontSize = 12.sp)
                        }
                        Text("${Strings.fmtNum(lang, ui.progress.percent)}%", color = UpsColors.TealSoft, fontSize = 18.sp, fontWeight = FontWeight.ExtraBold)
                    }
                    LinearProgressIndicator(
                        progress = { ui.progress.percent / 100f },
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(8.dp)
                            .clip(RoundedCornerShape(999.dp)),
                        color = UpsColors.Teal,
                        trackColor = Color.White.copy(alpha = 0.08f),
                    )
                    OutlinedButton(
                        onClick = onCancel,
                        modifier = Modifier.fillMaxWidth(),
                        border = BorderStroke(1.dp, UpsColors.Danger.copy(alpha = 0.5f)),
                        shape = RoundedCornerShape(11.dp),
                    ) {
                        Text(Strings.cancelBtn(lang), color = UpsColors.Danger, fontWeight = FontWeight.SemiBold)
                    }
                }
            }
            ui.lastDoneItem != null -> {
                val done = ui.lastDoneItem
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Icon(Icons.Rounded.CheckCircle, contentDescription = null, tint = UpsColors.Ok, modifier = Modifier.size(24.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            Text(Strings.doneTitle(lang, isPhoto), color = UpsColors.Text, fontWeight = FontWeight.Bold, fontSize = 13.5.sp)
                            Text(
                                text = "${done.outputName ?: ""} · ${Strings.fmtNum(lang, done.outputWidth)}×${Strings.fmtNum(lang, done.outputHeight)} · ${Strings.formatBytes(lang, done.outputSizeBytes)}",
                                color = UpsColors.Muted,
                                fontSize = 11.5.sp,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(
                            onClick = { onCompare(done) },
                            modifier = Modifier.weight(1f),
                            colors = ButtonDefaults.buttonColors(containerColor = UpsColors.Teal, contentColor = Color(0xFF042622)),
                            shape = RoundedCornerShape(11.dp),
                        ) {
                            Icon(Icons.AutoMirrored.Rounded.CompareArrows, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(Modifier.width(5.dp))
                            Text(Strings.compareBtn(lang), fontWeight = FontWeight.Bold, fontSize = 12.5.sp)
                        }
                        OutlinedButton(
                            onClick = { onShare(done) },
                            border = BorderStroke(1.dp, UpsColors.BorderActive),
                            shape = RoundedCornerShape(11.dp),
                        ) {
                            Icon(Icons.Rounded.Share, contentDescription = null, tint = UpsColors.TealSoft, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text(Strings.shareBtn(lang), color = UpsColors.Text, fontSize = 12.sp)
                        }
                        TextButton(onClick = onNew) {
                            Text(Strings.newBtn(lang), color = UpsColors.Muted, fontSize = 12.sp)
                        }
                    }
                }
            }
            else -> {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    ui.lastError?.let { err ->
                        Text(err, color = UpsColors.Danger, fontSize = 12.sp)
                    }
                    Button(
                        onClick = onStart,
                        enabled = ui.activeQueue.isNotEmpty(),
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(50.dp),
                        colors = ButtonDefaults.buttonColors(
                            containerColor = UpsColors.Teal,
                            contentColor = Color(0xFF042622),
                            disabledContainerColor = Color.White.copy(alpha = 0.08f),
                            disabledContentColor = UpsColors.Muted2,
                        ),
                        shape = RoundedCornerShape(13.dp),
                    ) {
                        Icon(Icons.Rounded.AutoAwesome, contentDescription = null, modifier = Modifier.size(19.dp))
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = Strings.startBtn(lang, ui.activeQueue.size, isPhoto),
                            fontSize = 15.sp,
                            fontWeight = FontWeight.ExtraBold,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ModelGuideDialog(
    lang: AppLanguage,
    selectedModelId: String,
    installedIds: Set<String>,
    downloadingIds: Set<String>,
    onSelect: (String) -> Unit,
    onDownload: (String) -> Unit,
    onDismiss: () -> Unit,
) {
    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            modifier = Modifier
                .fillMaxWidth(0.94f)
                .clip(RoundedCornerShape(22.dp))
                .border(1.dp, UpsColors.Border, RoundedCornerShape(22.dp)),
            color = UpsColors.BgCard,
        ) {
            Column(
                modifier = Modifier
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(Strings.modelGuideTitle(lang), color = UpsColors.Text, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                        Text(Strings.modelGuideSub(lang), color = UpsColors.Muted, fontSize = 11.5.sp)
                    }
                    IconButton(onClick = onDismiss) {
                        Icon(Icons.Rounded.Close, contentDescription = Strings.closeBtn(lang), tint = UpsColors.Text)
                    }
                }

                ModelManager.CURATED_MODELS.forEach { spec ->
                    val installed = spec.builtin || installedIds.contains(spec.id)
                    val active = spec.id == selectedModelId
                    val downloading = downloadingIds.contains(spec.id)
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(14.dp))
                            .background(Color.White.copy(alpha = 0.035f))
                            .border(1.dp, if (active) UpsColors.BorderActive else UpsColors.Border, RoundedCornerShape(14.dp))
                            .padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(spec.name, color = UpsColors.Text, fontWeight = FontWeight.Bold, fontSize = 13.5.sp)
                            Text(
                                text = "${spec.sizeLabel} · ${if (lang == AppLanguage.EN) spec.gpuHintEn else spec.gpuHintFa}",
                                color = UpsColors.TealSoft,
                                fontSize = 11.sp,
                            )
                        }
                        Text(
                            text = if (lang == AppLanguage.EN) spec.descEn else spec.descFa,
                            color = UpsColors.Muted,
                            fontSize = 11.5.sp,
                            lineHeight = 16.sp,
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            when {
                                active -> {
                                    Text(Strings.activeBadge(lang), color = UpsColors.Ok, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                                }
                                installed -> {
                                    OutlinedButton(
                                        onClick = { onSelect(spec.id) },
                                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                                        shape = RoundedCornerShape(9.dp),
                                    ) {
                                        Text(Strings.selectBtn(lang), color = UpsColors.TealSoft, fontSize = 12.sp)
                                    }
                                }
                                else -> {
                                    Button(
                                        onClick = { onDownload(spec.id) },
                                        enabled = !downloading,
                                        colors = ButtonDefaults.buttonColors(containerColor = UpsColors.Violet, contentColor = Color.White),
                                        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                                        shape = RoundedCornerShape(9.dp),
                                    ) {
                                        Icon(Icons.Rounded.Download, contentDescription = null, modifier = Modifier.size(15.dp))
                                        Spacer(Modifier.width(5.dp))
                                        Text(
                                            text = if (downloading) Strings.downloadingBtn(lang) else Strings.downloadBtn(lang),
                                            fontSize = 12.sp,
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
}

@Composable
private fun StepTitle(num: String, title: String) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
        Box(
            modifier = Modifier
                .size(22.dp)
                .clip(RoundedCornerShape(7.dp))
                .background(UpsColors.Teal.copy(alpha = 0.16f))
                .border(1.dp, UpsColors.Teal.copy(alpha = 0.4f), RoundedCornerShape(7.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Text(num, color = UpsColors.TealSoft, fontSize = 11.sp, fontWeight = FontWeight.Bold)
        }
        Text(title, color = UpsColors.Text, fontSize = 13.5.sp, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun SegOption(
    modifier: Modifier,
    title: String,
    sub: String,
    active: Boolean,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(10.dp))
            .background(if (active) UpsColors.Teal.copy(alpha = 0.2f) else Color.White.copy(alpha = 0.035f))
            .border(1.dp, if (active) UpsColors.BorderActive else UpsColors.Border, RoundedCornerShape(10.dp))
            .clickable(enabled = enabled, onClick = onClick)
            .padding(vertical = 8.dp, horizontal = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(title, color = if (active) Color.White else UpsColors.Muted, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        if (sub.isNotBlank()) {
            Text(sub, color = if (active) UpsColors.TealSoft else UpsColors.Muted2, fontSize = 10.sp, maxLines = 1)
        }
    }
}

@Composable
private fun GlassCard(content: @Composable () -> Unit) {
    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(18.dp))
            .border(1.dp, UpsColors.Border, RoundedCornerShape(18.dp)),
        color = UpsColors.BgCard,
    ) {
        Box(modifier = Modifier.padding(14.dp)) {
            content()
        }
    }
}

@Preview(showBackground = true, widthDp = 390, heightDp = 820)
@Composable
fun MainScreenPreviewFa() {
    UpscaleStudioTheme {
        MainScreen(
            ui = UiState(
                language = AppLanguage.FA,
                tab = MediaTab.PHOTO,
                mode = ProcessingMode.AI,
                vulkanGpuName = "Adreno 740",
            ),
            onSetLang = {},
            onSetTab = {},
            onPickMedia = {},
            onRemoveItem = {},
            onClearQueue = {},
            onSetScale = {},
            onSetPhotoFormat = {},
            onSetVideoRes = {},
            onSetMode = {},
            onSetResourceProfile = {},
            onSelectModel = {},
            onToggleModelGuide = {},
            onDownloadModel = {},
            onStart = {},
            onCancel = {},
            onCompare = {},
            onCloseCompare = {},
            onShare = {},
        )
    }
}

@Preview(showBackground = true, widthDp = 390, heightDp = 820)
@Composable
fun MainScreenPreviewEn() {
    UpscaleStudioTheme {
        MainScreen(
            ui = UiState(
                language = AppLanguage.EN,
                tab = MediaTab.VIDEO,
                mode = ProcessingMode.SMART,
                vulkanGpuName = "Mali-G715",
            ),
            onSetLang = {},
            onSetTab = {},
            onPickMedia = {},
            onRemoveItem = {},
            onClearQueue = {},
            onSetScale = {},
            onSetPhotoFormat = {},
            onSetVideoRes = {},
            onSetMode = {},
            onSetResourceProfile = {},
            onSelectModel = {},
            onToggleModelGuide = {},
            onDownloadModel = {},
            onStart = {},
            onCancel = {},
            onCompare = {},
            onCloseCompare = {},
            onShare = {},
        )
    }
}
