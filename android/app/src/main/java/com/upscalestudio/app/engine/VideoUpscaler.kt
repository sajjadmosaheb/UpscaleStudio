package com.upscalestudio.app.engine

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Matrix
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.media.MediaMuxer
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import com.upscalestudio.app.data.AiResourceProfile
import com.upscalestudio.app.data.CompareData
import com.upscalestudio.app.data.MediaItem
import com.upscalestudio.app.data.ProcessingMode
import com.upscalestudio.app.data.VideoTargetRes
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean

data class VideoUpscaleResult(
    val outputUri: Uri,
    val outputName: String,
    val width: Int,
    val height: Int,
    val sizeBytes: Long,
    val elapsedMs: Long,
    val framesProcessed: Int,
    val fallbackUsed: Boolean = false,
)

class VideoUpscaler(
    private val context: Context,
    private val modelManager: ModelManager,
) {
    private val cancelled = AtomicBoolean(false)

    fun cancel() {
        cancelled.set(true)
        NativeUpscaler.nativeCancel()
    }

    suspend fun probeVideo(uri: Uri): MediaItem? = withContext(Dispatchers.IO) {
        runCatching {
            val (name, size) = queryDisplayNameAndSize(uri)
            val mmr = MediaMetadataRetriever()
            try {
                mmr.setDataSource(context, uri)
                val rawW = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: 0
                val rawH = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: 0
                val rot = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0
                val dur = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
                if (rawW <= 0 || rawH <= 0) return@withContext null
                val (w, h) = if (rot == 90 || rot == 270) rawH to rawW else rawW to rawH
                val thumb = mmr.getFrameAtTime((dur * 250L).coerceAtMost(5_000_000L), MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                MediaItem(
                    uri = uri,
                    name = name,
                    width = w,
                    height = h,
                    sizeBytes = size,
                    durationMs = dur,
                    formatLabel = "MP4",
                    thumbnail = thumb,
                )
            } finally {
                mmr.release()
            }
        }.getOrNull()
    }

    suspend fun upscaleVideo(
        item: MediaItem,
        mode: ProcessingMode,
        targetRes: VideoTargetRes,
        modelId: String,
        resourceProfile: AiResourceProfile,
        onProgress: (percent: Int, frameDone: Int, frameEst: Int) -> Unit,
    ): VideoUpscaleResult = withContext(Dispatchers.Default) {
        val started = System.currentTimeMillis()
        cancelled.set(false)
        NativeUpscaler.nativeResetCancel()

        val extractor = MediaExtractor()
        val audioExtractor = MediaExtractor()
        val tempFile = File(context.cacheDir, "ups_vid_${System.currentTimeMillis()}.mp4")
        var decoder: MediaCodec? = null
        var encoder: MediaCodec? = null
        var muxer: MediaMuxer? = null

        try {
            extractor.setDataSource(context, item.uri, null)
            audioExtractor.setDataSource(context, item.uri, null)

            var videoTrack = -1
            var audioTrack = -1
            var inVideoFormat: MediaFormat? = null
            var inAudioFormat: MediaFormat? = null

            for (i in 0 until extractor.trackCount) {
                val fmt = extractor.getTrackFormat(i)
                val mime = fmt.getString(MediaFormat.KEY_MIME) ?: continue
                if (mime.startsWith("video/") && videoTrack < 0) {
                    videoTrack = i
                    inVideoFormat = fmt
                } else if (mime.startsWith("audio/") && audioTrack < 0) {
                    audioTrack = i
                    inAudioFormat = fmt
                }
            }
            if (videoTrack < 0 || inVideoFormat == null) error("No video track found")
            extractor.selectTrack(videoTrack)

            val rawW = inVideoFormat.getInteger(MediaFormat.KEY_WIDTH)
            val rawH = inVideoFormat.getInteger(MediaFormat.KEY_HEIGHT)
            val rotation = if (inVideoFormat.containsKey(MediaFormat.KEY_ROTATION)) {
                inVideoFormat.getInteger(MediaFormat.KEY_ROTATION)
            } else 0
            val fps = if (inVideoFormat.containsKey(MediaFormat.KEY_FRAME_RATE)) {
                inVideoFormat.getInteger(MediaFormat.KEY_FRAME_RATE).coerceIn(10, 60)
            } else 30
            val durationUs = if (inVideoFormat.containsKey(MediaFormat.KEY_DURATION)) {
                inVideoFormat.getLong(MediaFormat.KEY_DURATION)
            } else {
                item.durationMs * 1000L
            }
            val estFrames = ((durationUs / 1_000_000.0) * fps).toInt().coerceAtLeast(1)

            val (dispW, dispH) = if (rotation == 90 || rotation == 270) rawH to rawW else rawW to rawH
            val (outW, outH) = computeOutputDims(dispW, dispH, targetRes.shortSide)

            // Pick hardware-preferred AVC encoder & supported YUV color format
            val (encCodecName, colorFormat, semiPlanar) = pickAvcEncoder()
            val outFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, outW, outH).apply {
                setInteger(MediaFormat.KEY_COLOR_FORMAT, colorFormat)
                val bitrate = when (targetRes) {
                    VideoTargetRes.HD1080 -> 10_000_000
                    VideoTargetRes.QHD1440 -> 18_000_000
                    VideoTargetRes.UHD4K -> 30_000_000
                }
                setInteger(MediaFormat.KEY_BIT_RATE, bitrate)
                setInteger(MediaFormat.KEY_FRAME_RATE, fps)
                setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
            }

            encoder = if (encCodecName != null) {
                MediaCodec.createByCodecName(encCodecName)
            } else {
                MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
            }
            encoder.configure(outFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            encoder.start()

            // Configure decoder for flexible YUV420 output images
            val mime = inVideoFormat.getString(MediaFormat.KEY_MIME)!!
            inVideoFormat.setInteger(
                MediaFormat.KEY_COLOR_FORMAT,
                MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible,
            )
            decoder = MediaCodec.createDecoderByType(mime)
            decoder.configure(inVideoFormat, null, null, 0)
            decoder.start()

            muxer = MediaMuxer(tempFile.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
            var muxerVideoTrack = -1
            var muxerAudioTrack = -1
            var muxerStarted = false

            val resolvedModel = if (mode == ProcessingMode.AI) modelManager.resolve(modelId) else null
            var fallbackUsed = (mode == ProcessingMode.AI && resolvedModel == null)

            val decBufInfo = MediaCodec.BufferInfo()
            val encBufInfo = MediaCodec.BufferInfo()
            var inputDone = false
            var decoderDone = false
            var framesDone = 0

            val yuvOutBytes = ByteArray(outW * outH * 3 / 2)
            val decodedBmp = Bitmap.createBitmap(rawW, rawH, Bitmap.Config.ARGB_8888)
            val outBmp = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
            var aiScratch: Bitmap? = null

            fun drainEncoder(endOfStream: Boolean) {
                if (endOfStream) {
                    encoder!!.signalEndOfInputStream()
                }
                while (true) {
                    val outIdx = encoder!!.dequeueOutputBuffer(encBufInfo, if (endOfStream) 10_000L else 0L)
                    when {
                        outIdx == MediaCodec.INFO_TRY_AGAIN_LATER -> {
                            if (!endOfStream) break
                        }
                        outIdx == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                            if (!muxerStarted) {
                                val m = muxer!!
                                muxerVideoTrack = m.addTrack(encoder.outputFormat)
                                if (audioTrack >= 0 && inAudioFormat != null) {
                                    muxerAudioTrack = runCatching { m.addTrack(inAudioFormat) }.getOrDefault(-1)
                                }
                                m.start()
                                muxerStarted = true
                            }
                        }
                        outIdx >= 0 -> {
                            val encoded = encoder.getOutputBuffer(outIdx)
                            if (encoded != null && encBufInfo.size > 0 && muxerStarted && (encBufInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) {
                                encoded.position(encBufInfo.offset)
                                encoded.limit(encBufInfo.offset + encBufInfo.size)
                                muxer!!.writeSampleData(muxerVideoTrack, encoded, encBufInfo)
                            }
                            encoder.releaseOutputBuffer(outIdx, false)
                            if ((encBufInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0) {
                                break
                            }
                        }
                    }
                }
            }

            try {
                while (!decoderDone) {
                    if (cancelled.get()) throw CancelledException()

                    if (!inputDone) {
                        val inIdx = decoder.dequeueInputBuffer(10_000L)
                        if (inIdx >= 0) {
                            val inBuf = decoder.getInputBuffer(inIdx)!!
                            val sampleSize = extractor.readSampleData(inBuf, 0)
                            if (sampleSize < 0) {
                                decoder.queueInputBuffer(inIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                                inputDone = true
                            } else {
                                val pts = extractor.sampleTime
                                decoder.queueInputBuffer(inIdx, 0, sampleSize, pts, 0)
                                extractor.advance()
                            }
                        }
                    }

                    val outIdx = decoder.dequeueOutputBuffer(decBufInfo, 10_000L)
                    if (outIdx >= 0) {
                        val isEos = (decBufInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0
                        if (decBufInfo.size > 0) {
                            val image = decoder.getOutputImage(outIdx)
                            if (image != null) {
                                val planes = image.planes
                                NativeUpscaler.nativeYuvToBitmap(
                                    planes[0].buffer,
                                    planes[1].buffer,
                                    planes[2].buffer,
                                    planes[0].rowStride,
                                    planes[1].rowStride,
                                    planes[1].pixelStride,
                                    rawW,
                                    rawH,
                                    decodedBmp,
                                )
                                image.close()

                                val oriented = if (rotation != 0) {
                                    val m = Matrix().apply { postRotate(rotation.toFloat()) }
                                    Bitmap.createBitmap(decodedBmp, 0, 0, rawW, rawH, m, false)
                                } else decodedBmp

                                var aiOk = false
                                if (mode == ProcessingMode.AI && !fallbackUsed && resolvedModel != null) {
                                    val ms = resolvedModel.spec.scale
                                    val aw = oriented.width * ms
                                    val ah = oriented.height * ms
                                    if (aiScratch == null || aiScratch!!.width != aw || aiScratch!!.height != ah) {
                                        aiScratch?.recycle()
                                        aiScratch = Bitmap.createBitmap(aw, ah, Bitmap.Config.ARGB_8888)
                                    }
                                    val rc = NativeUpscaler.nativeUpscaleBitmap(
                                        paramPath = resolvedModel.paramFile.absolutePath,
                                        binPath = resolvedModel.binFile.absolutePath,
                                        modelScale = ms,
                                        tileSize = resourceProfile.tileSize,
                                        useVulkan = true,
                                        inBitmap = oriented,
                                        outBitmap = aiScratch!!,
                                        progressCallback = null,
                                    )
                                    if (rc == -2) {
                                        if (oriented !== decodedBmp) oriented.recycle()
                                        throw CancelledException()
                                    }
                                    if (rc == 0) {
                                        NativeUpscaler.nativeEnhanceBitmap(aiScratch!!, outBmp, false)
                                        aiOk = true
                                    } else {
                                        fallbackUsed = true
                                    }
                                }
                                if (!aiOk) {
                                    NativeUpscaler.nativeEnhanceBitmap(oriented, outBmp, mode == ProcessingMode.SMART)
                                }
                                if (oriented !== decodedBmp) oriented.recycle()

                                // Convert upscaled ARGB frame -> YUV420 and push to hardware H.264 encoder
                                NativeUpscaler.nativeBitmapToYuv420(outBmp, yuvOutBytes, semiPlanar)
                                val encInIdx = encoder.dequeueInputBuffer(20_000L)
                                if (encInIdx >= 0) {
                                    val encBuf = encoder.getInputBuffer(encInIdx)!!
                                    encBuf.clear()
                                    val putLen = yuvOutBytes.size.coerceAtMost(encBuf.remaining())
                                    encBuf.put(yuvOutBytes, 0, putLen)
                                    encoder.queueInputBuffer(encInIdx, 0, putLen, decBufInfo.presentationTimeUs, 0)
                                }
                                drainEncoder(false)

                                framesDone += 1
                                val pct = if (durationUs > 0) {
                                    ((decBufInfo.presentationTimeUs.toDouble() / durationUs.toDouble()) * 92.0)
                                        .toInt().coerceIn(2, 92)
                                } else {
                                    ((framesDone.toDouble() / estFrames.toDouble()) * 92.0).toInt().coerceIn(2, 92)
                                }
                                onProgress(pct, framesDone, estFrames)
                            }
                        }
                        decoder.releaseOutputBuffer(outIdx, false)
                        if (isEos) decoderDone = true
                    }
                }

                // Signal EOS to video encoder & flush
                val eosInIdx = encoder.dequeueInputBuffer(20_000L)
                if (eosInIdx >= 0) {
                    encoder.queueInputBuffer(eosInIdx, 0, 0, 0L, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                }
                drainEncoder(true)

                // Copy original audio track samples untouched
                if (muxerStarted && muxerAudioTrack >= 0 && audioTrack >= 0) {
                    audioExtractor.selectTrack(audioTrack)
                    val audioBuf = ByteBuffer.allocate(256 * 1024)
                    val audioInfo = MediaCodec.BufferInfo()
                    while (true) {
                        val sz = audioExtractor.readSampleData(audioBuf, 0)
                        if (sz < 0) break
                        audioInfo.offset = 0
                        audioInfo.size = sz
                        audioInfo.presentationTimeUs = audioExtractor.sampleTime
                        audioInfo.flags = audioExtractor.sampleFlags
                        muxer.writeSampleData(muxerAudioTrack, audioBuf, audioInfo)
                        audioExtractor.advance()
                    }
                }
            } finally {
                decodedBmp.recycle()
                outBmp.recycle()
                aiScratch?.recycle()
            }

            if (muxerStarted) {
                muxer.stop()
            }
            muxer.release()
            muxer = null

            onProgress(96, framesDone, estFrames)
            val stem = item.name.substringBeforeLast('.').ifBlank { "video" }
            val outName = "${stem}_enhanced_${targetRes.shortSide}p_${System.currentTimeMillis() % 10000}.mp4"
            val (savedUri, sizeBytes) = saveVideoToGallery(tempFile, outName)
            onProgress(100, framesDone, estFrames)

            VideoUpscaleResult(
                outputUri = savedUri,
                outputName = outName,
                width = outW,
                height = outH,
                sizeBytes = sizeBytes,
                elapsedMs = (System.currentTimeMillis() - started).coerceAtLeast(1L),
                framesProcessed = framesDone,
                fallbackUsed = fallbackUsed,
            )
        } finally {
            runCatching { decoder?.stop(); decoder?.release() }
            runCatching { encoder?.stop(); encoder?.release() }
            runCatching { muxer?.release() }
            runCatching { extractor.release() }
            runCatching { audioExtractor.release() }
            tempFile.delete()
        }
    }

    suspend fun buildCompare(
        inputUri: Uri,
        outputUri: Uri,
        durationMs: Long,
        label: String,
    ): CompareData? = withContext(Dispatchers.IO) {
        runCatching {
            val sampleUs = ((durationMs * 250L).coerceAtLeast(200_000L)).coerceAtMost(5_000_000L)
            val mmrIn = MediaMetadataRetriever()
            val mmrOut = MediaMetadataRetriever()
            try {
                mmrIn.setDataSource(context, inputUri)
                mmrOut.setDataSource(context, outputUri)
                val after = mmrOut.getFrameAtTime(sampleUs, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    ?: mmrOut.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    ?: return@withContext null
                val rawBefore = mmrIn.getFrameAtTime(sampleUs, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    ?: mmrIn.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                    ?: run { after.recycle(); return@withContext null }
                val before = Bitmap.createScaledBitmap(rawBefore, after.width, after.height, true).also {
                    if (it !== rawBefore) rawBefore.recycle()
                }
                CompareData(before = before, after = after, label = label)
            } finally {
                mmrIn.release()
                mmrOut.release()
            }
        }.getOrNull()
    }

    private fun computeOutputDims(w: Int, h: Int, targetShort: Int): Pair<Int, Int> {
        fun even(v: Double) = ((v / 2.0).toInt() * 2).coerceAtLeast(2)
        return if (w < h) {
            val ow = even(targetShort.toDouble())
            val oh = even(ow.toDouble() * h.toDouble() / w.toDouble())
            ow to oh
        } else {
            val oh = even(targetShort.toDouble())
            val ow = even(oh.toDouble() * w.toDouble() / h.toDouble())
            ow to oh
        }
    }

    private fun pickAvcEncoder(): Triple<String?, Int, Boolean> {
        val list = MediaCodecList(MediaCodecList.REGULAR_CODECS)
        for (info in list.codecInfos) {
            if (!info.isEncoder) continue
            if (!info.supportedTypes.any { it.equals(MediaFormat.MIMETYPE_VIDEO_AVC, ignoreCase = true) }) continue
            val caps = info.getCapabilitiesForType(MediaFormat.MIMETYPE_VIDEO_AVC)
            val fmts = caps.colorFormats
            if (fmts.contains(MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar)) {
                return Triple(info.name, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar, true)
            }
            if (fmts.contains(MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar)) {
                return Triple(info.name, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar, false)
            }
        }
        return Triple(null, MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Flexible, true)
    }

    private fun saveVideoToGallery(srcFile: File, fileName: String): Pair<Uri, Long> {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Video.Media.DISPLAY_NAME, fileName)
                put(MediaStore.Video.Media.MIME_TYPE, "video/mp4")
                put(MediaStore.Video.Media.RELATIVE_PATH, "${Environment.DIRECTORY_MOVIES}/UpscaleStudio")
                put(MediaStore.Video.Media.IS_PENDING, 1)
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, values)
                ?: error("Failed to create MediaStore video entry")
            resolver.openOutputStream(uri)?.use { out ->
                srcFile.inputStream().use { input -> input.copyTo(out, 64 * 1024) }
            }
            values.clear()
            values.put(MediaStore.Video.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            return uri to srcFile.length()
        } else {
            val dir = File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_MOVIES),
                "UpscaleStudio",
            ).apply { mkdirs() }
            val dst = File(dir, fileName)
            srcFile.copyTo(dst, overwrite = true)
            return Uri.fromFile(dst) to dst.length()
        }
    }

    private fun queryDisplayNameAndSize(uri: Uri): Pair<String, Long> {
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "video.mp4"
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
