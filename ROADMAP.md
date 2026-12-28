# UpscaleStudio Roadmap

> **Core Identity:** Fast, lightweight, **100% offline** desktop & CLI video upscaler built with **Rust & Tauri 2**.  
> Every feature preserves zero cloud dependency, low memory footprint, and fast native startup.

---

## Completed

### v1.0.1 — Rust + Tauri 2 Foundation
- [x] Platform-independent Rust processing core (`upscale-core`) + Tauri 2 desktop shell (`upscale-app`)
- [x] Offline Real-ESRGAN AI upscaling (`realesr-animevideov3` ×2) + Fast Filter Mode (Lanczos + sharpening) with automatic fallback
- [x] AI Resource Profiles (`Auto`, `Light`, `Eco`) + software-GPU detection toast
- [x] Real-time per-frame progress, ETA, elapsed timer, and interactive Before/After comparison
- [x] Linux (`.deb`, `.AppImage`) and Windows (portable `.zip`) bundles

### v1.1.0 — Speed, Global Usability & Workflow
- [x] **Bilingual UI (`FA / EN` toggle)** — full Persian (RTL) and English (LTR) support with persisted preference
- [x] **Pre-Start Hardware Detection** — detects Vulkan GPUs (hardware vs. software `llvmpipe`) and verified FFmpeg hardware encoders before starting
- [x] **Hardware Video Encoding (`NVENC` / `QSV` / `AMF` / `VAAPI`)** — automatic detection with 1-frame driver smoke test and transparent fallback to `libx264`
- [x] **Time Trim (`Start` / `End`)** — upscale only the clip range you need in both Fast and AI modes with frame-accurate audio cut
- [x] **Batch Queue (Multi-Video Processing)** — drop or select multiple videos and process them sequentially with per-item status and folder reveal

### v1.2.0 — Streaming Performance, Pro Inspection, CLI & CI/CD
- [x] **Pipelined AI Frame Streaming (Minimal Disk I/O)** — streams upscaled PNG batches directly into Stage 3 FFmpeg (`image2pipe`) and deletes temp frames immediately, bounding peak temp disk usage to a single batch
- [x] **Interactive Compare 2.0** — timestamp frame scrubber (`0:00` → `duration`) + **1× / 2× / 4× zoom** for inspecting pixel-level AI detail reconstruction
- [x] **Modern Output Codecs (`H.264` / `H.265 HEVC` / `AV1`) & Stream Preservation** — smaller 4K files with `-tag:v hvc1` compatibility, plus optional subtitle (`mov_text`) & chapter preservation with automatic bitmap-subtitle fallback
- [x] **Modular Offline AI Model Manager** — drop any local NCNN `.bin` + `.param` model (e.g. `realesr-general-x4v3`, `Real-CUGAN`) into the user models folder and select it offline without bloating the base installer
- [x] **Standalone Rust CLI (`upscalestudio-cli`)** — zero-GUI command-line binary over `upscale-core` with `--mode`, `--res`, `--codec`, `--trim`, `--model`, `--hardware`, `--list-models`, and `--json`
- [x] **GitHub Actions CI/CD & macOS Apple Silicon Workflow** — automated formatting, clippy, unit tests, and cross-platform Linux / Windows / macOS (`aarch64-apple-darwin`) build workflows

### v1.3.0 — Photo Upscaling Tab, Smart CPU/iGPU Mode, One-Click Model Installer & Android ARM64 App
- [x] **Video | Photo Tab Switcher** — dedicated **Photo** tab (`PNG / JPG / WebP / BMP / TIFF / AVIF`) alongside **Video** with per-tab session preservation and automatic tab switching on Drag & Drop
- [x] **Still-Image Upscaling Engine (`2×` / `4×`, `PNG` / `JPG` / `WebP`)** — full-chroma Fast & Smart spatial enhancement modes + Real-ESRGAN AI + batch queue + direct Before/After comparison (`1× / 2× / 4×` zoom) + CLI support (`--scale`, `--format`)
- [x] **Smart Detail Middle Mode (`smart`)** — CPU/iGPU-friendly mode (7-frame temporal denoising for video, full-chroma spatial denoising for photos)
- [x] **Built-in AI Model Guide & One-Click Offline Installer** — browse curated NCNN models and download both `.bin` + `.param` straight into the local `models/` directory
- [x] **Native Android App (`android/`, Kotlin + Jetpack Compose + C++/JNI NCNN-Vulkan)** — ~12 MB ARM64 APK with Photo & Short-Video tabs, hardware `MediaCodec` + audio passthrough, Foreground Service progress notification, MediaStore Gallery export, Share-from-Gallery intent, bilingual `FA / EN` UI, and automated GitHub Actions APK CI

---

<div dir="rtl">

## نقشه راه (فارسی)

قابلیت‌های تکمیل‌شده تا نسخه **`v1.3.0`** با حفظ هویت اصلی **UpscaleStudio** (سریع، سبک، **۱۰۰٪ آفلاین**):

- **v1.0.1:** هسته Rust + پوسته Tauri 2، حالت سریع فیلتری + هوش مصنوعی Real-ESRGAN، پروفایل‌های مصرف منابع و مقایسه قبل/بعد.
- **v1.1.0:** رابط کاربری دوزبانه (`FA / EN`)، تشخیص سخت‌افزار قبل از شروع، کدگذاری سخت‌افزاری (`NVENC / QSV / AMF / VAAPI`)، برش زمانی (`Trim`) و صف پردازش دسته‌ای (`Batch Queue`).
- **v1.2.0:** استریم جریانی فریم‌های AI برای حذف I/O سنگین دیسک، مقایسه ۲.۰ (انتخاب ثانیه فریم + زوم ۲×/۴×)، کدک‌های `H.265 / AV1` + حفظ زیرنویس/فصل‌ها، مدیریت ماژولار مدل‌های آفلاین AI، ابزار خط فرمان مستقل `upscalestudio-cli` و پایپ‌لاین GitHub Actions.
- **v1.3.0:** **تب جداگانه ویدیو و عکس (`ویدیو | عکس`)** با بزرگ‌نمایی ۲×/۴× و خروجی `PNG/JPG/WebP`، حالت میانی هوشمند (`Smart`)، دانلود یک‌کلیک مدل‌های AI داخل برنامه، پشتیبانی عکس در CLI و **نسخه بومی اندروید (`ARM64 APK` با موتور C++/Vulkan NCNN و حجم تنها ۱۲ مگابایت)**!

</div>
