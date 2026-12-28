<div align="center">

<img src="crates/upscale-app/icons/128x128.png" alt="UpscaleStudio Logo" width="96" height="96" />

# UpscaleStudio

**Fast, lightweight, 100% offline AI video & photo upscaler built with Rust & Tauri 2.**

[![Release](https://img.shields.io/github/v/release/sajjadmosaheb/UpscaleStudio?style=flat-square&color=00c2a8)](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust%20%2B%20Tauri%202-dea584?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows%20%7C%20Android-blue?style=flat-square)](#download--install)
[![License: MIT](https://img.shields.io/badge/License-MIT-green?style=flat-square)](LICENSE)

[**English**](#english) · [**فارسی**](#فارسی)

</div>

---

<a id="english"></a>

## English

**UpscaleStudio** is an open-source, completely offline desktop application that upscales low-resolution **videos** (up to **1080p, 1440p/2K, or 4K**) and **photos** (**2× / 4×** to PNG, JPG, or WebP).

Rewritten from the ground up with a **Rust** processing core and a **Tauri 2** native desktop shell, it delivers instant startup, minimal RAM overhead, and compact self-contained bundles — with **FFmpeg** and **Real-ESRGAN (NCNN/Vulkan)** ready out of the box.

### Key Features

- **100% Offline & Private** — Everything runs locally on your machine. No cloud uploads, no accounts, no internet required.
- **Video + Photo Tabs in One App** — Switch seamlessly between **Video** (`MP4 / MOV / MKV / AVI / WebM / TS`) and **Photo** (`PNG / JPG / WebP / BMP / TIFF / AVIF`) upscaling with preserved per-tab queues and auto-switch on drag & drop.
- **3 Processing Modes for Every Hardware Tier** — **Fast Filter** (instant on any CPU), **Smart Detail** (middle mode built for CPU / Intel iGPU laptops with 7-frame temporal denoising for video and full-chroma spatial cleanup for photos), and **Real-ESRGAN Neural AI**.
- **Built-in AI Model Guide & One-Click Installer** — Browse curated NCNN models (`Upscayl Lite 4×`, `Digital Art / Anime`, `4x-UltraSharp`, `4x-Remacri`, `High-Fidelity Photo`) and download them straight into your local `models/` folder, or drop in any custom `.bin` + `.param` pair.
- **Rust + Tauri 2 Architecture + Standalone CLI** — Native performance, low memory footprint, compact bundles, plus `upscalestudio-cli` for terminal/headless video & photo batch automation.
- **Pre-Start GPU Detection & Hardware Encoding (`NVENC` / `QSV` / `AMF` / `VAAPI`)** — Detects Vulkan GPUs and verified hardware video encoders before you start, with automatic transparent fallback to software encoding.
- **Pipelined AI Frame Streaming (Minimal Disk I/O)** — Streams upscaled batches directly into FFmpeg (`image2pipe`) and deletes temp frames immediately (~90% lower temp disk usage).
- **Modern Output Codecs (`H.264` / `H.265 HEVC` / `AV1`) & Photo Formats (`PNG` / `JPG` / `WebP`)** — Plus optional subtitle & chapter preservation for videos.
- **Time Trim & Always-Visible Batch Queue** — Upscale only the clip range you need (`Start` → `End`) or drop multiple videos/photos to process them sequentially.
- **Interactive Compare 2.0** — Split-screen before/after slider with timestamp frame scrubbing (videos) and **1× / 2× / 4× zoom** (videos & photos).
- **Bilingual UI (`FA / EN`)** — Instant switching between Persian (RTL) and English (LTR) interfaces.
- **Cross-Platform** — Prebuilt packages for **Linux** (`.deb`, `.AppImage`), **Windows** (portable `.zip`), and GitHub Actions CI/CD with **macOS Apple Silicon** CLI support.

See [**ROADMAP.md**](ROADMAP.md) for the full version history and upcoming Android support.

### CLI Usage (`upscalestudio-cli`)

```bash
# Inspect detected Vulkan GPUs & hardware encoders
upscalestudio-cli --hardware

# List local built-in & custom NCNN AI models
upscalestudio-cli --list-models

# Upscale a photo 4x to lossless PNG using AI mode
upscalestudio-cli photo.jpg --mode ai --scale 4 --format png

# Upscale a video using Smart middle mode (fast on CPU / iGPU laptops)
upscalestudio-cli input.mp4 --mode smart --res 1080

# Upscale a trimmed clip to 4K H.265 using AI mode
upscalestudio-cli input.mp4 --mode ai --res 4k --codec h265 --trim 0:10-0:30

# Fast mode with JSON output for scripting
upscalestudio-cli input.mp4 --mode fast --res 1080 --json
```

---

### Screenshots

<p align="center">
  <img src="docs/screenshots/welcome.png" alt="UpscaleStudio Video Tab" width="85%" />
  <br />
  <em>Video tab — 3 processing modes (Fast, Smart CPU/iGPU, Neural AI), hardware detection, and Video | Photo tab switcher</em>
</p>

<p align="center">
  <img src="docs/screenshots/photo-tab.png" alt="UpscaleStudio Photo Tab" width="85%" />
  <br />
  <em>Photo tab — 2×/4× upscaling, PNG/JPG/WebP output, batch queue, and offline Real-ESRGAN models</em>
</p>

<p align="center">
  <img src="docs/screenshots/photo-compare.png" alt="Interactive Before/After Comparison" width="85%" />
  <br />
  <em>Interactive Before / After comparison with 1× / 2× / 4× zoom</em>
</p>

---

### Download & Install

Grab the latest **`v1.3.0`** builds from the [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) page:

#### Linux (`.deb` — Ubuntu 22.04+ / Debian 12+)

Run inside the folder where you downloaded the `.deb` file (e.g. `cd ~/Downloads`):

```bash
sudo apt install ./upscalestudio_1.3.0_amd64.deb
upscalestudio
```

#### Linux (`.AppImage` — Universal)

```bash
chmod +x UpscaleStudio-1.3.0-x86_64.AppImage
./UpscaleStudio-1.3.0-x86_64.AppImage
# If FUSE2 is not installed:
./UpscaleStudio-1.3.0-x86_64.AppImage --appimage-extract-and-run
```

> **Tip:** On VMs or unusual GPU drivers with WebKitGTK rendering glitches, launch with `WEBKIT_DISABLE_DMABUF_RENDERER=1 upscalestudio`.

#### Windows (Portable `.zip` — Windows 10 / 11 x64)

1. Download and extract `UpscaleStudio-1.3.0-win32-x64.zip`.
2. Run `UpscaleStudio.exe` directly — no installer required (also includes `upscalestudio-cli.exe`, `ffmpeg`, and `realesrgan-ncnn-vulkan`).
3. Requires the Microsoft WebView2 Runtime (preinstalled on Windows 11 and most Windows 10 systems).

#### Android (`ARM64 .apk` — Android 8.0+ / Vulkan GPU)

1. Download `UpscaleStudio-1.3.0-android-arm64.apk` (~12 MB) from the [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) page and install it on your Android phone.
2. Includes the native **NCNN Vulkan Real-ESRGAN** engine (`librealesrgan_jni.so`), built-in `realesr-animevideov3-x2` model, **Photo + Video** tabs, Gallery export (`Pictures/UpscaleStudio` & `Movies/UpscaleStudio`), Share-from-Gallery support, and a built-in one-click Model Guide.

#### Standalone CLI (`Linux` / `Windows` / `macOS Apple Silicon`)

Download `upscalestudio-cli-linux-x64`, `upscalestudio-cli-win32-x64.exe`, or `upscalestudio-cli-macos-arm64` from the [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) page.

---

### Recommended Optional AI Models (Offline Drop-In)

UpscaleStudio ships with **`realesr-animevideov3` (×2, ~1.3 MB)** to keep downloads tiny and fast on every machine. If you have a strong Vulkan GPU and want higher detail or specialized restoration, download both the `.bin` and `.param` files for any model below, click **Models Folder** in the app, drop them in, and click **Refresh**:

| Model | Size | Scale | Best For / Advantage | Recommended GPU | Direct Download (`.bin` + `.param`) |
| --- | --- | --- | --- | --- | --- |
| **`realesr-animevideov3`** *(Built-in)* | ~1.3 MB | 2× | Fast general video upscaling with strong temporal stability | Any Vulkan GPU / iGPU / CPU Eco | Included |
| **`upscayl-lite-4x`** | ~2.4 MB | 4× | Lightweight **4×** upgrade for everyday footage; sharper than ×2 with very low VRAM | Integrated / mid-range GPU (2 GB+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.param) |
| **`digital-art-4x`** | ~8.9 MB | 4× | Crisp edges & clean flat colors for **anime, cartoons, 2D/3D renders & screen recordings** | Mid-range GPU (4 GB+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.param) |
| **`ultrasharp-4x`** | ~33.5 MB | 4× | **Maximum sharpness & fine textures** on live-action footage (skin, fabric, architecture) | Strong GPU (RTX 3060 / 6 GB+ VRAM) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.param) |
| **`remacri-4x`** | ~33.5 MB | 4× | **Natural filmic texture** without over-sharpening; great for old movies, VHS & compressed clips | Strong GPU (RTX 3060 / 6 GB+ VRAM) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.param) |
| **`high-fidelity-4x`** | ~33.5 MB | 4× | **Photorealistic restoration** for noisy or soft camera footage | Strong GPU (RTX 3060 / 6 GB+ VRAM) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.param) |
| **Official `Real-ESRGAN v0.2.5.0`** | ~45 MB (zip) | 2×–4× | Official `xinntao/Real-ESRGAN` pack (`realesrgan-x4plus`, `x4plus-anime`, `animevideov3-x4`) | Mid–Strong GPU | [GitHub Release](https://github.com/xinntao/Real-ESRGAN/releases/tag/v0.2.5.0) |

---

### Architecture & Building from Source

```text
UpscaleStudio/
├── Cargo.toml                    # Rust workspace (resolver 2)
├── crates/
│   ├── upscale-core/             # Platform-independent Rust core (jobs, ffmpeg, ffprobe, Real-ESRGAN, hardware, models, compare)
│   ├── upscale-app/              # Tauri 2 desktop shell + bilingual FA/EN frontend UI
│   └── upscale-cli/              # Standalone zero-GUI Rust CLI (upscalestudio-cli)
├── .github/workflows/            # CI & cross-platform release workflows (Linux, Windows, macOS)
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

**UpscaleStudio** یک برنامه دسکتاپ متن‌باز و **کاملاً آفلاین** برای ارتقای کیفیت و رزولوشن **ویدیوهای کم‌کیفیت** (تا **1080p، 1440p و 4K**) و **عکس‌ها** (**۲× و ۴×** با فرمت PNG / JPG / WebP) با کمک هوش مصنوعی است.

هسته پردازشی این نسخه از صفر با زبان **Rust** و پوسته سبک **Tauri 2** ساخته شده است؛ به همین دلیل اجرای بسیار سریع، مصرف رم پایین و حجم بسته بسیار کمتری نسبت به نسخه‌های Electron دارد و تمام ابزارهای مورد نیاز (**FFmpeg** و **Real-ESRGAN**) درون آن قرار گرفته‌اند.

### ویژگی‌های اصلی

- **کاملاً آفلاین و خصوصی:** تمام پردازش‌ها روی سیستم خودتان انجام می‌شود؛ بدون نیاز به اینترنت و بدون آپلود ویدیو یا عکس به هیچ سروری.
- **تب جداگانه ویدیو و عکس (`ویدیو | عکس`):** ارتقای کیفیت ویدیو و عکس در یک برنامه واحد با حفظ وضعیت صف هر تب و تشخیص خودکار هنگام Drag & Drop.
- **۳ حالت پردازش برای هر سخت‌افزاری:** حالت **سریع فیلتری** (فوری روی هر سیستم)، حالت **بازسازی هوشمند میانی** (عالی برای لپ‌تاپ‌های بدون گرافیک مجزا با CPU/iGPU)، و حالت حرفه‌ای **هوش مصنوعی Real-ESRGAN**.
- **راهنمای مدل‌های AI و دانلود مستقیم داخل اپ:** مشاهده مدل‌های پیشنهادی (`Upscayl Lite 4×`، `4x-UltraSharp`، `Digital Art / Anime`، `High-Fidelity Photo`) و دانلود یک‌کلیک مستقیم در پوشه `models/`.
- **ساخته‌شده با Rust و Tauri 2:** سریع، سبک، پایدار و کم‌مصرف + ابزار خط فرمان مستقل `upscalestudio-cli`.
- **رابط کاربری دوزبانه (`FA / EN`):** تغییر لحظه‌ای بین فارسی (راست‌به‌چپ) و انگلیسی (چپ‌به‌راست).
- **تشخیص سخت‌افزار قبل از شروع + کدگذاری سخت‌افزاری:** شناسایی کارت گرافیک Vulkan و پشتیبانی از کدگذاری سخت‌افزاری `NVENC / QSV / AMF / VAAPI` با fallback خودکار به `x264`.
- **برش زمانی (Trim) و صف پردازش دسته‌ای (Batch Queue):** ارتقای فقط بازهٔ زمانی دلخواه از ویدیو، یا رها کردن چند ویدیو/عکس برای پردازش پشت‌سرهم.
- **مقایسه قبل و بعد نسخه ۲.۰:** اسلایدر مقایسه مستقیم با انتخاب ثانیه فریم و زوم `1× / 2× / 4×`.
- **پشتیبانی از لینوکس و ویندوز:** آماده اجرا بدون نیاز به تنظیمات پیچیده. برای دیدن نقشه راه (از جمله نسخه اندروید) [**ROADMAP.md**](ROADMAP.md) را ببینید.

### دانلود و نصب

آخرین نسخه آماده اجرا (**`v1.3.0`**) برای لینوکس، ویندوز و CLI مک را از بخش [**Releases**](https://github.com/sajjadmosaheb/UpscaleStudio/releases/latest) دانلود کنید:

- **لینوکس (اوبونتو ۲۲.۰۴ به بالا / دبیان ۱۲ به بالا):** فایل `upscalestudio_1.3.0_amd64.deb` را دانلود کرده و در همان پوشه‌ای که فایل ذخیره شده (مثلاً `cd ~/Downloads`) دستور زیر را اجرا کنید:

</div>

```bash
sudo apt install ./upscalestudio_1.3.0_amd64.deb
upscalestudio
```

<div dir="rtl">

- **لینوکس (نسخه عمومی AppImage):** فایل `UpscaleStudio-1.3.0-x86_64.AppImage` را دانلود کرده، دسترسی اجرا بدهید و اجرا کنید.
- **ویندوز (۶۴ بیتی پرتابل):** فایل `UpscaleStudio-1.3.0-win32-x64.zip` را استخراج کرده و مستقیماً `UpscaleStudio.exe` را اجرا کنید (بدون نیاز به نصب؛ شامل `ffmpeg`، `realesrgan-ncnn-vulkan` و `upscalestudio-cli.exe`).
- **اندروید (نسخه ARM64 — اندروید ۸ به بالا):** فایل `UpscaleStudio-1.3.0-android-arm64.apk` (تنها ~۱۲ مگابایت!) را روی گوشی نصب کنید — شامل موتور بومی C++/Vulkan NCNN، مدل داخلی Real-ESRGAN، تب عکس و ویدیو، مقایسه قبل/بعد، ذخیره مستقیم در گالری و اشتراک‌گذاری مستقیم از گالری گوشی.
- **نسخه خط فرمان مستقل (`upscalestudio-cli`):** برای لینوکس، ویندوز و macOS Apple Silicon در صفحه Releases قابل دانلود است.

### مدل‌های پیشنهادی AI (اختیاری و کاملاً آفلاین)

نسخه پیش‌فرض با مدل سریع **`realesr-animevideov3` (حجم ۱.۳ مگابایت)** عرضه می‌شود تا فایل نصب سبک بماند. اگر کارت گرافیک قوی دارید، می‌توانید هر دو فایل `.bin` و `.param` مدل دلخواه را از جدول زیر دانلود کنید، روی دکمه **«پوشهٔ مدل‌ها»** در برنامه بزنید، فایل‌ها را داخل آن کپی کنید و **«بروزرسانی»** را بزنید:

| مدل | حجم | بزرگ‌نمایی | برتری و کاربرد اصلی | گرافیک پیشنهادی | لینک دانلود مستقیم |
| --- | --- | --- | --- | --- | --- |
| **`realesr-animevideov3`** *(داخلی)* | ~۱.۳ مگابایت | ۲× | فوق‌العاده سریع و پایدار برای ویدیو روی هر سیستمی | هر GPU سازگار با Vulkan / حتی CPU | داخل برنامه موجود است |
| **`upscayl-lite-4x`** | ~۲.۴ مگابایت | ۴× | بهترین ارتقای سبک **۴×** برای ویدیوهای روزمره؛ شارپ‌تر از ۲× با مصرف رم کم | گرافیک میان‌رده یا مجتمع (۲ گیگ+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.param) |
| **`digital-art-4x`** | ~۸.۹ مگابایت | ۴× | خطوط فوق‌العاده تمیز برای **انیمه، انیمیشن، رندرهای ۲D/۳D و ضبط صفحه‌نمایش** | گرافیک میان‌رده (۴ گیگ+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.param) |
| **`ultrasharp-4x`** | ~۳۳.۵ مگابایت | ۴× | **حداکثر شارپنس و بازسازی بافت‌های ریز** در ویدیوهای واقعی (چهره، پارچه، معماری) | گرافیک قوی (RTX 3060 / ۶ گیگ+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.param) |
| **`remacri-4x`** | ~۳۳.۵ مگابایت | ۴× | **بافت طبیعی و سینمایی** بدون تیزشدگی مصنوعی؛ عالی برای فیلم‌های قدیمی و فشرده | گرافیک قوی (RTX 3060 / ۶ گیگ+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.param) |
| **`high-fidelity-4x`** | ~۳۳.۵ مگابایت | ۴× | **بازسازی واقع‌گرایانه** برای ویدیوهای دوربین کم‌نور یا تار | گرافیک قوی (RTX 3060 / ۶ گیگ+) | [`.bin`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.bin) · [`.param`](https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.param) |

</div>

---

## License

UpscaleStudio is open-source software licensed under the [**MIT License**](LICENSE).

### Third-Party Components

Prebuilt release packages bundle the following unmodified third-party tools:

- **FFmpeg & ffprobe** — licensed under GPL-2.0-or-later / LGPL ([ffmpeg.org](https://ffmpeg.org/)).
- **Real-ESRGAN (ncnn-vulkan)** — licensed under MIT; `realesr-animevideov3` model weights under BSD-3-Clause ([xinntao/Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN)).
- **Vazirmatn Font** — licensed under SIL OFL 1.1 ([rastikerdar/vazirmatn](https://github.com/rastikerdar/vazirmatn)).
