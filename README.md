<div align="center">

<img src="crates/upscale-app/icons/128x128.png" alt="UpscaleStudio Logo" width="96" height="96" />

# UpscaleStudio

**Fast, lightweight, 100% offline AI video upscaler built with Rust & Tauri 2.**

[![Release](https://img.shields.io/github/v/release/sajjadmosaheb/UpscaleStudio?style=flat-square&color=00c2a8)](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%202-dea584?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-blue?style=flat-square)](#download--install)
[![License: MIT](https://img.shields.io/badge/License-MIT-green?style=flat-square)](LICENSE)

[**English**](#english) · [**فارسی**](#فارسی)

</div>

---

<a id="english"></a>

## English

**UpscaleStudio** is an open-source, completely offline desktop application that upscales low-resolution videos up to **1080p, 1440p (2K), or 4K**.

Rewritten from the ground up with a **Rust** processing core and a **Tauri 2** native desktop shell, it delivers instant startup, minimal RAM overhead, and compact self-contained bundles — with **FFmpeg** and **Real-ESRGAN (NCNN/Vulkan)** ready out of the box.

### Key Features

- **100% Offline & Private** — Everything runs locally on your machine. No cloud uploads, no accounts, no internet required.
- **Rust + Tauri 2 Architecture** — Native performance, low memory footprint, and a much smaller bundle size than Electron-based wrappers.
- **Pre-Start GPU Detection & Hardware Encoding (`NVENC` / `QSV` / `AMF` / `VAAPI`)** — Detects Vulkan GPUs and verified hardware video encoders before you start, with automatic transparent fallback to `libx264`.
- **AI Super-Resolution (Real-ESRGAN)** — Reconstructs fine details and textures using `realesr-animevideov3` (×2). Blazingly fast on a Vulkan-capable GPU, and still works on CPU/software Vulkan.
- **AI Resource Profiles** — Choose between **Auto**, **Light** (tile 192), and **Eco** (tile 128) to keep CPU and RAM usage comfortable on systems without a discrete GPU.
- **Fast Filter Mode (No GPU Required)** — Instant Lanczos scaling + gentle sharpening/cleanup when you need quick results on any hardware. Automatic fallback to fast mode if AI is unavailable.
- **Time Trim & Batch Queue** — Upscale only the clip range you need (`Start` → `End`) or drop multiple videos to process them sequentially.
- **Real-Time Progress & ETA** — Live frame counter, active frame percentage, elapsed timer, and accurate ETA.
- **Before / After Comparison** — Interactive split-screen slider comparing real upscaled frames against the original video.
- **Bilingual UI (`FA / EN`)** — Instant switching between Persian (RTL) and English (LTR) interfaces.
- **Cross-Platform** — Prebuilt packages for **Linux** (`.deb`, `.AppImage`) and **Windows** (portable `.zip`).

See [**ROADMAP.md**](ROADMAP.md) for upcoming features (zero-disk pipelined AI streaming, Compare 2.0 with zoom, H.265/AV1, standalone Rust CLI, modular AI models, and macOS Apple Silicon).

---

### Screenshots

<p align="center">
  <img src="docs/screenshots/welcome.png" alt="UpscaleStudio Home Screen" width="85%" />
  <br />
  <em>Main interface — drag & drop any video, pick target resolution, quality, and processing mode</em>
</p>

<p align="center">
  <img src="docs/screenshots/ai-progress.png" alt="AI Upscaling in Progress" width="85%" />
  <br />
  <em>AI upscaling in progress with real-time per-frame progress, ETA, and AI resource profiles</em>
</p>

<p align="center">
  <img src="docs/screenshots/ai-done.png" alt="Upscaling Complete" width="85%" />
  <br />
  <em>Completed output with one-click playback, interactive before/after comparison, and folder reveal</em>
</p>

---

### Download & Install

Grab the latest builds from the [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) page:

#### Linux (`.deb` — Ubuntu 22.04+ / Debian 12+)

```bash
sudo apt install ./upscalestudio_1.0.1_amd64.deb
upscalestudio
```

#### Linux (`.AppImage` — Universal)

```bash
chmod +x UpscaleStudio-1.0.1-x86_64.AppImage
./UpscaleStudio-1.0.1-x86_64.AppImage
# If FUSE2 is not installed:
./UpscaleStudio-1.0.1-x86_64.AppImage --appimage-extract-and-run
```

> **Tip:** On VMs or unusual GPU drivers with WebKitGTK rendering glitches, launch with `WEBKIT_DISABLE_DMABUF_RENDERER=1 upscalestudio`.

#### Windows (Portable `.zip` — Windows 10 / 11 x64)

1. Download and extract `UpscaleStudio-win32-x64.zip`.
2. Run `UpscaleStudio.exe` directly — no installer required.
3. Requires the Microsoft WebView2 Runtime (preinstalled on Windows 11 and most Windows 10 systems).

---

### Architecture & Building from Source

```text
UpscaleStudio/
├── Cargo.toml                    # Rust workspace (resolver 2)
├── crates/
│   ├── upscale-core/             # Platform-independent Rust core (jobs, ffmpeg, ffprobe, Real-ESRGAN, compare, settings)
│   └── upscale-app/              # Tauri 2 desktop shell + frontend UI
├── scripts/                      # Build & packaging scripts (.deb, .AppImage, Windows cross-build)
├── tests/                        # Playwright UI regression tests
└── docs/                         # Screenshots & technical notes
```

#### Run Tests & Lints

```bash
# Formatting & Clippy
cargo fmt --all -- --check
cargo clippy -p upscale-core --all-targets -- -D warnings

# Unit tests (no external binaries needed)
cargo test -p upscale-core --lib

# Integration tests (requires ffmpeg/ffprobe/realesrgan in UPS_TOOLS_DIR)
UPS_TOOLS_DIR=/path/to/tools/linux-x64 cargo test -p upscale-core --test core_integration

# UI regression tests (Playwright)
npm test
```

#### Build Release Packages

```bash
# Linux (.deb and .AppImage)
cargo build --release -p upscale-app
TOOLS_LINUX_X64=/path/to/tools/linux-x64 scripts/build-linux-deb.sh
TOOLS_LINUX_X64=/path/to/tools/linux-x64 scripts/build-linux-appimage.sh

# Windows x64 (cross-compiled from Linux with cargo-xwin)
WIN_TOOLS_SRC=/path/to/tools/win32-x64 scripts/build-windows.sh
```

---

<a id="فارسی"></a>

<div dir="rtl">

## فارسی

**UpscaleStudio** یک برنامه دسکتاپ متن‌باز و **کاملاً آفلاین** برای ارتقای کیفیت و رزولوشن ویدیوهای کم‌کیفیت (تا **1080p، 1440p و 4K**) با کمک هوش مصنوعی است.

هسته پردازشی این نسخه از صفر با زبان **Rust** و پوسته سبک **Tauri 2** ساخته شده است؛ به همین دلیل اجرای بسیار سریع، مصرف رم پایین و حجم بسته بسیار کمتری نسبت به نسخه‌های Electron دارد و تمام ابزارهای مورد نیاز (**FFmpeg** و **Real-ESRGAN**) درون آن قرار گرفته‌اند.

### ویژگی‌های اصلی

- **کاملاً آفلاین و خصوصی:** تمام پردازش‌ها روی سیستم خودتان انجام می‌شود؛ بدون نیاز به اینترنت و بدون آپلود ویدیو به هیچ سروری.
- **ساخته‌شده با Rust و Tauri 2:** سریع، سبک، پایدار و کم‌مصرف.
- **رابط کاربری دوزبانه (`FA / EN`):** تغییر لحظه‌ای بین فارسی (راست‌به‌چپ) و انگلیسی (چپ‌به‌راست).
- **تشخیص سخت‌افزار قبل از شروع + کدگذاری سخت‌افزاری:** شناسایی کارت گرافیک Vulkan و پشتیبانی از کدگذاری سخت‌افزاری `NVENC / QSV / AMF / VAAPI` با fallback خودکار به `x264`.
- **برش زمانی (Trim) و صف پردازش دسته‌ای (Batch Queue):** ارتقای فقط بازهٔ زمانی دلخواه از ویدیو، یا رها کردن چند ویدیو برای پردازش پشت‌سرهم.
- **ارتقای کیفیت با هوش مصنوعی (Real-ESRGAN):** بازسازی جزئیات و بافت تصویر با مدل `realesr-animevideov3`. روی کارت‌های گرافیک سازگار با **Vulkan** بسیار سریع عمل می‌کند و روی سیستم‌های بدون گرافیک مجزا (CPU) نیز قابل استفاده است.
- **پروفایل‌های مصرف منابع هوش مصنوعی:** سه حالت **خودکار**، **کم‌مصرف** و **خیلی کم** برای کنترل فشار روی CPU و رم در سیستم‌های ضعیف‌تر یا بدون GPU.
- **حالت بهبود سریع فیلتری (بدون نیاز به GPU):** مقیاس‌بندی Lanczos و شارپ‌سازی ملایم روی هر سیستمی؛ اگر GPU در دسترس نباشد، برنامه به‌صورت خودکار به این حالت برمی‌گردد.
- **نمایش دقیق پیشرفت و مقایسه واقعی قبل و بعد:** نمایش شماره فریم، درصد فریم جاری، ETA و اسلایدر مقایسه مستقیم.
- **پشتیبانی از لینوکس و ویندوز:** آماده اجرا بدون نیاز به تنظیمات پیچیده. برای دیدن ویژگی‌های آینده [**ROADMAP.md**](ROADMAP.md) را ببینید.

### دانلود و نصب

آخرین نسخه آماده اجرا برای لینوکس و ویندوز را از بخش [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) دانلود کنید:

- **لینوکس (اوبونتو ۲۲.۰۴ به بالا / دبیان ۱۲ به بالا):** فایل `upscalestudio_1.0.1_amd64.deb` را دانلود و با دستور زیر نصب کنید:

</div>

```bash
sudo apt install ./upscalestudio_1.0.1_amd64.deb
upscalestudio
```

<div dir="rtl">

- **لینوکس (نسخه عمومی AppImage):** فایل `UpscaleStudio-1.0.1-x86_64.AppImage` را دانلود کرده، دسترسی اجرا بدهید و اجرا کنید.
- **ویندوز (۶۴ بیتی پرتابل):** فایل `UpscaleStudio-win32-x64.zip` را استخراج کرده و مستقیماً `UpscaleStudio.exe` را اجرا کنید (بدون نیاز به نصب).

</div>

---

## License

UpscaleStudio is open-source software licensed under the [**MIT License**](LICENSE).

### Third-Party Components

Prebuilt release packages bundle the following unmodified third-party tools:

- **FFmpeg & ffprobe** — licensed under GPL-2.0-or-later / LGPL ([ffmpeg.org](https://ffmpeg.org/)).
- **Real-ESRGAN (ncnn-vulkan)** — licensed under MIT; `realesr-animevideov3` model weights under BSD-3-Clause ([xinntao/Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN)).
- **Vazirmatn Font** — licensed under SIL OFL 1.1 ([rastikerdar/vazirmatn](https://github.com/rastikerdar/vazirmatn)).
