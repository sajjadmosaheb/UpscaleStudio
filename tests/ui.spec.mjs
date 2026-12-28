'use strict';

/**
 * UI regression tests for the Rust/Tauri shell renderer.
 *
 * Runs the real frontend (bridge.js + app.js + index.html) in Google Chrome
 * against a mocked Tauri bridge (`window.__TAURI__`), so no WebView2/Windows
 * is required. Asserts the Phase 3/5 UI behavior:
 *   - honest fast-mode labels (no "best quality" / "recommended" claim);
 *   - no compare button before a real output exists;
 *   - AI resource profiles (خودکار/کم‌مصرف/خیلی کم): switching, persistence,
 *     start payload, and the software-GPU suggestion toast (only for the
 *     `auto` profile when every GPU is a software renderer);
 *   - AI stage events: 5% announcement, dynamic "processing current frame"
 *     label, frame X/Y, live current-frame percent, elapsed timer, no
 *     "extract" label after AI starts, final encode label;
 *   - compare modal: real data URLs, drag/keyboard/Esc, OUTPUT_NOT_FOUND sets
 *     loaded=false and shows the clear error;
 *   - fallback notice and warning, cancel, error, settings persistence,
 *     native file drop, test hooks only when appInfo.e2e is true.
 *
 * Run: node tests/ui.spec.mjs     (or npm test)
 */

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import assert from 'node:assert';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.join(__dirname, '..');

let chromium;
try {
  ({ chromium } = require('playwright-core'));
} catch (_) {
  // Fallback: the old Electron sibling project vendors playwright-core.
  ({ chromium } = require(path.join(ROOT, '..', 'UpscaleStudio', 'node_modules', 'playwright-core')));
}

const FRONTEND = path.join(ROOT, 'crates', 'upscale-app', 'frontend');
const ARTIFACTS = path.join(ROOT, 'test-artifacts');
const SHOTS = path.join(ARTIFACTS, 'screenshots');
const CHROME = process.env.CHROME_PATH || '/usr/bin/google-chrome';

const FILES = {
  main: {
    path: '/videos/Sample (تست) 4s.mp4',
    name: 'Sample (تست) 4s.mp4',
    sizeBytes: 12 * 1024 * 1024,
    durationSec: 4,
    bitRate: 2500000,
    width: 1280,
    height: 720,
    rotation: 0,
    sar: '1:1',
    displayWidth: 1280,
    displayHeight: 720,
    fps: 24,
    fpsText: '24',
    videoCodec: 'h264',
    pixFmt: 'yuv420p',
    audioCodec: 'aac',
    hasAudio: true,
    frameCountEstimate: 96,
    container: 'mov,mp4,m4a,3gp,3g2,mj2',
  },
  ai: {
    path: '/videos/AI Clip.mp4',
    name: 'AI Clip.mp4',
    sizeBytes: 180 * 1024,
    durationSec: 0.75,
    bitRate: 900000,
    width: 640,
    height: 360,
    rotation: 0,
    sar: '1:1',
    displayWidth: 640,
    displayHeight: 360,
    fps: 8,
    fpsText: '8',
    videoCodec: 'h264',
    pixFmt: 'yuv420p',
    audioCodec: 'aac',
    hasAudio: true,
    frameCountEstimate: 6,
    container: 'mov,mp4,m4a,3gp,3g2,mj2',
  },
  long: {
    path: '/videos/Long Clip 16s.mp4',
    name: 'Long Clip 16s.mp4',
    sizeBytes: 480 * 1024,
    durationSec: 16.2,
    bitRate: 240000,
    width: 1280,
    height: 720,
    rotation: 0,
    sar: '1:1',
    displayWidth: 1280,
    displayHeight: 720,
    fps: 5,
    fpsText: '5',
    videoCodec: 'h264',
    pixFmt: 'yuv420p',
    audioCodec: null,
    hasAudio: false,
    frameCountEstimate: 81,
    container: 'mov,mp4,m4a,3gp,3g2,mj2',
  },
  rotated: {
    path: '/videos/Rotated 90.mp4',
    name: 'Rotated 90.mp4',
    sizeBytes: 640 * 1024,
    durationSec: 3,
    bitRate: 1200000,
    width: 1280,
    height: 720,
    rotation: 90,
    sar: '1:1',
    displayWidth: 720,
    displayHeight: 1280,
    fps: 24,
    fpsText: '24',
    videoCodec: 'h264',
    pixFmt: 'yuv420p',
    audioCodec: 'aac',
    hasAudio: true,
    frameCountEstimate: 72,
    container: 'mov,mp4,m4a,3gp,3g2,mj2',
  },
  photo1: {
    path: '/photos/Old Portrait.jpg',
    name: 'Old Portrait.jpg',
    sizeBytes: 340 * 1024,
    width: 640,
    height: 480,
    displayWidth: 640,
    displayHeight: 480,
    format: 'JPEG',
    pixFmt: 'yuvj420p',
    mediaType: 'image',
  },
  photo2: {
    path: '/photos/Product Shot.png',
    name: 'Product Shot.png',
    sizeBytes: 512 * 1024,
    width: 800,
    height: 600,
    displayWidth: 800,
    displayHeight: 600,
    format: 'PNG',
    pixFmt: 'rgb24',
    mediaType: 'image',
  },
};

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.woff2': 'font/woff2',
  '.ico': 'image/x-icon',
  '.png': 'image/png',
};

function startServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const urlPath = decodeURIComponent((req.url || '/').split('?')[0]);
      if (urlPath === '/favicon.ico') {
        res.writeHead(204);
        res.end();
        return;
      }
      const rel = urlPath === '/' ? 'index.html' : urlPath.replace(/^\/+/, '');
      const file = path.join(FRONTEND, rel);
      if (!file.startsWith(FRONTEND) || !fs.existsSync(file) || !fs.statSync(file).isFile()) {
        res.writeHead(404, { 'content-type': 'text/plain' });
        res.end('not found');
        return;
      }
      res.writeHead(200, { 'content-type': MIME[path.extname(file)] || 'application/octet-stream' });
      fs.createReadStream(file).pipe(res);
    });
    server.listen(0, '127.0.0.1', () => resolve(server));
  });
}

/** Init script that installs a mocked `window.__TAURI__` (low-level API, so bridge.js is real). */
function mockInitScript(opts) {
  const cfg = JSON.stringify(opts || {});
  return `(() => {
    const cfg = ${cfg};
    const listeners = {};
    const dropListeners = [];
    const filesByPath = {};
    for (const k of Object.keys(cfg.files || {})) filesByPath[cfg.files[k].path] = cfg.files[k];
    const m = {
      e2e: cfg.e2e !== false,
      settings: Object.assign({
        targetHeight: 1080,
        mode: 'fast',
        aiResource: 'auto',
        aiModel: 'realesr-animevideov3',
        quality: 'balanced',
        codec: 'h264',
        preserveStreams: true,
        language: 'fa',
        hwEncode: true,
        imageScale: 2,
        imageFormat: 'png',
      }, cfg.settings || {}),
      aiModels: cfg.aiModels || [
        { id: 'realesr-animevideov3', label: 'Real-ESRGAN Fast (×2)', scale: 2, builtin: true },
        { id: 'realesr-general-x4v3', label: 'Real-ESRGAN General v3 (Custom ×4)', scale: 4, builtin: false },
      ],
      hardware: cfg.hardware || {
        gpuDevices: ['NVIDIA GeForce RTX 4060'],
        primaryGpu: 'NVIDIA GeForce RTX 4060',
        isSoftwareGpu: false,
        hasHardwareGpu: true,
        hwEncoders: ['nvenc'],
        preferredEncoder: 'nvenc',
      },
      savedSettings: null,
      invocations: [],
      startCalls: [],
      cancelCalls: 0,
      compareMode: 'ok',
      startError: null,
      nextJobId: 7,
      dropListeners,
      emit(channel, payload) {
        for (const cb of (listeners[channel] || []).slice()) {
          try { cb({ event: channel, id: 1, payload }); } catch (err) { console.error(err); }
        }
      },
      drop(payload) {
        for (const cb of dropListeners.slice()) {
          try { cb({ event: 'tauri://drag-drop', id: 2, payload }); } catch (err) { console.error(err); }
        }
      },
    };
    function jpeg(w, h, bg, label) {
      const c = document.createElement('canvas');
      c.width = w; c.height = h;
      const g = c.getContext('2d');
      const grad = g.createLinearGradient(0, 0, w, h);
      grad.addColorStop(0, bg);
      grad.addColorStop(1, '#f4a261');
      g.fillStyle = grad;
      g.fillRect(0, 0, w, h);
      g.fillStyle = '#ffffff';
      g.font = 'bold 28px sans-serif';
      g.fillText(label || '', 20, 50);
      g.fillStyle = 'rgba(0,0,0,0.25)';
      for (let i = 0; i < 12; i++) g.fillRect((i * 53) % w, (i * 37) % h, 18, 18);
      return c.toDataURL('image/jpeg', 0.85);
    }
    async function invoke(cmd, args) {
      m.invocations.push({ cmd, args: args || {} });
      switch (cmd) {
        case 'get_app_info':
          return { version: '1.3.0', platform: 'linux', hasTools: true, aiAvailable: true, e2e: m.e2e };
        case 'detect_hardware':
          return Object.assign({}, m.hardware);
        case 'list_ai_models':
          return { userModelsDir: '/tmp/models', models: m.aiModels };
        case 'open_models_dir':
          return { ok: true, path: '/tmp/models' };
        case 'download_ai_model': {
          const mid = args && args.modelId;
          m.downloadedModels = (m.downloadedModels || []).concat([mid]);
          if (mid && !m.aiModels.some((x) => x.id === mid)) {
            m.aiModels.push({ id: mid, label: mid + ' (Custom ×4)', scale: 4, builtin: false });
          }
          return { ok: true, modelId: mid, models: m.aiModels.slice() };
        }
        case 'open_external_url':
          m.openedUrls = (m.openedUrls || []).concat([args && args.url]);
          return { ok: true };
        case 'get_settings':
          return Object.assign({}, m.settings);
        case 'save_settings':
          m.savedSettings = Object.assign({}, args && args.settings);
          m.settings = Object.assign({}, args && args.settings);
          return Object.assign({}, m.savedSettings);
        case 'pick_file':
          return cfg.pickPath ? { canceled: false, path: cfg.pickPath } : { canceled: true };
        case 'pick_files':
        case 'pick_image_files':
          return cfg.pickPaths
            ? { canceled: false, paths: cfg.pickPaths }
            : (cfg.pickPath ? { canceled: false, paths: [cfg.pickPath] } : { canceled: true, paths: [] });
        case 'probe_video':
        case 'probe_image': {
          const info = filesByPath[args && args.filePath];
          if (!info) return { ok: false, error: 'فایل انتخاب‌شده پیدا نشد یا قابل دسترسی نیست.', code: 'NOT_FOUND' };
          return { ok: true, info: Object.assign({}, info) };
        }
        case 'make_thumbnail':
          return { ok: true, dataUrl: jpeg(160, 90, '#0b3d66', 'thumb') };
        case 'make_compare': {
          const o = (args && args.opts) || {};
          if (m.compareMode === 'missing') return { ok: false, error: 'OUTPUT_NOT_FOUND' };
          if (m.compareMode === 'fail') return { ok: false, error: 'PREVIEW_FAILED' };
          return {
            ok: true,
            timeSec: typeof o.timeSec === 'number' ? o.timeSec : 1,
            durationSec: 4,
            width: 1920,
            height: 1080,
            before: jpeg(320, 180, '#0b3d66', 'BEFORE'),
            after: jpeg(320, 180, '#6b1450', 'AFTER'),
            outputPath: o.outputPath,
          };
        }
        case 'start_job':
          m.startCalls.push(Object.assign({}, args && args.opts));
          if (m.startError) return { ok: false, error: m.startError };
          return { ok: true, jobId: m.nextJobId };
        case 'cancel_job':
          m.cancelCalls += 1;
          return { ok: true };
        case 'reveal_path':
        case 'open_path':
          return { ok: true };
        default:
          return null;
      }
    }
    function listen(channel, cb) {
      (listeners[channel] || (listeners[channel] = [])).push(cb);
      return Promise.resolve(() => {
        listeners[channel] = (listeners[channel] || []).filter((f) => f !== cb);
      });
    }
    function onDragDropEvent(cb) {
      dropListeners.push(cb);
      return Promise.resolve(() => {
        const i = dropListeners.indexOf(cb);
        if (i >= 0) dropListeners.splice(i, 1);
      });
    }
    window.__mock = m;
    window.__TAURI__ = {
      core: { invoke },
      event: { listen },
      webview: { getCurrentWebview: () => ({ onDragDropEvent }) },
    };
  })();`;
}

const results = [];
let failed = 0;
function record(name, ok, detail) {
  results.push({ name, ok, detail: detail || '' });
  if (!ok) failed++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ' — ' + detail : ''}`);
}

async function waitState(page, pred, timeout = 8000, label = '') {
  const start = Date.now();
  for (;;) {
    const s = await page.evaluate(() => (window.__upsState ? window.__upsState() : null));
    if (s && pred(s)) return s;
    if (Date.now() - start > timeout) {
      throw new Error(`waitState timeout (${label}): ${JSON.stringify(s && { status: s.status, panels: s.panels, error: s.error, info: s.info && s.info.path, progress: s.progress, compareOpen: s.compareOpen, compareLoaded: s.compareLoaded })} toast=${await page.textContent('#toastWrap').catch(() => '?')} inv=${JSON.stringify(await page.evaluate(() => (window.__mock ? window.__mock.invocations : null)).catch(() => '?'))}`);
    }
    await page.waitForTimeout(80);
  }
}

const getState = (page) => page.evaluate(() => window.__upsState());
const emit = (page, channel, payload) => page.evaluate(([c, p]) => window.__mock.emit(c, p), [channel, payload]);

async function selectFile(page, file) {
  await page.evaluate((p) => window.__upsSelectFile(p), file.path);
  const s = await waitState(page, (st) => st.info && st.info.path === file.path && st.status === 'idle', 8000, 'select ' + file.name);
  await page.waitForFunction(() => {
    const img = document.getElementById('thumb');
    return img && img.src.startsWith('data:image/');
  }, null, { timeout: 5000 });
  return s;
}

async function shot(page, name) {
  await page.screenshot({ path: path.join(SHOTS, name) });
}

async function waitCompareImages(page) {
  await page.waitForFunction(() => {
    const b = document.getElementById('cmpBefore');
    const a = document.getElementById('cmpAfter');
    return b && a && b.complete && a.complete && b.naturalWidth > 0 && a.naturalWidth > 0;
  }, null, { timeout: 6000 });
}

async function compareDetails(page) {
  return page.evaluate(() => {
    const b = document.getElementById('cmpBefore');
    const a = document.getElementById('cmpAfter');
    const hash = (s) => {
      let h = 0;
      for (let i = 0; i < s.length; i += 53) h = (h * 31 + s.charCodeAt(i)) >>> 0;
      return h;
    };
    return {
      beforePrefix: b.src.slice(0, 22),
      afterPrefix: a.src.slice(0, 22),
      beforeHash: hash(b.src),
      afterHash: hash(a.src),
      beforeDims: [b.naturalWidth, b.naturalHeight],
      afterDims: [a.naturalWidth, a.naturalHeight],
      aspect: document.getElementById('compareStage').style.aspectRatio,
      sub: document.getElementById('compareSub').textContent,
    };
  });
}

async function openPage(browser, baseUrl, opts) {
  const context = await browser.newContext({ viewport: { width: 1180, height: 900 }, locale: 'fa-IR' });
  const page = await context.newPage();
  const errors = [];
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(`[console.error] ${msg.text()}`);
  });
  page.on('pageerror', (err) => errors.push(`[pageerror] ${err.message}`));
  await page.addInitScript(mockInitScript(Object.assign({ files: FILES }, opts)));
  await page.goto(baseUrl, { waitUntil: 'load' });
  await page.waitForFunction(() => window.__upsState || window.ups, null, { timeout: 8000 });
  await page.waitForTimeout(150);
  return { context, page, errors };
}

async function testHooksHiddenWhenNotE2E(browser, baseUrl) {
  const { context, page, errors } = await openPage(browser, baseUrl, { e2e: false });
  try {
    const hooks = await page.evaluate(() => ({
      upsTest: typeof window.upsTest,
      state: typeof window.__upsState,
      close: typeof window.__upsCloseCompare,
      ups: typeof window.ups,
    }));
    assert.strictEqual(hooks.upsTest, 'undefined');
    assert.strictEqual(hooks.state, 'undefined');
    assert.strictEqual(hooks.close, 'undefined');
    assert.strictEqual(hooks.ups, 'object');
    assert.strictEqual(await page.isDisabled('#startBtn'), true);
    assert.strictEqual(errors.length, 0, 'console errors: ' + errors.join(' | '));
    record('هوک‌های تست فقط با appInfo.e2e=true در دسترس‌اند؛ حالت عادی upsTest/__upsState ندارد', true);
  } finally {
    await context.close();
  }
}

async function testMainFlow(browser, baseUrl) {
  const { context, page, errors } = await openPage(browser, baseUrl, {});
  try {
    const m = (fn) => page.evaluate(fn);

    // --- ۱. نمایش اولیه و برچسب صادقانه حالت سریع ---
    let s = await getState(page);
    assert.strictEqual(s.status, 'idle');
    assert.strictEqual(s.panels.idle, true);
    assert.strictEqual(s.info, null);
    assert.strictEqual(await page.isDisabled('#startBtn'), true);
    const modeText = await page.locator('#modeGroup').innerText();
    assert.ok(modeText.includes('بهبود سریع فیلتری (بدون هوش مصنوعی)'), 'honest fast label: ' + modeText);
    assert.ok(modeText.includes('جزئیات جدید نمی‌سازد'), 'honest description: ' + modeText);
    assert.ok(!modeText.includes('بهترین کیفیت'), 'misleading title must be gone');
    assert.ok(!modeText.includes('سریع و پیشنهادی'), 'misleading badge must be gone');
    assert.ok(modeText.includes('خیلی سریع'), 'fast mode badge: ' + modeText);
    assert.ok(modeText.includes('بازسازی هوشمند'), 'smart middle mode present: ' + modeText);
    await shot(page, '01-welcome.png');
    record('نمایش اولیه + برچسب صادقانهٔ حالت سریع: «بهبود سریع فیلتری (بدون هوش مصنوعی)» و «جزئیات جدید نمی‌سازد»', true);

    // --- ۲. انتخاب فایل، تامبنیل، و نبود دکمهٔ مقایسه پیش از خروجی ---
    s = await selectFile(page, FILES.main);
    assert.strictEqual(s.info.name, 'Sample (تست) 4s.mp4');
    const chipsText = await page.textContent('#fileChips');
    assert.ok(chipsText.includes('۱۲۸۰×۷۲۰') && chipsText.includes('AAC'), 'chips: ' + chipsText);
    const targetNote = await page.textContent('#targetNote');
    assert.ok(targetNote.includes('۱۹۲۰×۱۰۸۰'), 'targetNote: ' + targetNote);
    const earlyCompareCount = await page.locator('#fileView #compareBtn').count();
    const compareVisibleEarly = await page.isVisible('#compareBtn');
    assert.strictEqual(earlyCompareCount, 0);
    assert.strictEqual(compareVisibleEarly, false);
    assert.strictEqual(s.startDisabled, false);
    await shot(page, '02-file-selected.png');
    record('انتخاب فایل (نام فارسی/فاصله): probe، چیپ‌ها، تامبنیل و هدف ۱۹۲۰×۱۰۸۰؛ دکمه مقایسه پیش از خروجی وجود ندارد', true);

    // --- ۳. پروفایل‌های مصرف منابع هوش مصنوعی ---
    await selectFile(page, FILES.long);
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.waitForTimeout(200);
    s = await getState(page);
    assert.strictEqual(await page.isVisible('#aiOptions'), true);
    assert.ok(s.aiHintText.includes('Vulkan') && s.aiHintText.includes('کم‌مصرف'), 'hint: ' + s.aiHintText);
    assert.strictEqual(await page.isDisabled('#startBtn'), false, 'no model policy may block start');
    // «خیلی کم» → tile 128 و 1:1:1 (در هسته اعمال می‌شود)
    await page.click('#aiResourceGroup .seg-btn[data-value="eco"]');
    await page.waitForTimeout(150);
    s = await getState(page);
    assert.strictEqual(s.settings.aiResource, 'eco');
    assert.strictEqual(s.aiResource, 'eco');
    const activeRes = await page.evaluate(() => document.querySelector('#aiResourceGroup .seg-btn.active')?.dataset.value);
    assert.strictEqual(activeRes, 'eco');
    await shot(page, '03-ai-resource-eco.png');
    record('پروفایل مصرف منابع: «خیلی کم» انتخاب شد (tile ۱۲۸ و تردهای 1:1:1 در هسته)؛ دکمهٔ شروع هرگز به‌خاطر سیاست مدل بلاک نمی‌شود', true, s.aiHintText);

    // سایر پروفایل‌ها
    await page.click('#aiResourceGroup .seg-btn[data-value="light"]');
    await page.waitForTimeout(120);
    assert.strictEqual((await getState(page)).settings.aiResource, 'light');
    await page.click('#aiResourceGroup .seg-btn[data-value="auto"]');
    await page.waitForTimeout(120);
    s = await getState(page);
    assert.strictEqual(s.settings.aiResource, 'auto');
    assert.strictEqual(await page.isDisabled('#startBtn'), false);

    // --- ۴. ذخیره تنظیمات ---
    await selectFile(page, FILES.main);
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.click('#aiResourceGroup .seg-btn[data-value="auto"]');
    await page.click('#resGroup .seg-btn[data-value="1080"]');
    await page.click('#qualityGroup .seg-btn[data-value="balanced"]');
    await page.waitForTimeout(400);
    const saved = await page.evaluate(() => window.__mock.savedSettings);
    assert.deepStrictEqual(saved, {
      targetHeight: 1080,
      mode: 'ai',
      aiResource: 'auto',
      aiModel: 'realesr-animevideov3',
      quality: 'balanced',
      codec: 'h264',
      preserveStreams: true,
      language: 'fa',
      hwEncode: true,
      imageScale: 2,
      imageFormat: 'png',
    });
    record('ذخیرهٔ تنظیمات: save_settings با مقادیر 1080p / ai / auto / balanced فراخوانی شد', true, JSON.stringify(saved));

    // --- ۵. شبیه‌سازی پیشرفت AI و تایمر سپری‌شده ---
    await selectFile(page, FILES.ai);
    if ((await getState(page)).settings.mode !== 'ai') await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.click('#aiResourceGroup .seg-btn[data-value="auto"]');
    await page.waitForTimeout(120);
    await page.evaluate(() => { window.__mock.startCalls = []; });
    await page.click('#startBtn');
    s = await waitState(page, (st) => st.status === 'busy' && st.panels.busy, 5000, 'ai busy');
    const startOpts = await page.evaluate(() => window.__mock.startCalls[0]);
    assert.deepStrictEqual(startOpts, {
      inputPath: FILES.ai.path,
      targetHeight: 1080,
      mode: 'ai',
      aiResource: 'auto',
      aiModel: 'realesr-animevideov3',
      quality: 'balanced',
      codec: 'h264',
      preserveStreams: true,
      hwEncode: true,
    });
    assert.strictEqual(s.startDisabled, true);
    assert.ok(await page.evaluate(() => document.body.classList.contains('is-busy')));
    // extract at 2%
    await emit(page, 'job:progress', { jobId: 7, percent: 2, stage: 'extract', mode: 'ai' });
    s = await getState(page);
    assert.ok(s.stageLabel.includes('استخراج فریم‌ها'), 'extract label: ' + s.stageLabel);
    assert.strictEqual(s.percentLabel, '۲٪');
    // AI stage announcement at 5%
    await emit(page, 'job:progress', {
      jobId: 7, percent: 5, stage: 'ai', framesDone: 0, framesTotal: 6,
      activeFramePercent: 0, activePercent: 0, mode: 'ai', speed: null, etaSeconds: null,
    });
    s = await getState(page);
    assert.ok(s.stageLabel.includes('استخراج اولیه تمام شد'), 'AI starting label: ' + s.stageLabel);
    assert.ok(s.stageSub.includes('آماده‌سازی مدل'), 'AI starting sub: ' + s.stageSub);
    assert.ok(s.busyStats.includes('فریم ۰ از ۶'), 'frame count: ' + s.busyStats);
    assert.ok(!s.busyStats.includes('سرعت'), 'no fake speed in AI mode: ' + s.busyStats);
    assert.strictEqual(s.percentLabel, '۵٪');
    // First active frame percent > 0 (before any completed frame)
    await emit(page, 'job:progress', {
      jobId: 7, percent: 6.05, stage: 'ai', framesDone: 0, framesTotal: 6,
      activeFramePercent: 12.5, activePercent: 12.5, mode: 'ai', etaSeconds: 8,
    });
    s = await getState(page);
    assert.ok(s.stageLabel.includes('در حال بازسازی فریم‌ها'), 'AI active label: ' + s.stageLabel);
    assert.ok(s.stageSub.includes('پردازش فریم جاری'), 'AI active sub: ' + s.stageSub);
    assert.ok(s.busyStats.includes('فریم ۰ از ۶'), 'frame count 0/6: ' + s.busyStats);
    assert.ok(s.busyStats.includes('فریم جاری ۱۳٪'), 'active percent 12.5 → 13: ' + s.busyStats);
    assert.ok(s.busyStats.includes('باقی‌مانده'), 'eta text: ' + s.busyStats);
    // Late extract event must be ignored
    await emit(page, 'job:progress', { jobId: 7, percent: 1, stage: 'extract', mode: 'ai' });
    s = await getState(page);
    assert.strictEqual(s.progress.stage, 'ai', 'late extract must be ignored: ' + JSON.stringify(s.progress));
    assert.ok(s.stageLabel.includes('در حال بازسازی فریم‌ها'), 'label must not revert to extract: ' + s.stageLabel);
    // Elapsed timer advances without new progress events
    const stats1 = s.busyStats;
    assert.ok(stats1.includes('زمان سپری‌شده'), 'elapsed timer hidden: ' + stats1);
    const elapsed1 = (stats1.match(/زمان سپری‌شده\s*([۰-۹]+:[۰-۹]{2})/) || [])[1];
    assert.ok(elapsed1, 'elapsed time format: ' + stats1);
    await page.waitForTimeout(1250);
    s = await getState(page);
    const elapsed2 = (s.busyStats.match(/زمان سپری‌شده\s*([۰-۹]+:[۰-۹]{2})/) || [])[1];
    assert.ok(elapsed2 && elapsed2 !== elapsed1, `elapsed timer must advance (${elapsed1} → ${elapsed2}): ${s.busyStats}`);
    // Completed frame increases; current-frame percent continues
    await emit(page, 'job:progress', {
      jobId: 7, percent: 40, stage: 'ai', framesDone: 2, framesTotal: 6,
      activeFramePercent: 60, activePercent: 60, mode: 'ai', etaSeconds: 4,
    });
    s = await getState(page);
    assert.ok(s.busyStats.includes('فریم ۲ از ۶'), 'frame 2/6: ' + s.busyStats);
    assert.ok(s.busyStats.includes('فریم جاری ۶۰٪'), 'active 60%: ' + s.busyStats);
    assert.strictEqual(s.percentLabel, '۴۰٪');
    await shot(page, '06-ai-progress.png');
    // Final encode stage for AI mode
    await emit(page, 'job:progress', { jobId: 7, percent: 92, stage: 'encode', mode: 'ai', speed: 12.5, etaSeconds: 1 });
    s = await getState(page);
    assert.ok(s.stageLabel.includes('کدگذاری نهایی'), 'AI encode label: ' + s.stageLabel);
    assert.ok(s.busyStats.includes('زمان سپری‌شده'), 'timer still visible in encode: ' + s.busyStats);
    record('پیشرفت AI: مرحلهٔ extract → ai@5٪ → فریم جاری>0 → فریم ۲ از ۶ → encode؛ نادیده‌گرفتن extract دیرهنگام؛ تایمر سپری‌شده جلو رفت', true,
      `elapsed ${elapsed1} → ${elapsed2} | ${stats1}`);

    // --- ۶. پایان موفق AI و مقایسهٔ واقعی ---
    const aiDone = {
      jobId: 7, status: 'done',
      outputPath: '/out/AI Clip_enhanced_1080p.mp4',
      outWidth: 1920, outHeight: 1080, sizeBytes: 2.5 * 1024 * 1024, elapsedMs: 5200,
      mode: 'ai', targetHeight: 1080, quality: 'balanced', fallback: false,
      framesProcessed: 6, aiStats: { frames: 6, batches: 1 },
    };
    await emit(page, 'job:done', aiDone);
    s = await waitState(page, (st) => st.status === 'done' && st.panels.done, 4000, 'ai done');
    assert.strictEqual(s.result.outputPath, aiDone.outputPath);
    assert.strictEqual(s.result.framesProcessed, 6);
    assert.strictEqual(await page.evaluate(() => document.body.classList.contains('is-busy')), false);
    assert.strictEqual(await page.textContent('#doneName'), 'AI Clip_enhanced_1080p.mp4');
    const doneChips = await page.textContent('#resultChips');
    assert.ok(doneChips.includes('۱۹۲۰×۱۰۸۰') && doneChips.includes('هوش مصنوعی Real-ESRGAN'), 'done chips: ' + doneChips);
    assert.strictEqual(await page.isVisible('#compareBtn'), true);
    assert.strictEqual(await page.isVisible('#busyPanel'), false);
    await shot(page, '07-ai-done.png');

    // توست پیشنهاد پروفایل: پرچم خودکار + تمام GPUها رندر نرم‌افزاری (llvmpipe)
    await emit(page, 'job:done', { ...aiDone, aiStats: { frames: 6, batches: 1, gpuDevices: ['llvmpipe (LLVM 17.0.2, 256 bits)'] } });
    await page.waitForTimeout(300);
    const suggestToast = await page.textContent('#toastWrap');
    assert.ok(suggestToast.includes('کم‌مصرف') && suggestToast.includes('مصرف منابع'), 'software-GPU suggestion toast: ' + suggestToast);
    record('توست پیشنهاد: پایان AI با پروفایل «خودکار» و GPU نرم‌افزاری (llvmpipe) → پیشنهاد پروفایل کم‌مصرف', true);
    // GPU واقعی → توستی نمایش داده نمی‌شود
    await page.evaluate(() => { document.getElementById('toastWrap').innerHTML = ''; });
    await emit(page, 'job:done', { ...aiDone, aiStats: { frames: 6, batches: 1, gpuDevices: ['NVIDIA GeForce RTX 3060'] } });
    await page.waitForTimeout(300);
    assert.strictEqual((await page.textContent('#toastWrap')).trim(), '', 'no suggestion for a real GPU');
    // پروفایل صریح → هرگز توست پیشنهاد
    await page.click('#againBtn');
    await waitState(page, (st) => st.status === 'idle' && st.panels.idle, 3000, 'idle before profile toast');
    await selectFile(page, FILES.ai);
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.click('#aiResourceGroup .seg-btn[data-value="eco"]');
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy', 3000, 'eco busy');
    await emit(page, 'job:done', { ...aiDone, jobId: 9, aiStats: { frames: 6, batches: 1, gpuDevices: ['llvmpipe (LLVM 17.0.2, 256 bits)'] } });
    await waitState(page, (st) => st.status === 'done' && st.panels.done, 3000, 'eco done');
    await page.waitForTimeout(300);
    assert.strictEqual((await page.textContent('#toastWrap')).trim(), '', 'no suggestion when an explicit profile is set');
    record('توست پیشنهاد فقط برای پروفایل «خودکار» نمایش داده می‌شود؛ GPU واقعی یا پروفایل صریح → بدون توست', true);

    // compare OK
    await page.click('#compareBtn');
    s = await waitState(page, (st) => st.compareOpen && st.compareLoaded, 5000, 'compare ok');
    assert.strictEqual(s.compareErrorVisible, false);
    assert.ok(s.compareSub.includes('خروجی هوش مصنوعی') && s.compareSub.includes('ثانیه'), 'compare sub: ' + s.compareSub);
    await waitCompareImages(page);
    const cmp = await compareDetails(page);
    assert.ok(cmp.beforePrefix.startsWith('data:image/jpeg') && cmp.afterPrefix.startsWith('data:image/jpeg'));
    assert.deepStrictEqual(cmp.beforeDims, [320, 180]);
    assert.deepStrictEqual(cmp.afterDims, [320, 180]);
    assert.strictEqual(cmp.aspect, '1920 / 1080');
    assert.notStrictEqual(cmp.beforeHash, cmp.afterHash);
    await shot(page, '08-compare.png');

    const box = await page.locator('#compareStage').boundingBox();
    await page.mouse.move(box.x + box.width * 0.5, box.y + box.height * 0.5);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.5, { steps: 6 });
    await page.mouse.up();
    s = await getState(page);
    assert.ok(Math.abs(s.compareP - 20) <= 3, 'drag position: ' + s.compareP);
    await page.focus('#cmpDivider');
    const beforeKey = s.compareP;
    await page.keyboard.press('ArrowRight');
    const afterKey = (await getState(page)).compareP;
    assert.ok(afterKey > beforeKey, `keyboard slider ${beforeKey} → ${afterKey}`);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(150);
    s = await getState(page);
    assert.strictEqual(s.compareOpen, false, 'Esc must close compare');
    record('پایان AI: پنل نتیجه/چیپ‌ها؛ مقایسه از خروجی واقعی با data URL، نسبت 1920/1080، درگ، کلید جهت‌دار و Esc', true,
      `compareSub="${cmp.sub}"`

    );

    // compare OUTPUT_NOT_FOUND → compare.loaded must stay false
    await page.evaluate(() => { window.__mock.compareMode = 'missing'; });
    await page.click('#compareBtn');
    s = await waitState(page, (st) => st.compareOpen && st.compareErrorVisible, 4000, 'compare missing');
    assert.strictEqual(s.compareErrorVisible, true);
    assert.strictEqual(s.compareLoaded, false, 'compare.loaded must not become true on error');
    assert.ok(s.compareErrorText.includes('فایل خروجی پیدا نشد'), 'missing output error: ' + s.compareErrorText);
    assert.ok(s.compareSub.includes('در دسترس نیست'), 'missing output sub: ' + s.compareSub);
    // Dragging while error must not move the slider (loaded=false).
    const stageBox = await page.locator('#compareStage').boundingBox();
    await page.mouse.move(stageBox.x + 20, stageBox.y + stageBox.height / 2);
    await page.mouse.down();
    await page.mouse.move(stageBox.x + stageBox.width - 20, stageBox.y + stageBox.height / 2, { steps: 3 });
    await page.mouse.up();
    s = await getState(page);
    assert.strictEqual(s.compareP, 50, 'slider must be inactive after compare error');
    await shot(page, '09-compare-missing-output.png');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(150);
    assert.strictEqual((await getState(page)).compareOpen, false);
    await page.evaluate(() => { window.__mock.compareMode = 'ok'; });
    record('خطای مقایسه (OUTPUT_NOT_FOUND): compare.loaded=false ماند، اسلایدر غیرفعال، پیام واضح «فایل خروجی پیدا نشد» و Esc', true);

    // --- ۷. fallback خودکار AI → سریع ---
    await page.click('#againBtn');
    s = await waitState(page, (st) => st.status === 'idle' && !st.info && st.panels.idle, 3000, 'again');
    assert.strictEqual(await page.isVisible('#compareBtn'), false);
    await selectFile(page, FILES.ai);
    if ((await getState(page)).settings.mode !== 'ai') await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.click('#aiResourceGroup .seg-btn[data-value="auto"]');
    await page.evaluate(() => { window.__mock.nextJobId = 8; });
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy', 3000, 'fallback busy');
    await emit(page, 'job:progress', { jobId: 8, percent: 5, stage: 'ai', framesDone: 0, framesTotal: 6, activeFramePercent: 0, mode: 'ai' });
    await emit(page, 'job:notice', { type: 'ai_fallback', detail: 'realesrgan exit code 1' });
    s = await getState(page);
    assert.strictEqual(s.noticeVisible, true);
    assert.ok(s.noticeText.includes('بهبود سریع فیلتری (بدون هوش مصنوعی)') && s.noticeText.includes('خودکار'), 'fallback notice: ' + s.noticeText);
    await emit(page, 'job:progress', { jobId: 8, percent: 0, stage: 'encode', mode: 'fast', fallback: true, speed: null, etaSeconds: null });
    s = await getState(page);
    assert.ok(s.stageLabel.includes('پردازش و ارتقای ویدیو'), 'fallback fast label: ' + s.stageLabel);
    await shot(page, '10-ai-fallback-progress.png');
    await emit(page, 'job:done', {
      jobId: 8, status: 'done',
      outputPath: '/out/AI Clip_enhanced_1080p.mp4',
      outWidth: 1920, outHeight: 1080, sizeBytes: 1.8 * 1024 * 1024, elapsedMs: 2100,
      mode: 'fast', targetHeight: 1080, quality: 'balanced', fallback: true,
    });
    s = await waitState(page, (st) => st.status === 'done', 4000, 'fallback done');
    assert.strictEqual(s.result.mode, 'fast');
    assert.strictEqual(s.result.fallback, true);
    const fbChips = await page.textContent('#resultChips');
    assert.ok(fbChips.includes('جایگزین خودکار از حالت هوش مصنوعی'), 'fallback chip: ' + fbChips);
    assert.ok(fbChips.includes('بهبود سریع فیلتری (بدون هوش مصنوعی)'), 'honest fallback mode label: ' + fbChips);
    // compare for fallback result uses the explicit fallback label
    await page.click('#compareBtn');
    s = await waitState(page, (st) => st.compareOpen && st.compareLoaded, 4000, 'fallback compare');
    assert.ok(s.compareSub.includes('جایگزین خودکار هوش مصنوعی'), 'fallback compare label: ' + s.compareSub);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(120);
    await shot(page, '11-ai-fallback-done.png');
    record('fallback خودکار AI→سریع: اعلان صادقانه، برچسب سریع، چیپ «جایگزین خودکار» و برچسب مقایسهٔ جایگزین', true);

    // --- ۸. لغو پردازش ---
    await page.click('#againBtn');
    await waitState(page, (st) => st.status === 'idle' && !st.info, 3000, 'again 2');
    await selectFile(page, FILES.main);
    await page.click('#modeGroup .mode-option[data-mode="fast"]');
    await page.click('#resGroup .seg-btn[data-value="2160"]');
    await page.click('#qualityGroup .seg-btn[data-value="max"]');
    await page.evaluate(() => { window.__mock.nextJobId = 9; });
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy' && st.panels.busy, 3000, 'cancel busy');
    // Deep-clone login: while busy, settings must be locked (updateSetting returns early) and UI locked
    assert.strictEqual(await page.evaluate(() => document.body.classList.contains('is-busy')), true);
    await page.click('#cancelBtn');
    s = await getState(page);
    assert.strictEqual(await page.evaluate(() => window.__mock.cancelCalls), 1);
    assert.strictEqual(await page.isDisabled('#cancelBtn'), true);
    assert.strictEqual(await page.textContent('#cancelBtn'), 'در حال لغو…');
    await emit(page, 'job:done', { jobId: 9, status: 'cancelled' });
    s = await waitState(page, (st) => st.status === 'idle' && st.panels.idle, 4000, 'cancelled');
    assert.strictEqual(s.result, null);
    assert.strictEqual(await page.evaluate(() => document.body.classList.contains('is-busy')), false);
    assert.strictEqual(await page.isVisible('#compareBtn'), false);
    assert.strictEqual(await page.isEnabled('#cancelBtn'), true);
    assert.strictEqual(await page.textContent('#cancelBtn'), 'لغو پردازش');
    assert.strictEqual(await page.isEnabled('#startBtn'), true);
    // Busy timer stopped: busyStats should not keep updating after cancel (panel hidden; check internal after 1.2s unchanged)
    const afterCancel = await getState(page);
    await page.waitForTimeout(1200);
    const afterWait = await getState(page);
    assert.strictEqual(afterWait.busyStats, afterCancel.busyStats, 'elapsed timer must stop after cancel');
    record('لغو پردازش: cancel_job فراخوانی شد، دکمه «در حال لغو…»، رویداد cancelled → حالت آماده، تایمر متوقف و دکمه‌ها بازنشانی شدند', true);

    // --- ۹. خطا: BUSY از start_job و خطای job ---
    await page.evaluate(() => { window.__mock.startError = 'BUSY'; });
    await page.click('#startBtn');
    s = await waitState(page, (st) => st.status === 'error' && st.panels.error, 3000, 'start BUSY');
    assert.strictEqual(await page.textContent('#errorText'), 'یک پردازش دیگر در حال اجراست.');
    assert.strictEqual(typeof s.error.error, 'string');
    await page.evaluate(() => { window.__mock.startError = null; });
    await page.click('#retryBtn');
    s = await waitState(page, (st) => st.status === 'busy', 3000, 'retry busy');
    await emit(page, 'job:done', {
      jobId: 7, status: 'error', errorCode: 'ENCODE_FAILED',
      error: 'پردازش ویدیو با خطا مواجه شد. مطمئن شوید فضای کافی دیسک وجود دارد.',
      detail: 'ffmpeg exit 1',
    });
    s = await waitState(page, (st) => st.status === 'error' && st.panels.error, 3000, 'job error');
    const errText = await page.textContent('#errorText');
    assert.ok(errText.includes('پردازش ویدیو با خطا مواجه شد'), 'error text: ' + errText);
    assert.strictEqual(await page.isVisible('#compareBtn'), false);
    await shot(page, '12-job-error.png');
    assert.strictEqual((await getState(page)).progress.stage, 'encode');
    // elapsed timer cleared on error: busyStats must not keep changing
    const err1 = (await getState(page)).busyStats;
    await page.waitForTimeout(1200);
    const err2 = (await getState(page)).busyStats;
    assert.strictEqual(err1, err2, 'elapsed timer must stop after error');
    await page.click('#retryBtn');
    await waitState(page, (st) => st.status === 'busy', 3000, 'retry after error');
    await page.click('#cancelBtn');
    await emit(page, 'job:done', { jobId: 7, status: 'cancelled' });
    await waitState(page, (st) => st.status === 'idle', 3000, 'cleanup cancel');
    record('خطاها: پاسخ BUSY از start_job و خطای job با پنل خطا/متن فارسی؛ تایمر پس از خطا متوقف و «تلاش دوباره» کار می‌کند', true);

    // --- ۱۰. ویرایش تنظیمات در حالت عادی + Drag & Drop بومی ---
    await selectFile(page, FILES.main);
    await page.evaluate(() => { window.__mock.startCalls = []; });
    await page.evaluate(() => window.__mock.drop({ type: 'enter', paths: [] }));
    assert.strictEqual(await page.evaluate(() => document.getElementById('dropCard').classList.contains('dragover')), true);
    await page.evaluate(() => window.__mock.drop({ type: 'leave' }));
    assert.strictEqual(await page.evaluate(() => document.getElementById('dropCard').classList.contains('dragover')), false);
    await page.evaluate(() => window.__mock.drop({ type: 'enter', paths: [] }));
    await page.evaluate((p) => window.__mock.drop({ type: 'drop', paths: [p] }), FILES.ai.path);
    s = await waitState(page, (st) => st.info && st.info.path === FILES.ai.path && st.status === 'idle', 3000, 'drop select');
    assert.strictEqual(s.info.name, 'AI Clip.mp4');
    assert.strictEqual(await page.evaluate(() => document.getElementById('dropCard').classList.contains('dragover')), false);
    // Unknown dropped path: toast error, no crash
    await page.evaluate(() => window.__mock.drop({ type: 'drop', paths: ['/videos/unknown.mp4'] }));
    await page.waitForTimeout(200);
    assert.ok((await page.textContent('#toastWrap')).includes('فایل انتخاب‌شده پیدا نشد'), 'unknown path toast');
    record('Drag & Drop بومی Tauri (onFileDrop): کلاس dragover روی enter/leave، انتخاب فایل در drop و پیام خطای مسیر نامعتبر', true);

    // --- ۱۱. بدون خطای کنسول/صفحه ---
    assert.deepStrictEqual(errors, [], 'console errors: ' + errors.join(' | '));
    record('بدون خطای کنسول یا pageerror در کل جریان', true);
  } finally {
    await context.close();
  }
}

async function testSettingsPersistence(browser, baseUrl) {
  const saved = {
    targetHeight: 1440,
    mode: 'ai',
    aiResource: 'light',
    aiModel: 'realesr-animevideov3',
    quality: 'max',
    codec: 'h265',
    preserveStreams: false,
    language: 'fa',
    hwEncode: false,
    imageScale: 4,
    imageFormat: 'webp',
  };
  const { context, page, errors } = await openPage(browser, baseUrl, { settings: saved });
  try {
    const s = await waitState(page, (st) => st.status === 'idle', 5000, 'persist load');
    assert.deepStrictEqual(s.settings, saved, 'settings restored from get_settings');
    const active = await page.evaluate(() => ({
      res: document.querySelector('#resGroup .seg-btn.active')?.dataset.value,
      quality: document.querySelector('#qualityGroup .seg-btn.active')?.dataset.value,
      mode: document.querySelector('#modeGroup .mode-option.active')?.dataset.mode,
      resource: document.querySelector('#aiResourceGroup .seg-btn.active')?.dataset.value,
    }));
    assert.deepStrictEqual(active, { res: '1440', quality: 'max', mode: 'ai', resource: 'light' });
    assert.strictEqual(await page.isVisible('#aiOptions'), true);
    assert.strictEqual(errors.length, 0, errors.join(' | '));
    record('بازیابی تنظیمات ذخیره‌شده: 1440p / max / ai / پروفایل کم‌مصرف در UI اعمال شد و گزینه‌های مصرف منابع نمایان است', true);
  } finally {
    await context.close();
  }
}

async function testV11Features(browser, baseUrl) {
  const { context, page, errors } = await openPage(browser, baseUrl, { files: FILES });
  try {
    await waitState(page, (st) => st.status === 'idle' && st.hardware !== null, 5000, 'v1.1 hardware');

    // 1. Hardware detection badge & HW encode toggle
    const hwText = await page.textContent('#hwGpuText');
    assert.ok(hwText.includes('NVIDIA GeForce RTX 4060'), 'GPU name shown: ' + hwText);
    const encText = await page.textContent('#hwEncodeText');
    assert.ok(encText.includes('NVENC'), 'NVENC shown: ' + encText);
    assert.strictEqual(await page.isChecked('#hwEncodeToggle'), true);
    record('v1.1 تشخیص سخت‌افزار قبل از شروع: نمایش GPU و کدگذاری سخت‌افزاری NVENC', true, hwText);

    // 2. Bilingual FA <-> EN switcher
    await page.click('#langGroup .lang-btn[data-lang="en"]');
    await page.waitForTimeout(200);
    const enCheck = await page.evaluate(() => ({
      lang: document.documentElement.lang,
      dir: document.documentElement.dir,
      startText: document.getElementById('startBtnText')?.textContent,
    }));
    assert.strictEqual(enCheck.lang, 'en');
    assert.strictEqual(enCheck.dir, 'ltr');
    assert.strictEqual(enCheck.startText, 'Start Upscaling');
    await shot(page, '13-english-ltr.png');
    await page.click('#langGroup .lang-btn[data-lang="fa"]');
    await page.waitForTimeout(200);
    assert.strictEqual(await page.evaluate(() => document.documentElement.dir), 'rtl');
    record('v1.1 دوزبانه FA/EN: تغییر زبان به انگلیسی (LTR) و بازگشت به فارسی (RTL)', true);

    // 3. Time Trim validation & payload
    await selectFile(page, FILES.main);
    await page.fill('#trimStart', '0:03');
    await page.fill('#trimEnd', '0:01');
    await page.waitForTimeout(100);
    assert.strictEqual(await page.isDisabled('#startBtn'), true, 'invalid trim disables start');
    await page.fill('#trimStart', '0:01');
    await page.fill('#trimEnd', '0:03');
    await page.waitForTimeout(100);
    assert.strictEqual(await page.isDisabled('#startBtn'), false, 'valid trim enables start');
    await page.evaluate(() => { window.__mock.startCalls = []; });
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy', 5000, 'trim busy');
    const trimCall = await page.evaluate(() => window.__mock.startCalls[0]);
    assert.strictEqual(trimCall.trimStartSec, 1);
    assert.strictEqual(trimCall.trimEndSec, 3);
    await page.evaluate(() => window.__mock.emit('job:done', {
      jobId: 7, status: 'done', outputPath: '/videos/out_trim.mp4',
      outWidth: 1920, outHeight: 1080, sizeBytes: 1200000, elapsedMs: 1200,
      mode: 'fast', targetHeight: 1080, quality: 'balanced', fallback: false, encoderUsed: 'h264_nvenc',
    }));
    await waitState(page, (st) => st.status === 'done', 5000, 'trim done');
    const resultChipsText = await page.textContent('#resultChips');
    assert.ok(resultChipsText.includes('NVENC'), 'encoder chip displayed: ' + resultChipsText);
    record('v1.1 برش زمانی (Trim) + چیپ کدک سخت‌افزاری NVENC', true);

    // 4. Batch Queue (multi-file drop & sequential execution)
    await page.evaluate((paths) => window.__mock.drop({ type: 'drop', paths }), [FILES.main.path, FILES.ai.path]);
    await waitState(page, (st) => st.queueLength === 2, 5000, 'queue loaded');
    assert.strictEqual(await page.isVisible('#queuePanel'), true, 'queue panel visible');
    await shot(page, '14-batch-queue.png');
    await page.evaluate(() => { window.__mock.startCalls = []; });
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy' && st.queueStatuses[0] === 'running', 5000, 'queue item 1 running');
    await page.evaluate(() => window.__mock.emit('job:done', {
      jobId: 7, status: 'done', outputPath: '/videos/out1.mp4',
      outWidth: 1920, outHeight: 1080, sizeBytes: 1000000, elapsedMs: 1000,
      mode: 'fast', targetHeight: 1080, quality: 'balanced', fallback: false, encoderUsed: 'h264_nvenc',
    }));
    await waitState(page, (st) => st.status === 'busy' && st.queueStatuses[0] === 'done' && st.queueStatuses[1] === 'running', 5000, 'queue item 2 running');
    await page.evaluate(() => window.__mock.emit('job:done', {
      jobId: 7, status: 'done', outputPath: '/videos/out2.mp4',
      outWidth: 1920, outHeight: 1080, sizeBytes: 900000, elapsedMs: 900,
      mode: 'fast', targetHeight: 1080, quality: 'balanced', fallback: false, encoderUsed: 'h264_nvenc',
    }));
    const finalQ = await waitState(page, (st) => st.status === 'done', 5000, 'queue done');
    assert.deepStrictEqual(finalQ.queueStatuses, ['done', 'done']);
    assert.strictEqual(await page.evaluate(() => window.__mock.startCalls.length), 2);
    record('v1.1 صف پردازش دسته‌ای (Batch Queue): پردازش متوالی ۲ ویدیو بدون خطا', true);

    // 5. v1.2 Codec selector (H.265 / AV1), Modular AI model picker, and Compare 2.0 (Zoom + Seek)
    await page.click('#codecGroup .seg-btn[data-value="h265"]');
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.selectOption('#aiModelSelect', 'realesr-general-x4v3');
    await page.waitForTimeout(120);
    const v12State = await getState(page);
    assert.strictEqual(v12State.settings.codec, 'h265');
    assert.strictEqual(v12State.settings.aiModel, 'realesr-general-x4v3');
    await page.click('#compareBtn');
    await waitState(page, (st) => st.compareOpen && st.compareLoaded, 5000, 'compare 2.0 open');
    await page.click('#cmpZoomGroup .zoom-btn[data-zoom="2"]');
    assert.strictEqual((await getState(page)).compareZoom, 2);
    await page.click('#cmpZoomGroup .zoom-btn[data-zoom="4"]');
    assert.strictEqual((await getState(page)).compareZoom, 4);
    await page.evaluate(() => {
      const sl = document.getElementById('cmpTimeSlider');
      sl.value = '3';
      sl.dispatchEvent(new Event('change'));
    });
    await page.waitForTimeout(200);
    const subAfterSeek = await page.textContent('#compareSub');
    assert.ok(subAfterSeek.includes('۳') || subAfterSeek.includes('3'), 'seek updated compareSub: ' + subAfterSeek);
    await page.keyboard.press('Escape');
    // 6. v1.2 Smart middle mode + Direct in-app Model Download + Escape
    await page.click('#modeGroup .mode-option[data-mode="smart"]');
    await page.waitForTimeout(100);
    assert.strictEqual((await getState(page)).settings.mode, 'smart', 'smart mode selected');
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.click('#modelGuideBtn');
    await page.waitForTimeout(380);
    assert.strictEqual(await page.isVisible('#modelsModal'), true, 'model guide modal visible');
    const cardCount = await page.locator('#modelsGuideList .model-card').count();
    assert.strictEqual(cardCount, 6, 'expected 6 recommended model cards');
    await shot(page, '15-model-guide.png');
    await page.locator('#modelsGuideList [data-download-model]').first().click();
    await page.waitForTimeout(150);
    const dlList = await page.evaluate(() => window.__mock.downloadedModels || []);
    assert.ok(dlList.length >= 1, 'direct model download invoked');
    assert.strictEqual((await getState(page)).settings.aiModel, dlList[0], 'downloaded model auto-selected');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(100);
    assert.strictEqual(await page.isVisible('#modelsModal'), false, 'model guide closed on Escape');
    assert.deepStrictEqual(errors, [], 'v1.1/v1.2 console errors: ' + errors.join(' | '));
    record('v1.2 حالت میانی Smart + دانلود مستقیم مدل در پوشه models + کدک H.265/AV1 + مقایسه ۲.۰', true);

    // 7. v1.3 Video | Photo Tab Switcher + Image Upscaling Workflow
    await page.click('#mediaTabGroup .media-tab[data-tab="image"]');
    await page.waitForTimeout(150);
    let imgS = await getState(page);
    assert.strictEqual(imgS.mediaTab, 'image');
    assert.strictEqual(await page.isVisible('#imgScaleGroup'), true, 'image scale group visible');
    assert.strictEqual(await page.isVisible('#imgFormatGroup'), true, 'image format group visible');
    assert.strictEqual(await page.isVisible('#resGroup'), false, 'video res group hidden on photo tab');
    assert.strictEqual(await page.isVisible('#hwEncodeWrap'), false, 'video hw encode toggle hidden on photo tab');

    // Drop two photos -> queue appears with dimensions & format
    await page.evaluate((paths) => window.__mock.drop({ type: 'drop', paths }), [FILES.photo1.path, FILES.photo2.path]);
    await waitState(page, (st) => st.mediaTab === 'image' && st.queueLength === 2, 5000, 'photo queue loaded');
    await page.click('#imgScaleGroup .seg-btn[data-value="4"]');
    await page.click('#imgFormatGroup .seg-btn[data-value="png"]');
    await page.click('#modeGroup .mode-option[data-mode="ai"]');
    await page.waitForTimeout(150);
    const scaleSub4 = await page.textContent('#imgScaleGroup [data-img-sub="4"]');
    assert.ok(scaleSub4.includes('۲۵۶۰×۱۹۲۰') || scaleSub4.includes('2560×1920'), 'live 4x image dims: ' + scaleSub4);
    await page.evaluate(() => { document.getElementById('toastWrap').innerHTML = ''; });
    await page.waitForTimeout(100);
    await shot(page, '16-photo-tab-fa.png');

    // English LTR screenshot of Photo tab
    await page.click('#langGroup .lang-btn[data-lang="en"]');
    await page.waitForTimeout(150);
    await shot(page, '17-photo-tab-en.png');
    await page.click('#langGroup .lang-btn[data-lang="fa"]');
    await page.waitForTimeout(150);

    // Start photo upscaling job and verify image payload + compare modal hides video seek slider
    await page.evaluate(() => { window.__mock.startCalls = []; });
    await page.click('#startBtn');
    await waitState(page, (st) => st.status === 'busy' && st.queueStatuses[0] === 'running', 5000, 'photo 1 running');
    const photoCall = await page.evaluate(() => window.__mock.startCalls[0]);
    assert.strictEqual(photoCall.mediaType, 'image');
    assert.strictEqual(photoCall.imageScale, 4);
    assert.strictEqual(photoCall.imageFormat, 'png');
    await page.evaluate(() => window.__mock.emit('job:done', {
      jobId: 7, status: 'done', mediaType: 'image', outputPath: '/photos/Old Portrait_upscaled_4x.png',
      outWidth: 2560, outHeight: 1920, sizeBytes: 4200000, elapsedMs: 1400,
      mode: 'ai', targetHeight: 1920, quality: 'png', fallback: false, encoderUsed: 'PNG',
    }));
    await waitState(page, (st) => st.status === 'busy' && st.queueStatuses[1] === 'running', 5000, 'photo 2 running');
    await page.evaluate(() => window.__mock.emit('job:done', {
      jobId: 7, status: 'done', mediaType: 'image', outputPath: '/photos/Product Shot_upscaled_4x.png',
      outWidth: 3200, outHeight: 2400, sizeBytes: 5100000, elapsedMs: 1600,
      mode: 'ai', targetHeight: 2400, quality: 'png', fallback: false, encoderUsed: 'PNG',
    }));
    await waitState(page, (st) => st.status === 'done', 5000, 'photo queue done');
    assert.ok((await page.textContent('#playBtnText')).includes('مشاهده عکس'), 'photo done button says View Photo');
    await page.click('#compareBtn');
    await waitState(page, (st) => st.compareOpen && st.compareLoaded, 5000, 'photo compare open');
    await waitCompareImages(page);
    await page.waitForTimeout(400);
    assert.strictEqual(await page.isVisible('#cmpSeekWrap'), false, 'video time scrubber hidden on photo compare');
    await shot(page, '18-photo-compare.png');
    await page.keyboard.press('Escape');
    await page.waitForTimeout(100);

    // Switch back to Video tab and verify previous video session was preserved
    await page.click('#mediaTabGroup .media-tab[data-tab="video"]');
    await page.waitForTimeout(150);
    const backVideo = await getState(page);
    assert.strictEqual(backVideo.mediaTab, 'video');
    assert.strictEqual(backVideo.queueLength, 2, 'video queue preserved across tab switch');
    assert.strictEqual(await page.isVisible('#resGroup'), true, 'video res group restored');
    assert.deepStrictEqual(errors, [], 'v1.3 photo tab console errors: ' + errors.join(' | '));
    record('v1.3 تب ویدیو و عکس: بزرگ‌نمایی ۲×/۴×، فرمت PNG/JPG/WebP، صف عکس، مقایسه بدون اسلایدر زمان و حفظ وضعیت هر تب', true);
  } finally {
    await context.close();
  }
}

async function main() {
  fs.mkdirSync(SHOTS, { recursive: true });
  const server = await startServer();
  const baseUrl = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch({
    executablePath: CHROME,
    headless: true,
    args: ['--no-sandbox', '--disable-gpu', '--lang=fa-IR', '--font-render-hinting=none'],
  });
  try {
    await testHooksHiddenWhenNotE2E(browser, baseUrl);
    await testMainFlow(browser, baseUrl);
    await testSettingsPersistence(browser, baseUrl);
    await testV11Features(browser, baseUrl);
  } finally {
    await browser.close();
    server.close();
  }
  console.log(`\n${results.length - failed}/${results.length} UI checks passed`);
  if (failed > 0) process.exit(1);
}

main().catch((err) => {
  console.error('UI TEST FAILED:', err && err.stack ? err.stack : err);
  process.exit(1);
});
