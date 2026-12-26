'use strict';

/**
 * app.js — منطق رابط کاربری UpscaleStudio
 * تمام ارتباط با سیستم از طریق window.ups (preload) انجام می‌شود.
 */

(function () {
  const FA_DIGITS = '۰۱۲۳۴۵۶۷۸۹';

  const QUALITY_LABELS = { max: 'حداکثر', balanced: 'متعادل', fast: 'کم‌حجم' };
  const MODE_LABELS = { fast: 'بهبود سریع فیلتری (بدون هوش مصنوعی)', ai: 'هوش مصنوعی Real-ESRGAN' };
  const RES_LABELS = { 1080: 'Full HD', 1440: '2K', 2160: 'Ultra HD' };
  const STAGE_LABELS = {
    extract: { title: 'در حال استخراج فریم‌ها…', sub: 'آماده‌سازی فریم‌ها برای بازسازی با هوش مصنوعی' },
    ai: { title: 'در حال بازسازی فریم‌ها با هوش مصنوعی…', sub: 'Real-ESRGAN در حال بازسازی جزئیات است' },
    encode: { title: 'در حال پردازش و ارتقای ویدیو…', sub: 'اعمال فیلترها و کدگذاری با کیفیت بالا (H.264)' },
    encodeAi: { title: 'در حال کدگذاری نهایی…', sub: 'ترکیب فریم‌های ارتقایافته با صدای اصلی' },
  };

  // تشخیص رندر نرم‌افزاری (بدون GPU واقعی) — برای پیشنهاد پروفایل کم‌مصرف
  const SOFTWARE_GPU_MARKERS = ['llvmpipe', 'softpipe', 'swiftshader', 'lavapipe'];
  const AI_SOFTWARE_GPU_SUGGESTION = 'پردازش هوش مصنوعی روی CPU (بدون GPU Vulkan) انجام شد. برای کاهش فشار به سیستم، پروفایل «کم‌مصرف» یا «خیلی کم» را در گزینهٔ «مصرف منابع» انتخاب کنید.';

  const $ = (id) => document.getElementById(id);

  const el = {
    appVersion: $('appVersion'),
    footerPlatform: $('footerPlatform'),
    dropCard: $('dropCard'),
    dropEmpty: $('dropEmpty'),
    fileLoading: $('fileLoading'),
    fileView: $('fileView'),
    thumb: $('thumb'),
    thumbRes: $('thumbRes'),
    fileName: $('fileName'),
    fileChips: $('fileChips'),
    targetNote: $('targetNote'),
    pickBtn: $('pickBtn'),
    changeBtn: $('changeBtn'),
    compareBtn: $('compareBtn'),
    resGroup: $('resGroup'),
    qualityGroup: $('qualityGroup'),
    modeGroup: $('modeGroup'),
    aiOptions: $('aiOptions'),
    aiResourceGroup: $('aiResourceGroup'),
    aiHint: $('aiHint'),
    aiHintText: $('aiHintText'),
    notice: $('notice'),
    idlePanel: $('idlePanel'),
    busyPanel: $('busyPanel'),
    donePanel: $('donePanel'),
    errorPanel: $('errorPanel'),
    summaryTitle: $('summaryTitle'),
    summarySub: $('summarySub'),
    startBtn: $('startBtn'),
    stageLabel: $('stageLabel'),
    stageSub: $('stageSub'),
    percentLabel: $('percentLabel'),
    progressBar: $('progressBar'),
    progressFill: $('progressFill'),
    busyStats: $('busyStats'),
    cancelBtn: $('cancelBtn'),
    doneName: $('doneName'),
    resultChips: $('resultChips'),
    playBtn: $('playBtn'),
    folderBtn: $('folderBtn'),
    againBtn: $('againBtn'),
    errorText: $('errorText'),
    retryBtn: $('retryBtn'),
    compareModal: $('compareModal'),
    compareStage: $('compareStage'),
    cmpLoading: $('cmpLoading'),
    cmpError: $('cmpError'),
    cmpBefore: $('cmpBefore'),
    cmpAfter: $('cmpAfter'),
    cmpDivider: $('cmpDivider'),
    compareSub: $('compareSub'),
    toastWrap: $('toastWrap'),
  };

  const state = {
    settings: { targetHeight: 1080, mode: 'fast', aiResource: 'auto', quality: 'balanced' },
    appInfo: { version: '1.0.0', hasTools: true, aiAvailable: true },
    info: null,
    status: 'idle', // idle | busy | done | error
    progress: null,
    result: null,
    error: null,
    lastProgressAt: 0,
    cancelRequested: false,
    startedAt: 0,
    busyTimer: null,
    compare: { open: false, loaded: false, dragging: false, p: 50 },
  };

  /* ------------------------------------------------------------------ */
  /* ابزارهای قالب‌بندی                                                  */
  /* ------------------------------------------------------------------ */

  function faNum(value) {
    return String(value).replace(/\d/g, (d) => FA_DIGITS[Number(d)]);
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function clock(sec) {
    const total = Math.max(0, Math.round(Number(sec) || 0));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${faNum(m)}:${faNum(String(s).padStart(2, '0'))}`;
  }

  function formatDurationText(sec) {
    const s = Math.max(0, Number(sec) || 0);
    if (s < 60) return `${faNum(Math.max(1, Math.round(s)))} ثانیه`;
    const m = Math.floor(s / 60);
    const r = Math.round(s % 60);
    return r ? `${faNum(m)} دقیقه و ${faNum(r)} ثانیه` : `${faNum(m)} دقیقه`;
  }

  function formatBytes(bytes) {
    const b = Number(bytes) || 0;
    if (b >= 1024 * 1024 * 1024) return `${faNum((b / (1024 * 1024 * 1024)).toFixed(2))} گیگابایت`;
    if (b >= 1024 * 1024) return `${faNum((b / (1024 * 1024)).toFixed(1))} مگابایت`;
    if (b >= 1024) return `${faNum(Math.round(b / 1024))} کیلوبایت`;
    return `${faNum(b)} بایت`;
  }

  function formatSpeed(speed) {
    if (!speed || !Number.isFinite(speed) || speed <= 0) return '';
    return `×${faNum(speed >= 10 ? speed.toFixed(0) : speed.toFixed(1))}`;
  }

  function formatEta(seconds) {
    if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '';
    const s = Math.max(0, seconds);
    if (s < 1) return 'کمتر از ۱ ثانیه';
    if (s < 60) return `${faNum(Math.ceil(s))} ثانیه`;
    return `${faNum(Math.ceil(s / 60))} دقیقه`;
  }

  function baseName(p) {
    const parts = String(p || '').split(/[\\/]/);
    return parts[parts.length - 1] || '';
  }

  function pickPreviewTime(durationSec) {
    const d = Number(durationSec) || 0;
    if (d <= 0) return 0;
    const t = Math.min(Math.max(d * 0.25, 0.2), 30);
    return Math.min(t, Math.max(0, d - 0.1));
  }

  /* ------------------------------------------------------------------ */
  /* محاسبه ابعاد خروجی (هم‌ارز filters.computeOutputSize در main)        */
  /* ------------------------------------------------------------------ */

  function parseRatio(ratio) {
    if (!ratio || ratio === 'N/A' || ratio === '0:1') return 1;
    const parts = String(ratio).split(':').map(Number);
    if (parts.length !== 2 || !parts[0] || !parts[1]) return 1;
    return parts[0] / parts[1];
  }

  function evenRound(value) {
    return Math.max(2, Math.round(value / 2) * 2);
  }

  function computeOutDims(info, targetHeight) {
    if (!info) return null;
    let w = Number(info.width) || 0;
    let h = Number(info.height) || 0;
    const rot = ((Math.round(Number(info.rotation) || 0) % 360) + 360) % 360;
    if (rot === 90 || rot === 270) [w, h] = [h, w];
    const ratio = parseRatio(info.sar);
    const effW = w * ratio;
    const effH = h;
    const target = Number(targetHeight);
    if (!effW || !effH || !target) return null;
    // «1080p» = ضلع کوتاه ۱۰۸۰ (برای ویدیوی عمودی: عرض ۱۰۸۰ و ارتفاع متناسب)
    if (effW < effH) {
      const outW = evenRound(target);
      return { width: outW, height: evenRound((outW * effH) / effW) };
    }
    const outH = evenRound(target);
    return { width: evenRound((outH * effW) / effH), height: outH };
  }

  /* ------------------------------------------------------------------ */
  /* Toast و اعلان                                                       */
  /* ------------------------------------------------------------------ */

  const TOAST_ICONS = {
    success: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M8.5 12.3l2.4 2.4 4.6-4.8"/></svg>',
    error: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 8v5"/><path d="M12 16.5h.01"/></svg>',
    info: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="M12 11v5"/><path d="M12 7.5h.01"/></svg>',
  };

  function toast(message, type = 'info', ms = 4200) {
    const node = document.createElement('div');
    node.className = `toast ${type}`;
    node.innerHTML = `${TOAST_ICONS[type] || TOAST_ICONS.info}<span>${escapeHtml(message)}</span>`;
    el.toastWrap.appendChild(node);
    setTimeout(() => {
      node.classList.add('out');
      setTimeout(() => node.remove(), 280);
    }, ms);
  }

  const NOTICE_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 9v4"/><path d="M12 17h.01"/><path d="M10.3 3.9L2.6 17.1A2 2 0 0 0 4.3 20h15.4a2 2 0 0 0 1.7-2.9L13.7 3.9a2 2 0 0 0-3.4 0z"/></svg>';

  function showNotice(type, text) {
    el.notice.className = `notice ${type}`;
    el.notice.innerHTML = `${NOTICE_ICON}<span>${escapeHtml(text)}</span>`;
  }

  function hideNotice() {
    el.notice.className = 'notice hidden';
    el.notice.innerHTML = '';
  }

  /* ------------------------------------------------------------------ */
  /* رندر وضعیت                                                          */
  /* ------------------------------------------------------------------ */

  function showPanel(name) {
    el.idlePanel.classList.toggle('hidden', name !== 'idle');
    el.busyPanel.classList.toggle('hidden', name !== 'busy');
    el.donePanel.classList.toggle('hidden', name !== 'done');
    el.errorPanel.classList.toggle('hidden', name !== 'error');
  }

  function applySettingsToUI() {
    const s = state.settings;
    el.resGroup.querySelectorAll('.seg-btn').forEach((b) => {
      const active = Number(b.dataset.value) === s.targetHeight;
      b.classList.toggle('active', active);
      b.setAttribute('aria-checked', active ? 'true' : 'false');
    });
    el.qualityGroup.querySelectorAll('.seg-btn').forEach((b) => {
      const active = b.dataset.value === s.quality;
      b.classList.toggle('active', active);
      b.setAttribute('aria-checked', active ? 'true' : 'false');
    });
    el.modeGroup.querySelectorAll('.mode-option').forEach((b) => {
      const active = b.dataset.mode === s.mode;
      b.classList.toggle('active', active);
      b.setAttribute('aria-checked', active ? 'true' : 'false');
    });
    el.aiResourceGroup.querySelectorAll('.seg-btn').forEach((b) => {
      const active = b.dataset.value === s.aiResource;
      b.classList.toggle('active', active);
      b.setAttribute('aria-checked', active ? 'true' : 'false');
    });
    el.aiOptions.classList.toggle('hidden', s.mode !== 'ai');
    updateSummary();
  }

  function isSoftwareGpuNames(names) {
    if (!Array.isArray(names) || names.length === 0) return false;
    return names.every((name) => {
      const s = String(name).toLowerCase();
      return SOFTWARE_GPU_MARKERS.some((marker) => s.includes(marker));
    });
  }

  function updateResLabels() {
    el.resGroup.querySelectorAll('.seg-sub').forEach((sub) => {
      const targetH = Number(sub.dataset.sub);
      const dims = computeOutDims(state.info, targetH);
      if (dims) {
        sub.innerHTML = `<bdi>${faNum(dims.width)}×${faNum(dims.height)}</bdi>`;
      } else {
        sub.textContent = RES_LABELS[targetH] || '';
      }
    });
  }

  function updateSummary() {
    const s = state.settings;
    const info = state.info;
    if (!info) {
      el.summaryTitle.textContent = 'آماده برای شروع';
      el.summarySub.textContent = 'یک ویدیو انتخاب کنید تا ارتقای کیفیت آغاز شود.';
      el.startBtn.disabled = true;
      return;
    }
    const dims = computeOutDims(info, s.targetHeight);
    const dimsHtml = dims ? `<bdi>${faNum(dims.width)}×${faNum(dims.height)}</bdi>` : '';
    const modeLabel = s.mode === 'ai' ? MODE_LABELS.ai : MODE_LABELS.fast;
    const srcPixels = (Number(info.displayWidth) || Number(info.width) || 0) * (Number(info.displayHeight) || Number(info.height) || 0);
    const downscale = dims && srcPixels > 0 && dims.width * dims.height < srcPixels;
    const warnHtml = downscale ? ' · <span class="target-warn">کوچک‌تر از ویدیوی اصلی</span>' : '';
    const targetLine = `خروجی: ${dimsHtml} · ${escapeHtml(modeLabel)} · کیفیت ${faNum(QUALITY_LABELS[s.quality] || '')}${warnHtml}`;
    el.targetNote.innerHTML = targetLine;
    el.summaryTitle.textContent = 'آماده برای ارتقا';
    el.summarySub.innerHTML = `از <bdi>${faNum(info.displayWidth || info.width)}×${faNum(info.displayHeight || info.height)}</bdi> به ${dimsHtml} · ${escapeHtml(modeLabel)} · کیفیت ${escapeHtml(QUALITY_LABELS[s.quality] || '')}`;
    el.startBtn.disabled = state.status === 'busy';
  }

  function renderFile() {
    const info = state.info;
    el.dropEmpty.classList.toggle('hidden', !!info);
    el.fileView.classList.toggle('hidden', !info);
    el.fileLoading.classList.add('hidden');
    updateResLabels();
    updateSummary();
    if (!info) return;

    el.fileName.textContent = info.name || '';
    el.fileName.title = info.path || '';
    el.thumbRes.textContent = `${info.displayWidth || info.width}×${info.displayHeight || info.height}`;

    const chips = [];
    chips.push(`<span class="chip"><bdi>${faNum(info.displayWidth || info.width)}×${faNum(info.displayHeight || info.height)}</bdi></span>`);
    chips.push(`<span class="chip">مدت <b>${faNum(clock(info.durationSec))}</b></span>`);
    if (info.fpsText) chips.push(`<span class="chip"><bdi>${faNum(info.fpsText)}</bdi> فریم/ثانیه</span>`);
    chips.push(`<span class="chip">${escapeHtml(formatBytes(info.sizeBytes))}</span>`);
    if (info.hasAudio) {
      chips.push(`<span class="chip">صدا <bdi>${escapeHtml(String(info.audioCodec || 'دارد').toUpperCase())}</bdi></span>`);
    } else {
      chips.push('<span class="chip">بدون صدا</span>');
    }
    el.fileChips.innerHTML = chips.join('');
  }

  async function loadThumbnail(info) {
    el.thumb.removeAttribute('src');
    const res = await window.ups.thumbnail(info.path, pickPreviewTime(info.durationSec));
    if (!state.info || state.info.path !== info.path) return;
    if (res && res.ok && res.dataUrl) el.thumb.src = res.dataUrl;
  }

  function resetFileLoading() {
    el.fileLoading.classList.add('hidden');
    if (state.info) {
      el.fileView.classList.remove('hidden');
    } else {
      el.dropEmpty.classList.remove('hidden');
    }
  }

  /* ------------------------------------------------------------------ */
  /* انتخاب فایل                                                          */
  /* ------------------------------------------------------------------ */

  let selectSeq = 0;

  async function selectPath(filePath) {
    if (!filePath) return;
    if (state.status === 'busy') {
      toast('تا پایان پردازش فعلی صبر کنید.', 'info');
      return;
    }
    const seq = ++selectSeq;
    resetCompare();
    el.dropEmpty.classList.add('hidden');
    el.fileView.classList.add('hidden');
    el.fileLoading.classList.remove('hidden');
    const res = await window.ups.probe(filePath);
    if (seq !== selectSeq) return;
    if (!res || !res.ok) {
      resetFileLoading();
      toast((res && res.error) || 'خواندن اطلاعات ویدیو ممکن نشد.', 'error', 5000);
      return;
    }
    state.info = res.info;
    state.result = null;
    state.error = null;
    state.status = 'idle';
    state.cancelRequested = false;
    hideNotice();
    if (!state.appInfo.aiAvailable && state.settings.mode === 'ai') {
      state.settings.mode = 'fast';
      persistSettings();
    }
    showPanel('idle');
    renderFile();
    loadThumbnail(res.info);
  }

  async function pickFile() {
    if (state.status === 'busy') return;
    const res = await window.ups.pickFile();
    if (res && !res.canceled && res.path) await selectPath(res.path);
  }

  /* ------------------------------------------------------------------ */
  /* تنظیمات                                                             */
  /* ------------------------------------------------------------------ */

  let saveTimer = null;
  function persistSettings() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      window.ups.saveSettings(state.settings).catch(() => {});
    }, 150);
  }

  function updateSetting(patch) {
    if (state.status === 'busy') return;
    state.settings = { ...state.settings, ...patch };
    applySettingsToUI();
    persistSettings();
  }

  /* ------------------------------------------------------------------ */
  /* شروع / لغو / پایان کار                                              */
  /* ------------------------------------------------------------------ */

  function aiStageText(p) {
    const active = Number(p.activeFramePercent) || 0;
    if (active > 0) {
      return {
        title: 'در حال بازسازی فریم‌ها با هوش مصنوعی…',
        sub: 'Real-ESRGAN در حال پردازش فریم جاری…',
      };
    }
    return {
      title: 'استخراج اولیه تمام شد؛ پردازش هوش مصنوعی در حال شروع است…',
      sub: 'Real-ESRGAN در حال آماده‌سازی مدل روی GPU است',
    };
  }

  function renderBusyStats() {
    const p = state.progress || {};
    const stage = p.stage || 'encode';
    const parts = [];
    if (stage === 'ai') {
      if (p.framesTotal) {
        parts.push(`فریم <b>${faNum(p.framesDone || 0)}</b> از <b>${faNum(p.framesTotal)}</b>`);
      }
      const active = Number(p.activeFramePercent) || 0;
      if (active > 0) {
        parts.push(`فریم جاری <b>${faNum(Math.round(active))}٪</b>`);
      }
    } else {
      const sp = formatSpeed(p.speed);
      if (sp) parts.push(`سرعت <b>${sp}</b>`);
    }
    if (state.startedAt) {
      const elapsed = Math.max(0, (Date.now() - state.startedAt) / 1000);
      parts.push(`زمان سپری‌شده <b>${clock(elapsed)}</b>`);
    }
    const eta = formatEta(p.etaSeconds);
    if (eta) parts.push(`باقی‌مانده <b>${eta}</b>`);
    el.busyStats.innerHTML = parts.join('<span class="sep">•</span>');
  }

  function setProgressUI(p) {
    const percent = Math.max(0, Math.min(100, Number(p.percent) || 0));
    const rounded = Math.round(percent);
    el.percentLabel.textContent = `${faNum(rounded)}٪`;
    el.progressFill.style.width = `${percent}%`;
    el.progressBar.setAttribute('aria-valuenow', String(rounded));

    const stage = p.stage || 'encode';
    let labels;
    if (stage === 'ai') {
      labels = aiStageText(p);
    } else if (stage === 'encode' && p.mode === 'ai') {
      labels = STAGE_LABELS.encodeAi;
    } else {
      labels = STAGE_LABELS[stage] || STAGE_LABELS.encode;
    }
    el.stageLabel.textContent = labels.title;
    el.stageSub.textContent = labels.sub;
    renderBusyStats();
  }

  function enterBusy() {
    resetCompare();
    state.status = 'busy';
    state.startedAt = Date.now();
    state.progress = { percent: 0, stage: state.settings.mode === 'ai' ? 'extract' : 'encode', mode: state.settings.mode, speed: null, etaSeconds: null };
    state.result = null;
    state.error = null;
    state.cancelRequested = false;
    document.body.classList.add('is-busy');
    el.cancelBtn.disabled = false;
    el.cancelBtn.textContent = 'لغو پردازش';
    el.startBtn.disabled = true;
    hideNotice();
    showPanel('busy');
    setProgressUI(state.progress);
    if (state.busyTimer) clearInterval(state.busyTimer);
    state.busyTimer = setInterval(() => {
      if (state.status === 'busy') renderBusyStats();
    }, 1000);
  }

  function leaveBusy() {
    document.body.classList.remove('is-busy');
    if (state.busyTimer) {
      clearInterval(state.busyTimer);
      state.busyTimer = null;
    }
    state.startedAt = 0;
    el.cancelBtn.disabled = false;
    el.cancelBtn.textContent = 'لغو پردازش';
    updateSummary();
  }

  async function startJob() {
    if (!state.info || state.status === 'busy') return;
    enterBusy();
    let res;
    try {
      res = await window.ups.start({
        inputPath: state.info.path,
        targetHeight: state.settings.targetHeight,
        mode: state.settings.mode,
        aiResource: state.settings.aiResource,
        quality: state.settings.quality,
      });
    } catch (err) {
      res = { ok: false, error: 'شروع پردازش ممکن نشد.' };
    }
    if (!res || !res.ok) {
      leaveBusy();
      state.status = 'error';
      state.error = { error: res && res.error === 'BUSY' ? 'یک پردازش دیگر در حال اجراست.' : (res && res.error) || 'شروع پردازش ممکن نشد.' };
      el.errorText.textContent = state.error.error;
      showPanel('error');
      return;
    }
    if (state.progress && res.jobId !== undefined) state.progress.jobId = res.jobId;
  }

  async function cancelJob() {
    if (state.status !== 'busy' || state.cancelRequested) return;
    state.cancelRequested = true;
    el.cancelBtn.disabled = true;
    el.cancelBtn.textContent = 'در حال لغو…';
    try {
      await window.ups.cancel();
    } catch (_) { /* ignore */ }
  }

  function onProgress(p) {
    if (!p || state.status !== 'busy') return;
    if (p.jobId !== undefined && state.progress && state.progress.jobId !== undefined && p.jobId !== state.progress.jobId) return;
    // دفاع لایهٔ UI: پس از شروع مرحلهٔ AI یا encode، رویداد قدیمی extract نباید برچسب را برگرداند
    if (p.stage === 'extract' && state.progress && (state.progress.stage === 'ai' || state.progress.stage === 'encode')) return;
    state.progress = { ...(state.progress || {}), ...p };
    state.lastProgressAt = Date.now();
    setProgressUI(state.progress);
  }

  function onNotice(n) {
    if (!n) return;
    if (n.type === 'ai_fallback') {
      showNotice(
        'warn',
        'پردازش هوش مصنوعی روی این سیستم ممکن نشد (GPU سازگار با Vulkan در دسترس نیست یا خطا داد)؛ به‌طور خودکار از حالت «بهبود سریع فیلتری (بدون هوش مصنوعی)» استفاده شد.'
      );
    }
  }

  function onDone(result) {
    if (!result) return;
    state.lastProgressAt = Date.now();
    leaveBusy();
    if (result.status === 'done') {
      state.status = 'done';
      state.result = result;
      state.error = null;
      el.doneName.textContent = baseName(result.outputPath);
      el.doneName.title = result.outputPath;
      const devices = result.aiStats && result.aiStats.gpuDevices;
      if (result.mode === 'ai' && state.settings.aiResource === 'auto' && isSoftwareGpuNames(devices)) {
        toast(AI_SOFTWARE_GPU_SUGGESTION, 'info', 9000);
      }
      const chips = [];
      if (result.outWidth && result.outHeight) {
        chips.push(`<span class="chip teal">رزولوشن <b><bdi>${faNum(result.outWidth)}×${faNum(result.outHeight)}</bdi></b></span>`);
      }
      chips.push(`<span class="chip">حجم <b>${escapeHtml(formatBytes(result.sizeBytes))}</b></span>`);
      chips.push(`<span class="chip">زمان پردازش <b>${faNum(formatDurationText((result.elapsedMs || 0) / 1000))}</b></span>`);
      chips.push(result.mode === 'ai'
        ? `<span class="chip violet">${escapeHtml(MODE_LABELS.ai)}</span>`
        : `<span class="chip">${escapeHtml(MODE_LABELS.fast)}</span>`);
      if (result.fallback) chips.push('<span class="chip">جایگزین خودکار از حالت هوش مصنوعی</span>');
      el.resultChips.innerHTML = chips.join('');
      showPanel('done');
      // پنل نتیجه پایین‌تر از محدوده دید است؛ نرم اسکرول کن تا دکمه‌های عملیات دیده شوند
      requestAnimationFrame(() => {
        try { el.donePanel.scrollIntoView({ behavior: 'smooth', block: 'nearest' }); } catch (_) { /* ignore */ }
      });
    } else if (result.status === 'cancelled') {
      state.status = 'idle';
      state.result = null;
      showPanel('idle');
      toast('پردازش لغو شد.', 'info');
      updateSummary();
    } else {
      state.status = 'error';
      state.error = result;
      el.errorText.textContent = result.error || 'خطای غیرمنتظره‌ای رخ داد. دوباره تلاش کنید.';
      showPanel('error');
      requestAnimationFrame(() => {
        try { el.errorPanel.scrollIntoView({ behavior: 'smooth', block: 'nearest' }); } catch (_) { /* ignore */ }
      });
    }
  }

  function resetToNew() {
    if (state.status === 'busy') return;
    resetCompare();
    state.info = null;
    state.result = null;
    state.error = null;
    state.status = 'idle';
    hideNotice();
    el.thumb.removeAttribute('src');
    renderFile();
    showPanel('idle');
    updateResLabels();
    updateSummary();
  }

  /* ------------------------------------------------------------------ */
  /* مودال مقایسه                                                        */
  /* ------------------------------------------------------------------ */

  function setComparePosition(p) {
    const v = Math.max(0, Math.min(100, p));
    state.compare.p = v;
    el.compareStage.style.setProperty('--p', `${v}%`);
    el.cmpDivider.setAttribute('aria-valuenow', String(Math.round(v)));
  }

  /**
   * مقایسه فقط پس از ساخت خروجی واقعی در دسترس است:
   *  - «قبل»: فریم ویدیوی اصلی (مقیاس ساده Lanczos)
   *  - «بعد»: فریم واقعی از state.result.outputPath
   */
  async function openCompare() {
    if (state.status !== 'done' || !state.info || !state.result || !state.result.outputPath) return;
    if (state.compare.open) return;
    const outputPath = state.result.outputPath;
    const result = state.result;
    state.compare.open = true;
    state.compare.loaded = false;
    el.compareModal.classList.remove('hidden');
    el.cmpLoading.classList.remove('hidden');
    el.cmpError.classList.add('hidden');
    el.cmpBefore.removeAttribute('src');
    el.cmpAfter.removeAttribute('src');
    el.compareStage.style.aspectRatio = '';
    state.compare.p = 50;
    setComparePosition(50);
    el.compareSub.textContent = 'در حال ساخت مقایسه از خروجی نهایی…';
    let res;
    try {
      res = await window.ups.compare({
        inputPath: state.info.path,
        outputPath,
        targetHeight: result.targetHeight || state.settings.targetHeight,
        info: state.info,
      });
    } catch (_) {
      res = { ok: false, error: 'PREVIEW_FAILED' };
    }
    if (!state.compare.open || state.status !== 'done' || !state.result || state.result.outputPath !== outputPath) return;
    if (!res || !res.ok) {
      el.cmpLoading.classList.add('hidden');
      el.cmpError.classList.remove('hidden');
      el.cmpError.textContent = res && res.error === 'OUTPUT_NOT_FOUND'
        ? 'فایل خروجی پیدا نشد؛ ممکن است جابه‌جا یا حذف شده باشد.'
        : 'ساخت مقایسه ممکن نشد. دوباره تلاش کنید.';
      el.compareSub.textContent = 'مقایسه در دسترس نیست';
      // خطای مقایسه نباید به‌عنوان «بارگذاری‌شده» ثبت شود (کشیدن اسلایدر غیرفعال می‌ماند)
      state.compare.loaded = false;
      return;
    }
    el.cmpBefore.src = res.before;
    el.cmpAfter.src = res.after;
    if (res.width && res.height) {
      el.compareStage.style.aspectRatio = `${res.width} / ${res.height}`;
    }
    el.cmpLoading.classList.add('hidden');
    el.cmpError.classList.add('hidden');
    state.compare.loaded = true;
    const outputLabel = result.mode === 'ai'
      ? 'خروجی هوش مصنوعی'
      : (result.fallback ? 'خروجی حالت سریع (جایگزین خودکار هوش مصنوعی)' : 'خروجی نهایی ارتقایافته');
    el.compareSub.textContent = `فریم واقعی در ثانیه ${faNum(Math.round(res.timeSec || 0))} — چپ: ویدیوی اصلی (مقیاس ساده) · راست: ${outputLabel}`;
  }

  function resetCompare() {
    state.compare.open = false;
    state.compare.loaded = false;
    state.compare.dragging = false;
    state.compare.p = 50;
    el.compareModal.classList.add('hidden');
    el.cmpBefore.removeAttribute('src');
    el.cmpAfter.removeAttribute('src');
    el.cmpError.classList.add('hidden');
    el.cmpError.textContent = 'ساخت مقایسه ممکن نشد.';
    el.compareStage.style.aspectRatio = '';
  }

  function closeCompare() {
    resetCompare();
  }

  function comparePosFromEvent(e) {
    const rect = el.compareStage.getBoundingClientRect();
    if (!rect.width) return state.compare.p;
    return ((e.clientX - rect.left) / rect.width) * 100;
  }

  function bindCompareEvents() {
    el.compareStage.addEventListener('pointerdown', (e) => {
      if (!state.compare.loaded || e.button !== 0) return;
      state.compare.dragging = true;
      try { el.compareStage.setPointerCapture(e.pointerId); } catch (_) { /* ignore */ }
      setComparePosition(comparePosFromEvent(e));
      e.preventDefault();
    });
    el.compareStage.addEventListener('pointermove', (e) => {
      if (!state.compare.dragging) return;
      setComparePosition(comparePosFromEvent(e));
    });
    const endDrag = (e) => {
      if (!state.compare.dragging) return;
      state.compare.dragging = false;
      try { el.compareStage.releasePointerCapture(e.pointerId); } catch (_) { /* ignore */ }
    };
    el.compareStage.addEventListener('pointerup', endDrag);
    el.compareStage.addEventListener('pointercancel', endDrag);

    el.cmpDivider.addEventListener('keydown', (e) => {
      let delta = 0;
      if (e.key === 'ArrowLeft') delta = -4;
      else if (e.key === 'ArrowRight') delta = 4;
      else if (e.key === 'Home') delta = -100;
      else if (e.key === 'End') delta = 100;
      if (delta) {
        setComparePosition(state.compare.p + delta);
        e.preventDefault();
      }
    });
  }

  /* ------------------------------------------------------------------ */
  /* رویدادها                                                            */
  /* ------------------------------------------------------------------ */

  function bindEvents() {
    el.dropEmpty.addEventListener('click', pickFile);
    el.pickBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      pickFile();
    });
    el.changeBtn.addEventListener('click', pickFile);
    el.compareBtn.addEventListener('click', openCompare);
    el.startBtn.addEventListener('click', startJob);
    el.cancelBtn.addEventListener('click', cancelJob);
    el.retryBtn.addEventListener('click', () => {
      if (state.info) startJob();
    });
    el.playBtn.addEventListener('click', () => {
      if (state.result && state.result.outputPath) window.ups.open(state.result.outputPath);
    });
    el.folderBtn.addEventListener('click', () => {
      if (state.result && state.result.outputPath) window.ups.reveal(state.result.outputPath);
    });
    el.againBtn.addEventListener('click', resetToNew);

    // تنظیمات
    el.resGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ targetHeight: Number(btn.dataset.value) });
    });
    el.qualityGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ quality: btn.dataset.value });
    });
    el.modeGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.mode-option');
      if (btn) updateSetting({ mode: btn.dataset.mode });
    });
    el.aiResourceGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ aiResource: btn.dataset.value });
    });

    // Drag & Drop
    // در Tauri کشیدن و رهاکردن به‌صورت بومی از طریق onFileDrop می‌آید؛
    // مسیر HTML5 فقط برای سازگاری/تست بدون onFileDrop باقی می‌ماند.
    if (typeof window.ups.onFileDrop === 'function') {
      window.ups.onFileDrop(async (ev) => {
        if (!ev || !ev.type) return;
        if (ev.type === 'over') {
          if (state.status !== 'busy') el.dropCard.classList.add('dragover');
          return;
        }
        if (ev.type === 'leave') {
          el.dropCard.classList.remove('dragover');
          return;
        }
        if (ev.type === 'drop') {
          el.dropCard.classList.remove('dragover');
          if (state.status === 'busy') {
            toast('تا پایان پردازش فعلی صبر کنید.', 'info');
            return;
          }
          if (!ev.path) {
            toast('امکان دسترسی به مسیر این فایل وجود ندارد.', 'error');
            return;
          }
          await selectPath(ev.path);
        }
      });
      // جلوگیری از رفتار پیش‌فرض مرورگر هنگام کشیدن فایل روی پنجره
      window.addEventListener('dragover', (e) => {
        if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files')) e.preventDefault();
      });
      window.addEventListener('drop', (e) => {
        if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files')) e.preventDefault();
      });
    } else {
      let dragDepth = 0;
      const hasFiles = (e) => e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files');
      window.addEventListener('dragenter', (e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        dragDepth++;
        if (state.status !== 'busy') el.dropCard.classList.add('dragover');
      });
      window.addEventListener('dragover', (e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = state.status === 'busy' ? 'none' : 'copy';
      });
      window.addEventListener('dragleave', (e) => {
        if (!hasFiles(e)) return;
        dragDepth = Math.max(0, dragDepth - 1);
        if (dragDepth === 0) el.dropCard.classList.remove('dragover');
      });
      window.addEventListener('drop', async (e) => {
        if (!hasFiles(e)) return;
        e.preventDefault();
        dragDepth = 0;
        el.dropCard.classList.remove('dragover');
        if (state.status === 'busy') {
          toast('تا پایان پردازش فعلی صبر کنید.', 'info');
          return;
        }
        const file = e.dataTransfer.files && e.dataTransfer.files[0];
        if (!file) return;
        const p = window.ups.getPathForFile(file);
        if (!p) {
          toast('امکان دسترسی به مسیر این فایل وجود ندارد.', 'error');
          return;
        }
        await selectPath(p);
      });
    }

    // مودال
    el.compareModal.addEventListener('click', (e) => {
      if (e.target.closest('[data-close]')) closeCompare();
    });
    window.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && state.compare.open) closeCompare();
    });
    bindCompareEvents();

    // رویدادهای main
    window.ups.onProgress(onProgress);
    window.ups.onNotice(onNotice);
    window.ups.onDone(onDone);
  }

  /* ------------------------------------------------------------------ */
  /* شروع                                                               */
  /* ------------------------------------------------------------------ */

  async function init() {
    bindEvents();
    try {
      const [settings, appInfo] = await Promise.all([window.ups.getSettings(), window.ups.getAppInfo()]);
      if (settings) state.settings = { ...state.settings, ...settings };
      if (appInfo) state.appInfo = appInfo;
    } catch (_) { /* ignore */ }
    el.appVersion.textContent = faNum(state.appInfo.version || '1.0.0');
    // برچسب پلتفرم در فوتر — پیش‌فرض خنثی برای سازگاری با mockهای تست
    const FOOTER_PLATFORM = { win32: 'مخصوص ویندوز', darwin: 'نسخهٔ مک', linux: 'نسخهٔ لینوکس' };
    if (el.footerPlatform) {
      el.footerPlatform.textContent = FOOTER_PLATFORM[state.appInfo.platform] || 'نسخهٔ دسکتاپ';
    }
    applySettingsToUI();
    renderFile();
    showPanel('idle');
    updateResLabels();
    updateSummary();
    if (state.appInfo && state.appInfo.e2e) exposeTestHooks();
    if (!state.appInfo.hasTools) {
      showNotice('error', 'ابزارهای پردازش ویدیو پیدا نشدند؛ لطفاً برنامه را دوباره نصب کنید.');
    }
  }

  // هوک‌های تست E2E — فقط وقتی appInfo.e2e درست باشد (UPS_E2E=1) expose می‌شوند
  function exposeTestHooks() {
    window.upsTest = { enabled: true };
    window.__upsSelectFile = selectPath;
    window.__upsState = () => ({
      status: state.status,
      settings: { ...state.settings },
      info: state.info,
      result: state.result,
      error: state.error,
      progress: state.progress,
      busy: state.status === 'busy',
      compareOpen: !!state.compare.open && !el.compareModal.classList.contains('hidden'),
      compareLoaded: !!state.compare.loaded,
      compareP: state.compare.p,
      compareSub: el.compareSub.textContent,
      compareErrorVisible: !el.cmpError.classList.contains('hidden'),
      compareErrorText: el.cmpError.textContent,
      aiResource: state.settings.aiResource,
      aiHintText: el.aiHint.textContent,
      noticeVisible: !el.notice.classList.contains('hidden'),
      noticeText: el.notice.textContent,
      stageLabel: el.stageLabel.textContent,
      stageSub: el.stageSub.textContent,
      busyStats: el.busyStats.textContent,
      percentLabel: el.percentLabel.textContent,
      startDisabled: el.startBtn.disabled,
      panels: {
        idle: !el.idlePanel.classList.contains('hidden'),
        busy: !el.busyPanel.classList.contains('hidden'),
        done: !el.donePanel.classList.contains('hidden'),
        error: !el.errorPanel.classList.contains('hidden'),
      },
    });
    window.__upsCloseCompare = closeCompare;
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
