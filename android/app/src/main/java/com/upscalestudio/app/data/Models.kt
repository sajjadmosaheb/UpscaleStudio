package com.upscalestudio.app.data

import android.graphics.Bitmap
import android.net.Uri

enum class AppLanguage { FA, EN }

enum class MediaTab { PHOTO, VIDEO }

enum class ProcessingMode { FAST, SMART, AI }

enum class ScaleFactor(val factor: Int) { X2(2), X4(4) }

enum class PhotoOutputFormat(val ext: String, val mime: String, val label: String) {
    PNG("png", "image/png", "PNG"),
    JPG("jpg", "image/jpeg", "JPG"),
    WEBP("webp", "image/webp", "WebP"),
}

enum class VideoTargetRes(val shortSide: Int, val label: String, val sub: String) {
    HD1080(1080, "1080p", "Full HD"),
    QHD1440(1440, "1440p", "2K"),
    UHD4K(2160, "4K", "Ultra HD"),
}

enum class AiResourceProfile(val tileSize: Int) {
    AUTO(192),
    LIGHT(128),
    ECO(80),
}

enum class QueueItemStatus { QUEUED, RUNNING, DONE, ERROR, CANCELLED }

data class MediaItem(
    val uri: Uri,
    val name: String,
    val width: Int,
    val height: Int,
    val sizeBytes: Long,
    val durationMs: Long = 0L,
    val formatLabel: String = "",
    val thumbnail: Bitmap? = null,
    val status: QueueItemStatus = QueueItemStatus.QUEUED,
    val outputUri: Uri? = null,
    val outputName: String? = null,
    val outputWidth: Int = 0,
    val outputHeight: Int = 0,
    val outputSizeBytes: Long = 0L,
    val elapsedMs: Long = 0L,
    val errorMessage: String? = null,
)

data class AiModelSpec(
    val id: String,
    val name: String,
    val scale: Int,
    val sizeLabel: String,
    val gpuHintFa: String,
    val gpuHintEn: String,
    val descFa: String,
    val descEn: String,
    val builtin: Boolean = false,
    val binUrl: String = "",
    val paramUrl: String = "",
)

data class JobProgress(
    val percent: Int = 0,
    val stageText: String = "",
    val detailText: String = "",
    val currentIndex: Int = 0,
    val totalCount: Int = 1,
)

data class CompareData(
    val before: Bitmap,
    val after: Bitmap,
    val label: String,
)
