package com.upscalestudio.app.engine

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import androidx.exifinterface.media.ExifInterface
import com.upscalestudio.app.data.AiResourceProfile
import com.upscalestudio.app.data.CompareData
import com.upscalestudio.app.data.MediaItem
import com.upscalestudio.app.data.PhotoOutputFormat
import com.upscalestudio.app.data.ProcessingMode
import com.upscalestudio.app.data.ScaleFactor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream

data class PhotoUpscaleResult(
    val outputUri: Uri,
    val outputName: String,
    val width: Int,
    val height: Int,
    val sizeBytes: Long,
    val elapsedMs: Long,
    val fallbackUsed: Boolean = false,
)

class ImageUpscaler(
    private val context: Context,
    private val modelManager: ModelManager,
) {
    suspend fun probePhoto(uri: Uri): MediaItem? = withContext(Dispatchers.IO) {
        runCatching {
            val (name, size) = queryDisplayNameAndSize(uri)
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            context.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, bounds)
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return@withContext null

            val rotation = readExifRotation(uri)
            val (w, h) = if (rotation == 90 || rotation == 270) {
                bounds.outHeight to bounds.outWidth
            } else {
                bounds.outWidth to bounds.outHeight
            }
            val thumb = decodeThumbnail(uri, 420)
            val fmt = when {
                name.endsWith(".png", true) -> "PNG"
                name.endsWith(".webp", true) -> "WebP"
                name.endsWith(".heic", true) || name.endsWith(".heif", true) -> "HEIC"
                name.endsWith(".bmp", true) -> "BMP"
                else -> "JPG"
            }
            MediaItem(
                uri = uri,
                name = name,
                width = w,
                height = h,
                sizeBytes = size,
                formatLabel = fmt,
                thumbnail = thumb,
            )
        }.getOrNull()
    }

    suspend fun upscalePhoto(
        item: MediaItem,
        mode: ProcessingMode,
        scale: ScaleFactor,
        format: PhotoOutputFormat,
        modelId: String,
        resourceProfile: AiResourceProfile,
        onProgress: (Int) -> Unit,
    ): PhotoUpscaleResult = withContext(Dispatchers.Default) {
        val started = System.currentTimeMillis()
        NativeUpscaler.nativeResetCancel()
        onProgress(5)

        val rawBitmap = decodeFullArgb(item.uri)
            ?: error("Could not decode image: ${item.name}")
        val targetW = (rawBitmap.width * scale.factor).coerceAtMost(8192)
        val targetH = (rawBitmap.height * scale.factor).coerceAtMost(8192)

        var fallbackUsed = false
        var outBitmap: Bitmap? = null

        try {
            if (mode == ProcessingMode.AI) {
                val resolved = modelManager.resolve(modelId)
                if (resolved != null) {
                    val modelScale = resolved.spec.scale
                    val aiW = rawBitmap.width * modelScale
                    val aiH = rawBitmap.height * modelScale
                    val aiOut = Bitmap.createBitmap(aiW, aiH, Bitmap.Config.ARGB_8888)
                    val rc = NativeUpscaler.nativeUpscaleBitmap(
                        paramPath = resolved.paramFile.absolutePath,
                        binPath = resolved.binFile.absolutePath,
                        modelScale = modelScale,
                        tileSize = resourceProfile.tileSize,
                        useVulkan = true,
                        inBitmap = rawBitmap,
                        outBitmap = aiOut,
                        progressCallback = NativeUpscaler.ProgressCallback { done, total ->
                            val pct = 5 + ((done.toFloat() / total.coerceAtLeast(1)) * 85f).toInt()
                            onProgress(pct.coerceIn(5, 90))
                        },
                    )
                    if (rc == -2) {
                        aiOut.recycle()
                        throw CancelledException()
                    }
                    if (rc == 0) {
                        if (aiW == targetW && aiH == targetH) {
                            outBitmap = aiOut
                        } else {
                            val resized = Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888)
                            NativeUpscaler.nativeEnhanceBitmap(aiOut, resized, false)
                            aiOut.recycle()
                            outBitmap = resized
                        }
                    } else {
                        aiOut.recycle()
                        fallbackUsed = true
                    }
                } else {
                    fallbackUsed = true
                }
            }

            if (outBitmap == null) {
                onProgress(35)
                val enhanced = Bitmap.createBitmap(targetW, targetH, Bitmap.Config.ARGB_8888)
                val smart = (mode == ProcessingMode.SMART)
                val rc = NativeUpscaler.nativeEnhanceBitmap(rawBitmap, enhanced, smart)
                if (rc != 0) {
                    enhanced.recycle()
                    error("Image enhancement failed (code $rc)")
                }
                outBitmap = enhanced
                onProgress(88)
            }

            val stem = item.name.substringBeforeLast('.').ifBlank { "photo" }
            val outName = "${stem}_upscaled_${scale.factor}x_${System.currentTimeMillis() % 10000}.${format.ext}"
            val (savedUri, sizeBytes) = saveBitmapToGallery(outBitmap, outName, format)
            onProgress(100)

            PhotoUpscaleResult(
                outputUri = savedUri,
                outputName = outName,
                width = outBitmap.width,
                height = outBitmap.height,
                sizeBytes = sizeBytes,
                elapsedMs = (System.currentTimeMillis() - started).coerceAtLeast(1L),
                fallbackUsed = fallbackUsed,
            )
        } finally {
            rawBitmap.recycle()
            outBitmap?.recycle()
        }
    }

    suspend fun buildCompare(
        inputUri: Uri,
        outputUri: Uri,
        label: String,
    ): CompareData? = withContext(Dispatchers.IO) {
        runCatching {
            val after = decodePreviewMax(outputUri, 1440) ?: return@withContext null
            val rawBefore = decodePreviewMax(inputUri, 1440) ?: run {
                after.recycle()
                return@withContext null
            }
            val scaledBefore = if (rawBefore.width != after.width || rawBefore.height != after.height) {
                Bitmap.createScaledBitmap(rawBefore, after.width, after.height, true).also {
                    if (it !== rawBefore) rawBefore.recycle()
                }
            } else {
                rawBefore
            }
            CompareData(before = scaledBefore, after = after, label = label)
        }.getOrNull()
    }

    fun decodeFullArgb(uri: Uri): Bitmap? {
        val opts = BitmapFactory.Options().apply {
            inPreferredConfig = Bitmap.Config.ARGB_8888
            inMutable = false
        }
        val bmp = context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, opts)
        } ?: return null
        val rotated = applyExifRotation(bmp, readExifRotation(uri))
        return if (rotated.config == Bitmap.Config.ARGB_8888) {
            rotated
        } else {
            rotated.copy(Bitmap.Config.ARGB_8888, false).also { rotated.recycle() }
        }
    }

    private fun decodePreviewMax(uri: Uri, maxEdge: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, bounds)
        }
        val longest = maxOf(bounds.outWidth, bounds.outHeight)
        var sample = 1
        while (longest / sample > maxEdge * 2) sample *= 2
        val opts = BitmapFactory.Options().apply {
            inSampleSize = sample
            inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        val bmp = context.contentResolver.openInputStream(uri)?.use {
            BitmapFactory.decodeStream(it, null, opts)
        } ?: return null
        val rotated = applyExifRotation(bmp, readExifRotation(uri))
        val curLong = maxOf(rotated.width, rotated.height)
        if (curLong <= maxEdge) return rotated
        val ratio = maxEdge.toFloat() / curLong.toFloat()
        val nw = (rotated.width * ratio).toInt().coerceAtLeast(2)
        val nh = (rotated.height * ratio).toInt().coerceAtLeast(2)
        return Bitmap.createScaledBitmap(rotated, nw, nh, true).also {
            if (it !== rotated) rotated.recycle()
        }
    }

    private fun decodeThumbnail(uri: Uri, maxEdge: Int): Bitmap? = decodePreviewMax(uri, maxEdge)

    private fun readExifRotation(uri: Uri): Int {
        return runCatching {
            context.contentResolver.openInputStream(uri)?.use { stream ->
                val exif = ExifInterface(stream)
                when (exif.getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
                    ExifInterface.ORIENTATION_ROTATE_90 -> 90
                    ExifInterface.ORIENTATION_ROTATE_180 -> 180
                    ExifInterface.ORIENTATION_ROTATE_270 -> 270
                    else -> 0
                }
            } ?: 0
        }.getOrDefault(0)
    }

    private fun applyExifRotation(bmp: Bitmap, degrees: Int): Bitmap {
        if (degrees == 0) return bmp
        val m = Matrix().apply { postRotate(degrees.toFloat()) }
        val out = Bitmap.createBitmap(bmp, 0, 0, bmp.width, bmp.height, m, true)
        if (out !== bmp) bmp.recycle()
        return out
    }

    private fun saveBitmapToGallery(
        bitmap: Bitmap,
        fileName: String,
        format: PhotoOutputFormat,
    ): Pair<Uri, Long> {
        val compressFmt = when (format) {
            PhotoOutputFormat.PNG -> Bitmap.CompressFormat.PNG
            PhotoOutputFormat.JPG -> Bitmap.CompressFormat.JPEG
            PhotoOutputFormat.WEBP -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Bitmap.CompressFormat.WEBP_LOSSY
            } else {
                @Suppress("DEPRECATION")
                Bitmap.CompressFormat.WEBP
            }
        }
        val quality = when (format) {
            PhotoOutputFormat.PNG -> 100
            PhotoOutputFormat.JPG -> 95
            PhotoOutputFormat.WEBP -> 92
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, fileName)
                put(MediaStore.Images.Media.MIME_TYPE, format.mime)
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/UpscaleStudio")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                ?: error("Failed to create MediaStore image entry")
            var written = 0L
            resolver.openOutputStream(uri)?.use { out ->
                bitmap.compress(compressFmt, quality, out)
                out.flush()
            } ?: error("Failed to open output stream")
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            resolver.openAssetFileDescriptor(uri, "r")?.use { afd ->
                written = afd.length.coerceAtLeast(0L)
            }
            return uri to written
        } else {
            val dir = File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES),
                "UpscaleStudio",
            ).apply { mkdirs() }
            val file = File(dir, fileName)
            FileOutputStream(file).use { out ->
                bitmap.compress(compressFmt, quality, out)
                out.flush()
            }
            return Uri.fromFile(file) to file.length()
        }
    }

    private fun queryDisplayNameAndSize(uri: Uri): Pair<String, Long> {
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "image.jpg"
        var size = 0L
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                val nameIdx = c.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val sizeIdx = c.getColumnIndex(OpenableColumns.SIZE)
                if (nameIdx >= 0 && !c.isNull(nameIdx)) name = c.getString(nameIdx)
                if (sizeIdx >= 0 && !c.isNull(sizeIdx)) size = c.getLong(sizeIdx)
            }
        }
        return name to size
    }
}

class CancelledException : Exception("Cancelled by user")
