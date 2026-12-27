# UpscaleStudio Roadmap

> **Core Identity:** Fast, lightweight, **100% offline** desktop video upscaler built with **Rust & Tauri 2**.  
> Every item on this roadmap must preserve zero cloud dependency, low memory footprint, and fast native startup.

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

---

## Up Next (Planned)

### v1.2.0 — Performance & Pro Inspection
- [ ] **Pipelined AI Frame Streaming (Minimal Disk I/O)**
  - Replace full-video PNG temp extraction with rolling micro-batches or raw frame piping into FFmpeg, cutting temp disk usage near zero and speeding up SSD/NVMe throughput.
- [ ] **Interactive Compare 2.0**
  - Seek to any timestamp inside the Before/After modal and zoom **2× / 4×** with pan to inspect fine AI texture reconstruction.
- [ ] **Modern Output Codecs & Stream Preservation**
  - Optional **H.265 (HEVC)** and **AV1** output (with hardware encoders where available) for much smaller 4K files, plus optional subtitle and chapter stream preservation.

### v1.3.0 — Ecosystem & Automation
- [ ] **Standalone Rust CLI (`upscalestudio-cli`)**
  - Lightweight command-line wrapper directly over `upscale-core` for scripting, servers, and headless batch automation (`upscalestudio-cli input.mp4 --mode ai --res 4k --trim 0:10-0:30`).
- [ ] **Modular Offline AI Model Manager**
  - Keep the base installer lightweight while letting users optionally drop in or download extra local NCNN models (e.g. `realesr-general-x4v3` for live-action/photorealistic footage, `Real-CUGAN` for animation) and switch models offline.
- [ ] **GitHub Actions CI/CD & macOS (Apple Silicon) Support**
  - Automated CI for `cargo fmt`, `cargo clippy`, unit/integration/UI tests, and tagged multi-platform releases (Linux `.deb`/`.AppImage`, Windows `.zip`/`.msi`, macOS `.dmg` with VideoToolbox + MoltenVK).

---

<div dir="rtl">

## نقشه راه (فارسی)

تمام قابلیت‌های آینده با حفظ هویت اصلی **UpscaleStudio** (سریع، سبک، **۱۰۰٪ آفلاین** و نوشته‌شده با **Rust**) طراحی می‌شوند:

### انجام‌شده در نسخه `v1.1.0`
- رابط کاربری دوزبانه (**فارسی RTL / انگلیسی LTR**)
- شناسایی سخت‌افزار (کارت گرافیک Vulkan و کدک‌های سخت‌افزاری) پیش از شروع
- **کدگذاری سخت‌افزاری** (`NVENC` / `QSV` / `AMF` / `VAAPI`) با fallback خودکار به `x264`
- **برش زمانی (Trim)** برای ارتقای فقط بازهٔ دلخواه از ویدیو
- **صف پردازش دسته‌ای (Batch Queue)** برای ارتقای پشت‌سرهم چند ویدیو

### در صف پیاده‌سازی (نسخه‌های بعدی)
1. **حذف I/O سنگین دیسک در حالت AI (Pipelined Streaming):** پردازش فریم‌ها به‌صورت جریانی برای کاهش فضای موقت دیسک و افزایش سرعت.
2. **مقایسه قبل/بعد نسخه ۲ (Compare 2.0):** انتخاب ثانیه دلخواه فریم و زوم ۲× / ۴× روی جزئیات.
3. **فرمت‌های مدرن (`H.265 / AV1`) و حفظ زیرنویس/فصل‌ها:** حجم کمتر برای خروجی 4K.
4. **نسخه خط فرمان (`upscalestudio-cli`):** ابزار CLI سبک با Rust روی هسته `upscale-core` برای اتوماسیون و کاربران حرفه‌ای.
5. **مدیریت ماژولار مدل‌های AI:** اضافه کردن اختیاری مدل‌های دیگر (مثل `realesr-general-x4v3` یا `Real-CUGAN`) به‌صورت کاملاً آفلاین بدون بزرگ کردن فایل نصب اولیه.
6. **GitHub Actions خودکار + نسخه مک (Apple Silicon):** بیلد و ریلیز خودکار برای لینوکس، ویندوز و macOS.

</div>
