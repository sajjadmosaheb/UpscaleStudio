package com.upscalestudio.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.core.content.ContextCompat
import com.upscalestudio.app.data.MediaItem
import com.upscalestudio.app.data.MediaTab
import com.upscalestudio.app.ui.MainScreen
import com.upscalestudio.app.ui.MainViewModel
import com.upscalestudio.app.ui.theme.UpscaleStudioTheme

class MainActivity : ComponentActivity() {
    private val vm: MainViewModel by viewModels()
    private var appendPick = false

    private val pickPhotosLauncher = registerForActivityResult(
        ActivityResultContracts.PickMultipleVisualMedia(20),
    ) { uris ->
        if (uris.isNotEmpty()) {
            vm.addPhotos(uris, replace = !appendPick)
        }
    }

    private val pickVideoLauncher = registerForActivityResult(
        ActivityResultContracts.PickVisualMedia(),
    ) { uri ->
        if (uri != null) {
            vm.addVideos(listOf(uri), replace = !appendPick)
        }
    }

    private val notifPermLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { /* optional notification permission */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        requestNotificationsIfNeeded()
        handleShareIntent(intent)

        setContent {
            UpscaleStudioTheme {
                val ui by vm.ui.collectAsState()
                MainScreen(
                    ui = ui,
                    onSetLang = vm::setLanguage,
                    onSetTab = vm::setTab,
                    onPickMedia = { append ->
                        appendPick = append
                        if (ui.tab == MediaTab.PHOTO) {
                            pickPhotosLauncher.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                            )
                        } else {
                            pickVideoLauncher.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.VideoOnly),
                            )
                        }
                    },
                    onRemoveItem = vm::removeQueueItem,
                    onClearQueue = vm::clearActiveQueue,
                    onSetScale = vm::setScale,
                    onSetPhotoFormat = vm::setPhotoFormat,
                    onSetVideoRes = vm::setVideoTargetRes,
                    onSetMode = vm::setMode,
                    onSetResourceProfile = vm::setResourceProfile,
                    onSelectModel = vm::selectModel,
                    onToggleModelGuide = vm::toggleModelGuide,
                    onDownloadModel = vm::downloadModel,
                    onStart = vm::startProcessing,
                    onCancel = vm::cancelProcessing,
                    onCompare = vm::openCompare,
                    onCloseCompare = vm::closeCompare,
                    onShare = ::shareResult,
                    onCheckUpdates = vm::checkForUpdates,
                    onDismissUpdate = vm::dismissUpdateDialog,
                    onOpenUrl = ::openExternalUrl,
                )
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleShareIntent(intent)
    }

    private fun handleShareIntent(intent: Intent?) {
        if (intent == null) return
        val mime = intent.type ?: return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val uri = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(Intent.EXTRA_STREAM)
                } ?: return
                if (mime.startsWith("image/")) {
                    vm.addPhotos(listOf(uri), replace = true)
                } else if (mime.startsWith("video/")) {
                    vm.addVideos(listOf(uri), replace = true)
                }
            }
            Intent.ACTION_SEND_MULTIPLE -> {
                val uris = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
                } ?: return
                if (mime.startsWith("image/")) {
                    vm.addPhotos(uris, replace = true)
                } else if (mime.startsWith("video/")) {
                    vm.addVideos(uris, replace = true)
                }
            }
        }
    }

    private fun shareResult(item: MediaItem) {
        val uri = item.outputUri ?: return
        val isPhoto = vm.ui.value.tab == MediaTab.PHOTO
        val share = Intent(Intent.ACTION_SEND).apply {
            type = if (isPhoto) "image/*" else "video/mp4"
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        startActivity(Intent.createChooser(share, "Share Upscaled Output"))
    }

    private fun openExternalUrl(url: String) {
        if (!url.startsWith("https://")) return
        runCatching {
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        }
    }

    private fun requestNotificationsIfNeeded() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
            if (!granted) {
                notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }
}
