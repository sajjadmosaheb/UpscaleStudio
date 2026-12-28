package com.upscalestudio.app.engine

import android.graphics.Bitmap
import java.nio.ByteBuffer

object NativeUpscaler {
    init {
        System.loadLibrary("realesrgan_jni")
    }

    fun interface ProgressCallback {
        fun onProgress(doneTiles: Int, totalTiles: Int)
    }

    @JvmStatic
    external fun nativeGetVulkanInfo(): String

    @JvmStatic
    external fun nativeCancel()

    @JvmStatic
    external fun nativeResetCancel()

    @JvmStatic
    external fun nativeUpscaleBitmap(
        paramPath: String,
        binPath: String,
        modelScale: Int,
        tileSize: Int,
        useVulkan: Boolean,
        inBitmap: Bitmap,
        outBitmap: Bitmap,
        progressCallback: ProgressCallback?,
    ): Int

    @JvmStatic
    external fun nativeEnhanceBitmap(
        inBitmap: Bitmap,
        outBitmap: Bitmap,
        smartMode: Boolean,
    ): Int

    @JvmStatic
    external fun nativeYuvToBitmap(
        yBuf: ByteBuffer,
        uBuf: ByteBuffer,
        vBuf: ByteBuffer,
        yRowStride: Int,
        uvRowStride: Int,
        uvPixelStride: Int,
        width: Int,
        height: Int,
        outBitmap: Bitmap,
    ): Int

    @JvmStatic
    external fun nativeBitmapToYuv420(
        inBitmap: Bitmap,
        outYuv: ByteArray,
        semiPlanar: Boolean,
    ): Int
}
