package com.upscalestudio.app.ui

import android.app.Application
import android.net.Uri
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.upscalestudio.app.BuildConfig
import com.upscalestudio.app.data.AiResourceProfile
import com.upscalestudio.app.data.AppLanguage
import com.upscalestudio.app.data.CompareData
import com.upscalestudio.app.data.JobProgress
import com.upscalestudio.app.data.MediaItem
import com.upscalestudio.app.data.MediaTab
import com.upscalestudio.app.data.PhotoOutputFormat
import com.upscalestudio.app.data.ProcessingMode
import com.upscalestudio.app.data.QueueItemStatus
import com.upscalestudio.app.data.ScaleFactor
import com.upscalestudio.app.data.Strings
import com.upscalestudio.app.data.VideoTargetRes
import com.upscalestudio.app.engine.CancelledException
import com.upscalestudio.app.engine.ImageUpscaler
import com.upscalestudio.app.engine.ModelManager
import com.upscalestudio.app.engine.NativeUpscaler
import com.upscalestudio.app.engine.UpdateChecker
import com.upscalestudio.app.engine.UpdateInfo
import com.upscalestudio.app.engine.VideoUpscaler
import com.upscalestudio.app.service.UpscaleForegroundService
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class UiState(
    val language: AppLanguage = AppLanguage.FA,
    val tab: MediaTab = MediaTab.PHOTO,
    val mode: ProcessingMode = ProcessingMode.AI,
    val scale: ScaleFactor = ScaleFactor.X2,
    val photoFormat: PhotoOutputFormat = PhotoOutputFormat.PNG,
    val videoTargetRes: VideoTargetRes = VideoTargetRes.HD1080,
    val resourceProfile: AiResourceProfile = AiResourceProfile.AUTO,
    val selectedModelId: String = ModelManager.DEFAULT_MODEL_ID,
    val installedModelIds: Set<String> = setOf(ModelManager.DEFAULT_MODEL_ID),
    val downloadingModelIds: Set<String> = emptySet(),
    val showModelGuide: Boolean = false,
    val vulkanGpuName: String = "",
    val photoQueue: List<MediaItem> = emptyList(),
    val videoQueue: List<MediaItem> = emptyList(),
    val isBusy: Boolean = false,
    val progress: JobProgress = JobProgress(),
    val lastDoneItem: MediaItem? = null,
    val lastError: String? = null,
    val bannerMessage: String? = null,
    val compareData: CompareData? = null,
    val compareLoading: Boolean = false,
    val showUpdateDialog: Boolean = false,
    val updateChecking: Boolean = false,
    val updateInfo: UpdateInfo? = null,
    val updateError: String? = null,
) {
    val activeQueue: List<MediaItem>
        get() = if (tab == MediaTab.PHOTO) photoQueue else videoQueue
}

class MainViewModel(application: Application) : AndroidViewModel(application) {
    private val modelManager = ModelManager(application)
    private val imageUpscaler = ImageUpscaler(application, modelManager)
    private val videoUpscaler = VideoUpscaler(application, modelManager)

    private val _ui = MutableStateFlow(UiState())
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private var activeJob: Job? = null

    init {
        UpscaleForegroundService.onCancelRequested = { cancelProcessing() }
        viewModelScope.launch(Dispatchers.IO) {
            val gpu = runCatching { NativeUpscaler.nativeGetVulkanInfo() }.getOrDefault("")
            val installed = modelManager.installedModelIds()
            _ui.update {
                it.copy(
                    vulkanGpuName = gpu,
                    installedModelIds = installed,
                )
            }
        }
    }

    fun setLanguage(lang: AppLanguage) {
        _ui.update { it.copy(language = lang) }
    }

    fun setTab(tab: MediaTab) {
        if (_ui.value.isBusy) return
        _ui.update {
            it.copy(
                tab = tab,
                lastError = null,
                bannerMessage = null,
                lastDoneItem = (if (tab == MediaTab.PHOTO) it.photoQueue else it.videoQueue)
                    .lastOrNull { item -> item.status == QueueItemStatus.DONE },
            )
        }
    }

    fun setMode(mode: ProcessingMode) {
        if (_ui.value.isBusy) return
        _ui.update { it.copy(mode = mode) }
    }

    fun setScale(scale: ScaleFactor) {
        if (_ui.value.isBusy) return
        _ui.update { it.copy(scale = scale) }
    }

    fun setPhotoFormat(fmt: PhotoOutputFormat) {
        if (_ui.value.isBusy) return
        _ui.update { it.copy(photoFormat = fmt) }
    }

    fun setVideoTargetRes(res: VideoTargetRes) {
        if (_ui.value.isBusy) return
        _ui.update { it.copy(videoTargetRes = res) }
    }

    fun setResourceProfile(profile: AiResourceProfile) {
        if (_ui.value.isBusy) return
        _ui.update { it.copy(resourceProfile = profile) }
    }

    fun selectModel(modelId: String) {
        if (_ui.value.isBusy) return
        if (_ui.value.installedModelIds.contains(modelId)) {
            _ui.update { it.copy(selectedModelId = modelId) }
        }
    }

    fun toggleModelGuide(open: Boolean) {
        _ui.update { it.copy(showModelGuide = open) }
    }

    fun downloadModel(modelId: String) {
        if (_ui.value.downloadingModelIds.contains(modelId)) return
        _ui.update { it.copy(downloadingModelIds = it.downloadingModelIds + modelId) }
        viewModelScope.launch {
            val res = modelManager.downloadModel(modelId)
            val installed = modelManager.installedModelIds()
            _ui.update { s ->
                s.copy(
                    downloadingModelIds = s.downloadingModelIds - modelId,
                    installedModelIds = installed,
                    selectedModelId = if (res.isSuccess) modelId else s.selectedModelId,
                    bannerMessage = if (res.isFailure) {
                        res.exceptionOrNull()?.message ?: "Download failed"
                    } else null,
                )
            }
        }
    }

    fun addPhotos(uris: List<Uri>, replace: Boolean = false) {
        if (_ui.value.isBusy || uris.isEmpty()) return
        viewModelScope.launch {
            val probed = uris.mapNotNull { imageUpscaler.probePhoto(it) }
            if (probed.isEmpty()) return@launch
            _ui.update { s ->
                val existing = if (replace) emptyList() else s.photoQueue
                val merged = existing + probed.filter { p -> existing.none { it.uri == p.uri } }
                s.copy(
                    tab = MediaTab.PHOTO,
                    photoQueue = merged,
                    lastDoneItem = null,
                    lastError = null,
                    bannerMessage = null,
                )
            }
        }
    }

    fun addVideos(uris: List<Uri>, replace: Boolean = false) {
        if (_ui.value.isBusy || uris.isEmpty()) return
        viewModelScope.launch {
            val probed = uris.mapNotNull { videoUpscaler.probeVideo(it) }
            if (probed.isEmpty()) return@launch
            _ui.update { s ->
                val existing = if (replace) emptyList() else s.videoQueue
                val merged = existing + probed.filter { p -> existing.none { it.uri == p.uri } }
                s.copy(
                    tab = MediaTab.VIDEO,
                    videoQueue = merged,
                    lastDoneItem = null,
                    lastError = null,
                    bannerMessage = null,
                )
            }
        }
    }

    fun removeQueueItem(index: Int) {
        if (_ui.value.isBusy) return
        _ui.update { s ->
            if (s.tab == MediaTab.PHOTO) {
                val next = s.photoQueue.toMutableList().apply { if (index in indices) removeAt(index) }
                s.copy(photoQueue = next, lastDoneItem = next.lastOrNull { it.status == QueueItemStatus.DONE })
            } else {
                val next = s.videoQueue.toMutableList().apply { if (index in indices) removeAt(index) }
                s.copy(videoQueue = next, lastDoneItem = next.lastOrNull { it.status == QueueItemStatus.DONE })
            }
        }
    }

    fun clearActiveQueue() {
        if (_ui.value.isBusy) return
        _ui.update { s ->
            if (s.tab == MediaTab.PHOTO) {
                s.copy(photoQueue = emptyList(), lastDoneItem = null, lastError = null, bannerMessage = null)
            } else {
                s.copy(videoQueue = emptyList(), lastDoneItem = null, lastError = null, bannerMessage = null)
            }
        }
    }

    fun startProcessing() {
        val snap = _ui.value
        if (snap.isBusy || snap.activeQueue.isEmpty()) return
        val app = getApplication<Application>()

        activeJob = viewModelScope.launch {
            _ui.update {
                it.copy(
                    isBusy = true,
                    lastError = null,
                    bannerMessage = null,
                    progress = JobProgress(0, Strings.statusLabel(it.language, QueueItemStatus.RUNNING), "", 0, it.activeQueue.size),
                )
            }

            val isPhoto = snap.tab == MediaTab.PHOTO
            val total = snap.activeQueue.size
            var latestDone: MediaItem? = null

            try {
                for (i in 0 until total) {
                    val curItem = _ui.value.activeQueue.getOrNull(i) ?: continue
                    updateItem(isPhoto, i) { it.copy(status = QueueItemStatus.RUNNING, errorMessage = null) }

                    val title = if (isPhoto) "UpscaleStudio Photo" else "UpscaleStudio Video"
                    UpscaleForegroundService.updateProgress(app, title, curItem.name, 1)

                    if (isPhoto) {
                        val res = imageUpscaler.upscalePhoto(
                            item = curItem,
                            mode = snap.mode,
                            scale = snap.scale,
                            format = snap.photoFormat,
                            modelId = snap.selectedModelId,
                            resourceProfile = snap.resourceProfile,
                            onProgress = { pct ->
                                val overall = ((i * 100 + pct) / total).coerceIn(0, 100)
                                _ui.update {
                                    it.copy(
                                        progress = JobProgress(
                                            percent = overall,
                                            stageText = curItem.name,
                                            detailText = "${Strings.fmtNum(it.language, pct)}%",
                                            currentIndex = i,
                                            totalCount = total,
                                        ),
                                    )
                                }
                                UpscaleForegroundService.updateProgress(app, title, curItem.name, overall)
                            },
                        )
                        val doneItem = curItem.copy(
                            status = QueueItemStatus.DONE,
                            outputUri = res.outputUri,
                            outputName = res.outputName,
                            outputWidth = res.width,
                            outputHeight = res.height,
                            outputSizeBytes = res.sizeBytes,
                            elapsedMs = res.elapsedMs,
                        )
                        latestDone = doneItem
                        updateItem(true, i) { doneItem }
                        if (res.fallbackUsed) {
                            _ui.update { it.copy(bannerMessage = "AI unavailable on this device — used Fast Filter fallback.") }
                        }
                    } else {
                        val res = videoUpscaler.upscaleVideo(
                            item = curItem,
                            mode = snap.mode,
                            targetRes = snap.videoTargetRes,
                            modelId = snap.selectedModelId,
                            resourceProfile = snap.resourceProfile,
                            onProgress = { pct, fDone, fEst ->
                                val overall = ((i * 100 + pct) / total).coerceIn(0, 100)
                                _ui.update {
                                    it.copy(
                                        progress = JobProgress(
                                            percent = overall,
                                            stageText = curItem.name,
                                            detailText = "${Strings.fmtNum(it.language, fDone)} / ${Strings.fmtNum(it.language, fEst)}",
                                            currentIndex = i,
                                            totalCount = total,
                                        ),
                                    )
                                }
                                UpscaleForegroundService.updateProgress(app, title, curItem.name, overall)
                            },
                        )
                        val doneItem = curItem.copy(
                            status = QueueItemStatus.DONE,
                            outputUri = res.outputUri,
                            outputName = res.outputName,
                            outputWidth = res.width,
                            outputHeight = res.height,
                            outputSizeBytes = res.sizeBytes,
                            elapsedMs = res.elapsedMs,
                        )
                        latestDone = doneItem
                        updateItem(false, i) { doneItem }
                    }
                }
                _ui.update { it.copy(isBusy = false, lastDoneItem = latestDone) }
            } catch (_: CancelledException) {
                markRunningAs(isPhoto, QueueItemStatus.CANCELLED)
                _ui.update { it.copy(isBusy = false) }
            } catch (e: Exception) {
                markRunningAs(isPhoto, QueueItemStatus.ERROR, e.message)
                _ui.update { it.copy(isBusy = false, lastError = e.message ?: "Processing failed") }
            } finally {
                UpscaleForegroundService.stop(app)
            }
        }
    }

    fun cancelProcessing() {
        NativeUpscaler.nativeCancel()
        videoUpscaler.cancel()
        activeJob?.cancel()
        UpscaleForegroundService.stop(getApplication())
        _ui.update { it.copy(isBusy = false) }
    }

    fun openCompare(item: MediaItem) {
        val outUri = item.outputUri ?: return
        _ui.update { it.copy(compareLoading = true) }
        viewModelScope.launch {
            val isPhoto = _ui.value.tab == MediaTab.PHOTO
            val label = item.outputName ?: item.name
            val data = if (isPhoto) {
                imageUpscaler.buildCompare(item.uri, outUri, label)
            } else {
                videoUpscaler.buildCompare(item.uri, outUri, item.durationMs, label)
            }
            _ui.update { it.copy(compareLoading = false, compareData = data) }
        }
    }

    fun closeCompare() {
        _ui.value.compareData?.let {
            it.before.recycle()
            it.after.recycle()
        }
        _ui.update { it.copy(compareData = null, compareLoading = false) }
    }

    fun checkForUpdates() {
        if (_ui.value.updateChecking) return
        _ui.update { it.copy(showUpdateDialog = true, updateChecking = true, updateInfo = null, updateError = null) }
        viewModelScope.launch {
            val res = UpdateChecker.checkLatestRelease(BuildConfig.VERSION_NAME)
            res.onSuccess { info ->
                _ui.update { it.copy(updateChecking = false, updateInfo = info, updateError = null) }
            }.onFailure { err ->
                _ui.update { it.copy(updateChecking = false, updateError = err.message ?: "Network error") }
            }
        }
    }

    fun dismissUpdateDialog() {
        _ui.update { it.copy(showUpdateDialog = false) }
    }

    private fun updateItem(isPhoto: Boolean, index: Int, transform: (MediaItem) -> MediaItem) {
        _ui.update { s ->
            val src = if (isPhoto) s.photoQueue else s.videoQueue
            if (index !in src.indices) return@update s
            val updated = src.toMutableList().apply { this[index] = transform(this[index]) }
            if (isPhoto) s.copy(photoQueue = updated) else s.copy(videoQueue = updated)
        }
    }

    private fun markRunningAs(isPhoto: Boolean, status: QueueItemStatus, err: String? = null) {
        _ui.update { s ->
            val src = if (isPhoto) s.photoQueue else s.videoQueue
            val updated = src.map { item ->
                if (item.status == QueueItemStatus.RUNNING) item.copy(status = status, errorMessage = err) else item
            }
            if (isPhoto) s.copy(photoQueue = updated) else s.copy(videoQueue = updated)
        }
    }

    override fun onCleared() {
        super.onCleared()
        UpscaleForegroundService.onCancelRequested = null
    }
}
