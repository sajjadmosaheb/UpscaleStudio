package com.upscalestudio.app.engine

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

data class UpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val hasUpdate: Boolean,
    val apkDownloadUrl: String,
    val releasePageUrl: String,
)

object UpdateChecker {
    private const val LATEST_API =
        "https://api.github.com/repos/sajjadmosaheb/UpscaleStudio/releases/latest"
    private const val RELEASES_FALLBACK =
        "https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest"

    fun isNewerVersion(latest: String, current: String): Boolean {
        val a = parseSemver(latest)
        val b = parseSemver(current)
        for (i in 0 until 3) {
            if (a[i] != b[i]) return a[i] > b[i]
        }
        return false
    }

    private fun parseSemver(raw: String): IntArray {
        val clean = raw.trim().removePrefix("v").removePrefix("V").substringBefore('-')
        val parts = clean.split('.')
        return IntArray(3) { idx ->
            parts.getOrNull(idx)?.filter(Char::isDigit)?.toIntOrNull() ?: 0
        }
    }

    suspend fun checkLatestRelease(currentVersion: String): Result<UpdateInfo> =
        withContext(Dispatchers.IO) {
            runCatching {
                val conn = (URL(LATEST_API).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 10_000
                    readTimeout = 12_000
                    requestMethod = "GET"
                    setRequestProperty("Accept", "application/vnd.github+json")
                    setRequestProperty("User-Agent", "UpscaleStudio-Android/$currentVersion")
                }
                try {
                    if (conn.responseCode !in 200..299) {
                        error("HTTP ${conn.responseCode}")
                    }
                    val body = conn.inputStream.bufferedReader().use { it.readText() }
                    val json = JSONObject(body)
                    val tag = json.optString("tag_name", "").removePrefix("v").removePrefix("V")
                    val htmlUrl = json.optString("html_url", RELEASES_FALLBACK).ifBlank { RELEASES_FALLBACK }
                    var apkUrl = ""
                    val assets = json.optJSONArray("assets")
                    if (assets != null) {
                        for (i in 0 until assets.length()) {
                            val asset = assets.optJSONObject(i) ?: continue
                            val name = asset.optString("name", "")
                            if (name.endsWith(".apk", ignoreCase = true)) {
                                apkUrl = asset.optString("browser_download_url", "")
                                break
                            }
                        }
                    }
                    UpdateInfo(
                        currentVersion = currentVersion,
                        latestVersion = tag.ifBlank { currentVersion },
                        hasUpdate = tag.isNotBlank() && isNewerVersion(tag, currentVersion),
                        apkDownloadUrl = apkUrl.ifBlank { htmlUrl },
                        releasePageUrl = htmlUrl,
                    )
                } finally {
                    conn.disconnect()
                }
            }
        }
}
