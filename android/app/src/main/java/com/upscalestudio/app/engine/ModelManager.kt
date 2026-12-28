package com.upscalestudio.app.engine

import android.content.Context
import com.upscalestudio.app.data.AiModelSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

data class ResolvedModel(
    val spec: AiModelSpec,
    val paramFile: File,
    val binFile: File,
)

class ModelManager(private val context: Context) {
    private val modelsDir: File = File(context.filesDir, "models").apply { mkdirs() }

    companion object {
        const val DEFAULT_MODEL_ID = "realesr-animevideov3-x2"

        val CURATED_MODELS: List<AiModelSpec> = listOf(
            AiModelSpec(
                id = DEFAULT_MODEL_ID,
                name = "Real-ESRGAN Fast (×2)",
                scale = 2,
                sizeLabel = "~1.3 MB",
                gpuHintFa = "همه گوشی‌ها (Vulkan / CPU)",
                gpuHintEn = "All phones (Vulkan / CPU)",
                descFa = "مدل داخلی پیش‌فرض؛ فوق‌العاده سریع و سبک برای عکس و ویدیوی کوتاه.",
                descEn = "Built-in default; ultra-fast and lightweight for photos & short clips.",
                builtin = true,
            ),
            AiModelSpec(
                id = "upscayl-lite-4x",
                name = "Upscayl Lite (×4)",
                scale = 4,
                sizeLabel = "~2.4 MB",
                gpuHintFa = "میان‌رده و پرچم‌دار",
                gpuHintEn = "Mid-range & Flagship",
                descFa = "بهترین ارتقای سبک ۴× برای عکس‌های روزمره با مصرف کم رم.",
                descEn = "Best lightweight 4× upgrade for everyday photos with low RAM usage.",
                binUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.bin",
                paramUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.param",
            ),
            AiModelSpec(
                id = "digital-art-4x",
                name = "Digital Art / Anime (×4)",
                scale = 4,
                sizeLabel = "~8.9 MB",
                gpuHintFa = "میان‌رده و پرچم‌دار",
                gpuHintEn = "Mid-range & Flagship",
                descFa = "خطوط تمیز و رنگ‌های یکدست برای انیمه، طرح دیجیتال و اسکرین‌شات.",
                descEn = "Crisp edges & clean flat colors for anime, illustrations & screenshots.",
                binUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.bin",
                paramUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.param",
            ),
            AiModelSpec(
                id = "ultrasharp-4x",
                name = "4x-UltraSharp (×4)",
                scale = 4,
                sizeLabel = "~33.5 MB",
                gpuHintFa = "پرچم‌دار (رم ۶ گیگ+)",
                gpuHintEn = "Flagship (6 GB+ RAM)",
                descFa = "حداکثر شارپنس و بازسازی بافت‌های ریز در عکس‌های واقعی.",
                descEn = "Maximum sharpness & fine texture reconstruction on real photos.",
                binUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.bin",
                paramUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.param",
            ),
            AiModelSpec(
                id = "high-fidelity-4x",
                name = "High-Fidelity Photo (×4)",
                scale = 4,
                sizeLabel = "~33.5 MB",
                gpuHintFa = "پرچم‌دار (رم ۶ گیگ+)",
                gpuHintEn = "Flagship (6 GB+ RAM)",
                descFa = "بازسازی واقع‌گرایانه برای عکس‌های کم‌نور، قدیمی یا تار.",
                descEn = "Photorealistic restoration for noisy, low-light, or soft photos.",
                binUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.bin",
                paramUrl = "https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.param",
            ),
        )
    }

    fun ensureBuiltinExtracted(): Boolean {
        val paramOut = File(modelsDir, "$DEFAULT_MODEL_ID.param")
        val binOut = File(modelsDir, "$DEFAULT_MODEL_ID.bin")
        if (paramOut.isFile && paramOut.length() > 100 && binOut.isFile && binOut.length() > 1024) {
            return true
        }
        return runCatching {
            context.assets.open("models/$DEFAULT_MODEL_ID.param").use { input ->
                paramOut.outputStream().use { output -> input.copyTo(output) }
            }
            context.assets.open("models/$DEFAULT_MODEL_ID.bin").use { input ->
                binOut.outputStream().use { output -> input.copyTo(output) }
            }
            true
        }.getOrDefault(false)
    }

    fun installedModelIds(): Set<String> {
        ensureBuiltinExtracted()
        return CURATED_MODELS.filter { isInstalled(it.id) }.map { it.id }.toSet()
    }

    fun isInstalled(modelId: String): Boolean {
        val p = File(modelsDir, "$modelId.param")
        val b = File(modelsDir, "$modelId.bin")
        return p.isFile && p.length() > 100 && b.isFile && b.length() > 1024
    }

    fun resolve(modelId: String): ResolvedModel? {
        ensureBuiltinExtracted()
        val chosen = CURATED_MODELS.find { it.id == modelId && isInstalled(it.id) }
            ?: CURATED_MODELS.firstOrNull { isInstalled(it.id) }
            ?: return null
        return ResolvedModel(
            spec = chosen,
            paramFile = File(modelsDir, "${chosen.id}.param"),
            binFile = File(modelsDir, "${chosen.id}.bin"),
        )
    }

    suspend fun downloadModel(modelId: String): Result<Unit> = withContext(Dispatchers.IO) {
        val spec = CURATED_MODELS.find { it.id == modelId }
            ?: return@withContext Result.failure(IllegalArgumentException("Unknown model: $modelId"))
        if (spec.builtin) {
            ensureBuiltinExtracted()
            return@withContext Result.success(Unit)
        }
        val paramTmp = File(modelsDir, "${spec.id}.param.tmp")
        val binTmp = File(modelsDir, "${spec.id}.bin.tmp")
        val paramDst = File(modelsDir, "${spec.id}.param")
        val binDst = File(modelsDir, "${spec.id}.bin")
        runCatching {
            downloadFile(spec.paramUrl, paramTmp)
            downloadFile(spec.binUrl, binTmp)
            if (paramTmp.length() < 100 || binTmp.length() < 1024) {
                error("Downloaded model files look incomplete")
            }
            paramDst.delete()
            binDst.delete()
            if (!paramTmp.renameTo(paramDst)) paramTmp.copyTo(paramDst, overwrite = true)
            if (!binTmp.renameTo(binDst)) binTmp.copyTo(binDst, overwrite = true)
            paramTmp.delete()
            binTmp.delete()
            Unit
        }.onFailure {
            paramTmp.delete()
            binTmp.delete()
        }
    }

    private fun downloadFile(urlStr: String, target: File) {
        val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
            connectTimeout = 20_000
            readTimeout = 60_000
            instanceFollowRedirects = true
        }
        try {
            if (conn.responseCode !in 200..299) {
                error("HTTP ${conn.responseCode}")
            }
            conn.inputStream.use { input ->
                target.outputStream().use { output ->
                    input.copyTo(output, bufferSize = 32 * 1024)
                }
            }
        } finally {
            conn.disconnect()
        }
    }
}
