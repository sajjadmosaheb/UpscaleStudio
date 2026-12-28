package com.upscalestudio.app.data

object Strings {
    private const val FA_DIGITS = "۰۱۲۳۴۵۶۷۸۹"

    fun fmtNum(lang: AppLanguage, value: Any): String {
        val s = value.toString()
        if (lang == AppLanguage.EN) return s
        val sb = StringBuilder(s.length)
        for (c in s) {
            if (c in '0'..'9') sb.append(FA_DIGITS[c - '0']) else sb.append(c)
        }
        return sb.toString()
    }

    fun formatBytes(lang: AppLanguage, bytes: Long): String {
        val isEn = lang == AppLanguage.EN
        return when {
            bytes >= 1024L * 1024L * 1024L -> {
                val v = String.format(java.util.Locale.US, "%.2f", bytes / (1024.0 * 1024.0 * 1024.0))
                "${fmtNum(lang, v)} ${if (isEn) "GB" else "گیگابایت"}"
            }
            bytes >= 1024L * 1024L -> {
                val v = String.format(java.util.Locale.US, "%.1f", bytes / (1024.0 * 1024.0))
                "${fmtNum(lang, v)} ${if (isEn) "MB" else "مگابایت"}"
            }
            bytes >= 1024L -> "${fmtNum(lang, bytes / 1024L)} ${if (isEn) "KB" else "کیلوبایت"}"
            else -> "${fmtNum(lang, bytes)} ${if (isEn) "B" else "بایت"}"
        }
    }

    fun formatDuration(lang: AppLanguage, ms: Long): String {
        val totalSec = (ms / 1000L).coerceAtLeast(0L)
        val m = totalSec / 60L
        val s = totalSec % 60L
        return "${fmtNum(lang, m)}:${fmtNum(lang, s.toString().padStart(2, '0'))}"
    }

    fun tagline(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Offline AI photo & video upscaler" else "ارتقای آفلاین کیفیت عکس و ویدیو با هوش مصنوعی"

    fun tabPhoto(lang: AppLanguage) = if (lang == AppLanguage.EN) "Photo" else "عکس"
    fun tabVideo(lang: AppLanguage) = if (lang == AppLanguage.EN) "Video" else "ویدیو"

    fun pickPhotoTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Select Photo(s)" else "انتخاب عکس (تکی یا چندتایی)"
    fun pickPhotoSub(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "PNG · JPG · WebP · HEIC — saved directly to Gallery" else "PNG · JPG · WebP · HEIC — ذخیره مستقیم در گالری"

    fun pickVideoTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Select Short Video" else "انتخاب ویدیو (کلیپ کوتاه)"
    fun pickVideoSub(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "MP4 · MOV · MKV — native hardware H.264 + audio preserved" else "MP4 · MOV — کدگذاری سخت‌افزاری H.264 با حفظ صدای اصلی"

    fun addMore(lang: AppLanguage) = if (lang == AppLanguage.EN) "+ Add" else "+ افزودن"
    fun clearQueue(lang: AppLanguage) = if (lang == AppLanguage.EN) "Clear" else "پاک‌سازی"
    fun queueTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Queue" else "صف پردازش"

    fun stepScale(lang: AppLanguage) = if (lang == AppLanguage.EN) "Scale Factor" else "ضریب بزرگ‌نمایی"
    fun stepTargetRes(lang: AppLanguage) = if (lang == AppLanguage.EN) "Target Resolution" else "رزولوشن هدف"
    fun stepFormat(lang: AppLanguage) = if (lang == AppLanguage.EN) "Output Format" else "فرمت خروجی"
    fun stepMode(lang: AppLanguage) = if (lang == AppLanguage.EN) "Processing Mode" else "حالت پردازش"

    fun modeFastTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Fast Filter (No AI)" else "بهبود سریع فیلتری"
    fun modeFastBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Instant" else "فوری"
    fun modeFastDesc(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Catmull-Rom + adaptive sharpening — instant on any phone." else "مقیاس‌بندی تمیز + شارپ‌سازی تطبیقی — فوری روی هر گوشی."

    fun modeSmartTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Smart Detail (Middle)" else "بازسازی هوشمند (میانی)"
    fun modeSmartBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Balanced" else "بهینه · سریع"
    fun modeSmartDesc(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Edge-preserving denoise + strong CAS clarity — much cleaner without AI wait." else "حذف نویز لبه‌محور + شفاف‌سازی قوی — کیفیت عالی بدون معطلی AI."

    fun modeAiTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Real-ESRGAN Neural AI" else "هوش مصنوعی Real-ESRGAN"
    fun modeAiBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Pro · Vulkan" else "حرفه‌ای · Vulkan"
    fun modeAiDesc(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Real neural texture & detail reconstruction offline on mobile GPU." else "بازسازی واقعی بافت‌ها و جزئیات با شبکه عصبی روی گرافیک گوشی."

    fun gpuReady(lang: AppLanguage, gpu: String) = if (lang == AppLanguage.EN)
        "Vulkan GPU: $gpu" else "گرافیک Vulkan آماده: $gpu"
    fun gpuCpuOnly(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "CPU Compute (NCNN)" else "پردازش CPU (NCNN)"

    fun aiModelLabel(lang: AppLanguage) = if (lang == AppLanguage.EN) "AI Model" else "مدل هوش مصنوعی"
    fun modelGuideBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Model Guide" else "راهنمای مدل‌ها"
    fun aiTileLabel(lang: AppLanguage) = if (lang == AppLanguage.EN) "Memory Profile" else "پروفایل رم / باتری"
    fun tileAuto(lang: AppLanguage) = if (lang == AppLanguage.EN) "Auto" else "خودکار"
    fun tileLight(lang: AppLanguage) = if (lang == AppLanguage.EN) "Light" else "کم‌مصرف"
    fun tileEco(lang: AppLanguage) = if (lang == AppLanguage.EN) "Eco" else "خیلی کم"

    fun startBtn(lang: AppLanguage, count: Int, isPhoto: Boolean): String {
        if (count <= 1) return if (lang == AppLanguage.EN) "Start Upscaling" else "شروع ارتقا"
        val unit = if (isPhoto) {
            if (lang == AppLanguage.EN) "photos" else "عکس"
        } else {
            if (lang == AppLanguage.EN) "videos" else "ویدیو"
        }
        return if (lang == AppLanguage.EN) "Upscale $count $unit" else "شروع صف (${fmtNum(lang, count)} $unit)"
    }

    fun cancelBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Cancel" else "لغو پردازش"
    fun doneTitle(lang: AppLanguage, isPhoto: Boolean) = when {
        isPhoto && lang == AppLanguage.EN -> "Saved to Gallery (Pictures/UpscaleStudio)"
        isPhoto -> "با موفقیت ارتقا یافت و در گالری ذخیره شد!"
        lang == AppLanguage.EN -> "Video Saved to Gallery (Movies/UpscaleStudio)"
        else -> "ویدیو ارتقا یافت و در گالری ذخیره شد!"
    }

    fun compareBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Before / After" else "مقایسه قبل و بعد"
    fun shareBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Share" else "اشتراک‌گذاری"
    fun newBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "New" else "جدید"

    fun compareTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Before & After" else "مقایسه قبل و بعد"
    fun beforeTag(lang: AppLanguage) = if (lang == AppLanguage.EN) "Before" else "قبل"
    fun afterTag(lang: AppLanguage) = if (lang == AppLanguage.EN) "After" else "بعد"
    fun closeBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Close" else "بستن"

    fun modelGuideTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "Offline AI Model Guide" else "راهنمای مدل‌های آفلاین AI"
    fun modelGuideSub(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Download once — runs 100% offline on your phone afterwards." else "یک‌بار دانلود کنید؛ پس از آن کاملاً آفلاین روی گوشی اجرا می‌شود."
    fun installedBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Installed" else "نصب‌شده"
    fun builtinBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Built-in" else "داخلی"
    fun downloadBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Download" else "دانلود و نصب"
    fun downloadingBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Downloading…" else "در حال دانلود…"
    fun selectBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Use" else "انتخاب"
    fun activeBadge(lang: AppLanguage) = if (lang == AppLanguage.EN) "Active" else "فعال"

    fun footerOffline(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "100% offline on your phone — no cloud upload" else "۱۰۰٪ آفلاین روی گوشی شما — بدون آپلود به سرور"

    fun checkUpdateTitle(lang: AppLanguage) = if (lang == AppLanguage.EN) "App Update" else "بررسی نسخه جدید"
    fun checkingUpdate(lang: AppLanguage) = if (lang == AppLanguage.EN) "Checking GitHub Releases…" else "در حال بررسی جدیدترین نسخه در گیت‌هاب…"
    fun updateAvailable(lang: AppLanguage, latest: String) = if (lang == AppLanguage.EN)
        "New version v$latest is available!" else "نسخه جدید ${fmtNum(lang, latest)} منتشر شده است!"
    fun updateUpToDate(lang: AppLanguage, cur: String) = if (lang == AppLanguage.EN)
        "You are on the latest version (v$cur)." else "شما روی آخرین نسخه (${fmtNum(lang, cur)}) هستید."
    fun updateCurrentLabel(lang: AppLanguage, cur: String) = if (lang == AppLanguage.EN)
        "Installed: v$cur" else "نسخه فعلی: ${fmtNum(lang, cur)}"
    fun updateDownloadBtn(lang: AppLanguage) = if (lang == AppLanguage.EN) "Download APK" else "دانلود مستقیم APK"
    fun updateError(lang: AppLanguage) = if (lang == AppLanguage.EN)
        "Could not check for updates (check internet connection)." else "بررسی نسخه جدید ممکن نشد (اتصال اینترنت را چک کنید)."

    fun statusLabel(lang: AppLanguage, s: QueueItemStatus) = when (s) {
        QueueItemStatus.QUEUED -> if (lang == AppLanguage.EN) "Queued" else "در صف"
        QueueItemStatus.RUNNING -> if (lang == AppLanguage.EN) "Processing…" else "در حال پردازش…"
        QueueItemStatus.DONE -> if (lang == AppLanguage.EN) "Done" else "انجام شد"
        QueueItemStatus.ERROR -> if (lang == AppLanguage.EN) "Error" else "خطا"
        QueueItemStatus.CANCELLED -> if (lang == AppLanguage.EN) "Cancelled" else "لغو شد"
    }
}
