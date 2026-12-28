'use strict';

/**
 * app.js — UpscaleStudio UI logic
 * Communicates with the Rust/Tauri core exclusively through window.ups.
 */

(function () {
  const i18n = window.upsI18n;
  const t = (key, ...args) => i18n.t(key, ...args);
  const fmtNum = (val) => i18n.fmtNum(val);

  const RES_LABELS = { 1080: 'Full HD', 1440: '2K', 2160: 'Ultra HD' };
  const SOFTWARE_GPU_MARKERS = ['llvmpipe', 'softpipe', 'swiftshader', 'lavapipe'];
  const ENCODER_LABELS = {
    h264_nvenc: 'NVENC',
    h264_qsv: 'QSV',
    h264_amf: 'AMF',
    h264_vaapi: 'VAAPI',
    libx264: 'x264',
    nvenc: 'NVENC',
    qsv: 'QSV',
    amf: 'AMF',
    vaapi: 'VAAPI',
  };

  const $ = (id) => document.getElementById(id);

  const el = {
    appVersion: $('appVersion'),
    mediaTabGroup: $('mediaTabGroup'),
    langGroup: $('langGroup'),
    footerPlatform: $('footerPlatform'),
    dropCard: $('dropCard'),
    dropEmpty: $('dropEmpty'),
    dropTitle: $('dropTitle'),
    dropSub: $('dropSub'),
    dropFormats: $('dropFormats'),
    fileLoading: $('fileLoading'),
    fileLoadingText: $('fileLoadingText'),
    fileView: $('fileView'),
    thumb: $('thumb'),
    thumbRes: $('thumbRes'),
    fileName: $('fileName'),
    fileChips: $('fileChips'),
    targetNote: $('targetNote'),
    trimBar: $('trimBar'),
    trimStart: $('trimStart'),
    trimEnd: $('trimEnd'),
    trimResetBtn: $('trimResetBtn'),
    trimStatus: $('trimStatus'),
    pickBtn: $('pickBtn'),
    changeBtn: $('changeBtn'),
    addQueueBtn: $('addQueueBtn'),
    queuePanel: $('queuePanel'),
    queueCountBadge: $('queueCountBadge'),
    queueHint: $('queueHint'),
    queueAddBtn: $('queueAddBtn'),
    queueClearBtn: $('queueClearBtn'),
    queueList: $('queueList'),
    compareBtn: $('compareBtn'),
    step1Title: $('step1Title'),
    step2Title: $('step2Title'),
    resGroup: $('resGroup'),
    imgScaleGroup: $('imgScaleGroup'),
    qualityGroup: $('qualityGroup'),
    imgFormatGroup: $('imgFormatGroup'),
    codecGroup: $('codecGroup'),
    preserveStreamsToggle: $('preserveStreamsToggle'),
    modeGroup: $('modeGroup'),
    modeSmartDesc: $('modeSmartDesc'),
    modeAiDesc: $('modeAiDesc'),
    hwGpuPill: $('hwGpuPill'),
    hwGpuText: $('hwGpuText'),
    hwEncodeWrap: $('hwEncodeWrap'),
    hwEncodeToggle: $('hwEncodeToggle'),
    hwEncodeText: $('hwEncodeText'),
    aiOptions: $('aiOptions'),
    aiResourceGroup: $('aiResourceGroup'),
    aiModelSelect: $('aiModelSelect'),
    openModelsDirBtn: $('openModelsDirBtn'),
    refreshModelsBtn: $('refreshModelsBtn'),
    modelGuideBtn: $('modelGuideBtn'),
    modelsModal: $('modelsModal'),
    modelsGuideList: $('modelsGuideList'),
    modalOpenModelsDirBtn: $('modalOpenModelsDirBtn'),
    modalRefreshModelsBtn: $('modalRefreshModelsBtn'),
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
    startBtnText: $('startBtnText'),
    stageLabel: $('stageLabel'),
    stageSub: $('stageSub'),
    percentLabel: $('percentLabel'),
    progressBar: $('progressBar'),
    progressFill: $('progressFill'),
    busyStats: $('busyStats'),
    cancelBtn: $('cancelBtn'),
    doneTitle: $('doneTitle'),
    doneName: $('doneName'),
    resultChips: $('resultChips'),
    playBtn: $('playBtn'),
    playBtnText: $('playBtnText'),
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
    cmpSeekWrap: $('cmpSeekWrap'),
    cmpTimeSlider: $('cmpTimeSlider'),
    cmpTimeReadout: $('cmpTimeReadout'),
    cmpZoomGroup: $('cmpZoomGroup'),
    toastWrap: $('toastWrap'),
  };

  const IMAGE_EXT_RE = /\.(png|jpe?g|webp|bmp|tiff?|avif)$/i;
  const VIDEO_FORMATS_LABEL = 'MP4 · MOV · MKV · AVI · WebM · M4V · TS';
  const IMAGE_FORMATS_LABEL = 'PNG · JPG · JPEG · WebP · BMP · TIFF · AVIF';

  const state = {
    mediaTab: 'video', // 'video' | 'image'
    tabCache: { video: null, image: null },
    settings: {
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
    },
    appInfo: { version: '1.3.0', hasTools: true, aiAvailable: true },
    hardware: null,
    aiModels: [{ id: 'realesr-animevideov3', label: 'Real-ESRGAN Fast (×2)', scale: 2, builtin: true }],
    info: null,
    trim: { startText: '', endText: '', startSec: null, endSec: null, valid: true },
    queue: [], // Array of { path, info, status: 'queued'|'running'|'done'|'error'|'cancelled', result, error }
    queueRunning: false,
    queueIndex: -1,
    status: 'idle', // idle | busy | done | error
    progress: null,
    result: null,
    error: null,
    lastProgressAt: 0,
    cancelRequested: false,
    startedAt: 0,
    busyTimer: null,
    compare: { open: false, loaded: false, dragging: false, p: 50, zoom: 1, timeSec: 0, durationSec: 0 },
  };

  /* ------------------------------------------------------------------ */
  /* Formatting helpers                                                 */
  /* ------------------------------------------------------------------ */

  function qualityLabel(q) {
    if (q === 'max') return t('qualityMax');
    if (q === 'fast') return t('qualityFast');
    return t('qualityBalanced');
  }

  function modeLabel(m) {
    if (m === 'ai') return t('modeAiTitle');
    if (m === 'smart') return t('modeSmartTitle');
    return t('modeFastTitle');
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function clock(sec) {
    const total = Math.max(0, Math.round(Number(sec) || 0));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${fmtNum(m)}:${fmtNum(String(s).padStart(2, '0'))}`;
  }

  function clockAscii(sec) {
    const total = Math.max(0, Math.round(Number(sec) || 0));
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${m}:${String(s).padStart(2, '0')}`;
  }

  function formatDurationText(sec) {
    const s = Math.max(0, Number(sec) || 0);
    if (s < 60) return `${fmtNum(Math.max(1, Math.round(s)))} ${t('unitSec')}`;
    const m = Math.floor(s / 60);
    const r = Math.round(s % 60);
    return r ? t('unitMinSec', fmtNum(m), fmtNum(r)) : `${fmtNum(m)} ${t('unitMin')}`;
  }

  function formatBytes(bytes) {
    const b = Number(bytes) || 0;
    if (b >= 1024 * 1024 * 1024) return `${fmtNum((b / (1024 * 1024 * 1024)).toFixed(2))} ${t('unitGB')}`;
    if (b >= 1024 * 1024) return `${fmtNum((b / (1024 * 1024)).toFixed(1))} ${t('unitMB')}`;
    if (b >= 1024) return `${fmtNum(Math.round(b / 1024))} ${t('unitKB')}`;
    return `${fmtNum(b)} ${t('unitB')}`;
  }

  function formatSpeed(speed) {
    if (!speed || !Number.isFinite(speed) || speed <= 0) return '';
    return `×${fmtNum(speed >= 10 ? speed.toFixed(0) : speed.toFixed(1))}`;
  }

  function formatEta(seconds) {
    if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) return '';
    const s = Math.max(0, seconds);
    if (s < 1) return t('etaLessThanSec');
    if (s < 60) return `${fmtNum(Math.ceil(s))} ${t('unitSec')}`;
    return `${fmtNum(Math.ceil(s / 60))} ${t('unitMin')}`;
  }

  function baseName(p) {
    const parts = String(p || '').split(/[\\/]/);
    return parts[parts.length - 1] || '';
  }

  function pickPreviewTime(durationSec) {
    const d = Number(durationSec) || 0;
    if (d <= 0) return 0;
    const tSec = Math.min(Math.max(d * 0.25, 0.2), 30);
    return Math.min(tSec, Math.max(0, d - 0.1));
  }

  /**
   * Parses `ss`, `m:ss`, or `h:mm:ss` (supporting Persian/Arabic digits).
   * Returns `null` when empty, or `NaN` when invalid.
   */
  function parseTimeInput(raw) {
    const cleaned = String(raw || '')
      .replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 0x06f0))
      .replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x0660))
      .trim();
    if (!cleaned) return null;
    const parts = cleaned.split(':');
    if (parts.length > 3) return Number.NaN;
    let total = 0;
    for (let i = 0; i < parts.length; i += 1) {
      const n = Number(parts[i]);
      if (!Number.isFinite(n) || n < 0) return Number.NaN;
      total = total * 60 + n;
    }
    return total;
  }

  /* ------------------------------------------------------------------ */
  /* Output dimensions (mirrors upscale-core::filters::compute_output_size) */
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
    if (effW < effH) {
      const outW = evenRound(target);
      return { width: outW, height: evenRound((outW * effH) / effW) };
    }
    const outH = evenRound(target);
    return { width: evenRound((outH * effW) / effH), height: outH };
  }

  function isImageTab() {
    return state.mediaTab === 'image';
  }

  function isImageFilePath(p) {
    return IMAGE_EXT_RE.test(String(p || '').trim());
  }

  function imageFormatLabel(fmt) {
    if (fmt === 'jpg' || fmt === 'jpeg') return 'JPG';
    if (fmt === 'webp') return 'WebP';
    return 'PNG';
  }

  function computeImgOutDims(info, scale) {
    if (!info) return null;
    const w = Number(info.displayWidth || info.width) || 0;
    const h = Number(info.displayHeight || info.height) || 0;
    const s = Number(scale) === 4 ? 4 : 2;
    if (!w || !h) return null;
    return { width: w * s, height: h * s };
  }

  function applyMediaTabUI() {
    const img = isImageTab();
    document.body.classList.toggle('tab-image', img);
    if (el.mediaTabGroup) {
      el.mediaTabGroup.querySelectorAll('.media-tab').forEach((b) => {
        const active = b.dataset.tab === state.mediaTab;
        b.classList.toggle('active', active);
        b.setAttribute('aria-selected', active ? 'true' : 'false');
      });
    }
    document.querySelectorAll('.video-only').forEach((node) => node.classList.toggle('hidden', img));
    document.querySelectorAll('.image-only').forEach((node) => node.classList.toggle('hidden', !img));

    if (el.dropTitle) el.dropTitle.textContent = img ? t('dropTitleImage') : t('dropTitle');
    if (el.dropSub) el.dropSub.textContent = img ? t('dropSubImage') : t('dropSub');
    if (el.dropFormats) el.dropFormats.textContent = img ? IMAGE_FORMATS_LABEL : VIDEO_FORMATS_LABEL;
    if (el.pickBtn) el.pickBtn.textContent = img ? t('pickBtnImage') : t('pickBtn');
    if (el.fileLoadingText) el.fileLoadingText.textContent = img ? t('readingImage') : t('readingVideo');
    if (el.changeBtn) el.changeBtn.textContent = img ? t('changeBtnImage') : t('changeBtn');
    if (el.queueHint) el.queueHint.textContent = img ? t('queueHintSingleImage') : t('queueHintSingle');
    if (el.step1Title) el.step1Title.textContent = img ? t('stepImgScale') : t('stepRes');
    if (el.step2Title) el.step2Title.textContent = img ? t('stepImgFormat') : t('stepQuality');
    if (el.playBtnText) el.playBtnText.textContent = img ? t('playBtnImage') : t('playBtn');
    if (el.againBtn) el.againBtn.textContent = img ? t('againBtnImage') : t('againBtn');
    if (el.modeSmartDesc) el.modeSmartDesc.textContent = img ? t('modeSmartDescImage') : t('modeSmartDesc');
    if (el.modeAiDesc) el.modeAiDesc.textContent = img ? t('modeAiDescImage') : t('modeAiDesc');
    if (el.cmpSeekWrap) el.cmpSeekWrap.classList.toggle('hidden', img);
  }

  function setMediaTab(tab) {
    const next = tab === 'image' ? 'image' : 'video';
    if (next === state.mediaTab || state.status === 'busy') return;
    resetCompare();
    // Save current tab's workspace so switching back restores loaded files & results
    state.tabCache[state.mediaTab] = {
      info: state.info,
      queue: state.queue,
      result: state.result,
      error: state.error,
      status: state.status,
      trim: { ...state.trim },
      thumbSrc: el.thumb ? (el.thumb.getAttribute('src') || '') : '',
    };
    state.mediaTab = next;
    const cached = state.tabCache[next];
    if (cached) {
      state.info = cached.info;
      state.queue = cached.queue || [];
      state.result = cached.result;
      state.error = cached.error;
      state.status = cached.status || 'idle';
      state.trim = cached.trim || { startText: '', endText: '', startSec: null, endSec: null, valid: true };
      if (el.thumb) {
        if (cached.thumbSrc) el.thumb.src = cached.thumbSrc;
        else el.thumb.removeAttribute('src');
      }
    } else {
      state.info = null;
      state.queue = [];
      state.result = null;
      state.error = null;
      state.status = 'idle';
      resetTrim();
      if (el.thumb) el.thumb.removeAttribute('src');
    }
    state.queueRunning = false;
    state.queueIndex = -1;
    hideNotice();
    applyMediaTabUI();
    applySettingsToUI();
    renderFile();
    renderQueue();
    if (state.status === 'done' && state.result) {
      if (el.doneTitle) {
        el.doneTitle.textContent = state.queue.length > 1
          ? t('doneQueueTitle', fmtNum(state.queue.filter((x) => x.status === 'done').length), fmtNum(state.queue.length))
          : (isImageTab() ? t('doneTitleImage') : t('doneTitle'));
      }
      el.doneName.textContent = baseName(state.result.outputPath);
      el.doneName.title = state.result.outputPath || '';
      renderResultChips(state.result);
      showPanel('done');
    } else if (state.status === 'error' && state.error) {
      el.errorText.textContent = state.error.error || t('errUnexpected');
      showPanel('error');
    } else {
      showPanel('idle');
    }
    updateResLabels();
    updateSummary();
  }

  /* ------------------------------------------------------------------ */
  /* Language (FA / EN)                                                 */
  /* ------------------------------------------------------------------ */

  function applyLanguage() {
    const lang = i18n.setLang(state.settings.language || 'fa');
    document.querySelectorAll('[data-i18n]').forEach((node) => {
      const key = node.dataset.i18n;
      if (key) node.textContent = t(key);
    });
    document.querySelectorAll('[data-i18n-html]').forEach((node) => {
      const key = node.dataset.i18nHtml;
      if (key) node.innerHTML = t(key);
    });
    document.querySelectorAll('[data-step]').forEach((node) => {
      node.textContent = fmtNum(node.dataset.step);
    });
    if (el.langGroup) {
      el.langGroup.querySelectorAll('.lang-btn').forEach((b) => {
        const active = b.dataset.lang === lang;
        b.classList.toggle('active', active);
        b.setAttribute('aria-checked', active ? 'true' : 'false');
      });
    }
    el.appVersion.textContent = fmtNum(state.appInfo.version || '1.3.0');
    applyMediaTabUI();
    updateFooterPlatform();
    renderHardwareBar();
    updateResLabels();
    renderFile();
    renderQueue();
    updateTrimUI();
    updateSummary();
    if (state.status === 'busy' && state.progress) {
      setProgressUI(state.progress);
    }
  }

  function updateFooterPlatform() {
    if (!el.footerPlatform) return;
    const map = {
      win32: t('footerWin'),
      darwin: t('footerMac'),
      linux: t('footerLinux'),
    };
    el.footerPlatform.textContent = map[state.appInfo.platform] || t('footerDesktop');
  }

  /* ------------------------------------------------------------------ */
  /* Hardware capability bar                                            */
  /* ------------------------------------------------------------------ */

  function renderHardwareBar() {
    if (!el.hwGpuPill || !el.hwGpuText) return;
    const hw = state.hardware;
    el.hwGpuPill.classList.remove('ready', 'soft');
    if (!hw) {
      el.hwGpuText.textContent = t('hwDetecting');
    } else if (hw.hasHardwareGpu && hw.primaryGpu) {
      el.hwGpuPill.classList.add('ready');
      el.hwGpuText.textContent = t('hwGpuReady', hw.primaryGpu);
      el.hwGpuPill.title = hw.primaryGpu;
    } else if (hw.isSoftwareGpu && hw.primaryGpu) {
      el.hwGpuPill.classList.add('soft');
      el.hwGpuText.textContent = t('hwGpuSoftware', hw.primaryGpu);
      el.hwGpuPill.title = hw.primaryGpu;
    } else {
      el.hwGpuText.textContent = t('hwGpuNone');
    }

    if (el.hwEncodeWrap && el.hwEncodeToggle && el.hwEncodeText) {
      const pref = hw && hw.preferredEncoder;
      if (pref) {
        const label = ENCODER_LABELS[pref] || String(pref).toUpperCase();
        el.hwEncodeWrap.classList.add('available');
        el.hwEncodeWrap.classList.remove('disabled');
        el.hwEncodeToggle.disabled = false;
        el.hwEncodeToggle.checked = state.settings.hwEncode !== false;
        el.hwEncodeText.textContent = t('hwEncodeAvailable', label);
      } else {
        el.hwEncodeWrap.classList.remove('available');
        el.hwEncodeWrap.classList.add('disabled');
        el.hwEncodeToggle.disabled = true;
        el.hwEncodeToggle.checked = false;
        el.hwEncodeText.textContent = t('hwEncodeCpuOnly');
      }
    }
  }

  async function detectHardwareOnStartup() {
    if (typeof window.ups.detectHardware !== 'function') {
      state.hardware = {
        gpuDevices: [],
        primaryGpu: null,
        isSoftwareGpu: false,
        hasHardwareGpu: false,
        hwEncoders: [],
        preferredEncoder: null,
      };
      renderHardwareBar();
      return;
    }
    try {
      const caps = await window.ups.detectHardware();
      state.hardware = caps || null;
    } catch (_) {
      state.hardware = {
        gpuDevices: [],
        primaryGpu: null,
        isSoftwareGpu: false,
        hasHardwareGpu: false,
        hwEncoders: [],
        preferredEncoder: null,
      };
    }
    renderHardwareBar();
  }

  /* ------------------------------------------------------------------ */
  /* Toast & notice                                                     */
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
  /* Trim controls                                                      */
  /* ------------------------------------------------------------------ */

  function resetTrim() {
    state.trim = { startText: '', endText: '', startSec: null, endSec: null, valid: true };
    if (el.trimStart) el.trimStart.value = '';
    if (el.trimEnd) {
      el.trimEnd.value = '';
      el.trimEnd.placeholder = state.info ? clockAscii(state.info.durationSec) : '0:00';
    }
    updateTrimUI();
  }

  function updateTrimFromInputs() {
    if (!el.trimStart || !el.trimEnd) return;
    state.trim.startText = el.trimStart.value;
    state.trim.endText = el.trimEnd.value;
    const total = Number(state.info && state.info.durationSec) || 0;
    const s = parseTimeInput(state.trim.startText);
    const e = parseTimeInput(state.trim.endText);
    if (Number.isNaN(s) || Number.isNaN(e)) {
      state.trim.startSec = null;
      state.trim.endSec = null;
      state.trim.valid = false;
    } else if (s === null && e === null) {
      state.trim.startSec = null;
      state.trim.endSec = null;
      state.trim.valid = true;
    } else {
      const start = Math.max(0, s || 0);
      const end = e === null ? total : Math.min(total || e, e);
      if (total > 0 && (start >= total || end - start < 0.1)) {
        state.trim.startSec = null;
        state.trim.endSec = null;
        state.trim.valid = false;
      } else {
        state.trim.startSec = start;
        state.trim.endSec = end;
        state.trim.valid = true;
      }
    }
    updateTrimUI();
    updateSummary();
  }

  function updateTrimUI() {
    if (!el.trimStatus || !el.trimBar) return;
    // Trim applies to single-file video mode only
    el.trimBar.classList.toggle('hidden', isImageTab() || state.queue.length > 1);
    el.trimStatus.classList.remove('error');
    if (!state.trim.valid) {
      el.trimStatus.classList.add('error');
      el.trimStatus.textContent = t('trimInvalid');
      return;
    }
    if (state.trim.startSec !== null && state.trim.endSec !== null) {
      const dur = Math.max(0, state.trim.endSec - state.trim.startSec);
      el.trimStatus.textContent = t('trimActive', formatDurationText(dur));
    } else {
      el.trimStatus.textContent = '';
    }
  }

  /* ------------------------------------------------------------------ */
  /* Batch queue rendering                                              */
  /* ------------------------------------------------------------------ */

  function queueStatusLabel(status) {
    if (status === 'running') return t('queueStatusRunning');
    if (status === 'done') return t('queueStatusDone');
    if (status === 'error') return t('queueStatusError');
    if (status === 'cancelled') return t('queueStatusCancelled');
    return t('queueStatusQueued');
  }

  function renderQueue() {
    if (!el.queuePanel || !el.queueList) return;
    const hasItems = state.queue.length >= 1;
    el.queuePanel.classList.toggle('hidden', !hasItems);
    if (!hasItems) return;

    if (el.queueCountBadge) {
      el.queueCountBadge.textContent = fmtNum(state.queue.length);
    }
    if (el.queueHint) {
      el.queueHint.classList.toggle('hidden', state.queue.length > 1);
    }
    el.queueList.innerHTML = state.queue
      .map((item, idx) => {
        const meta = item.info
          ? (isImageTab()
            ? `${fmtNum(item.info.displayWidth || item.info.width)}×${fmtNum(item.info.displayHeight || item.info.height)} · ${item.info.format || 'IMG'}`
            : `${fmtNum(item.info.displayWidth || item.info.width)}×${fmtNum(item.info.displayHeight || item.info.height)} · ${clock(item.info.durationSec)}`)
          : '';
        const canRemove = state.status !== 'busy';
        const actions =
          item.status === 'done' && item.result && item.result.outputPath
            ? `<button type="button" class="btn ghost xs" data-q-reveal="${idx}">${escapeHtml(t('folderBtn'))}</button>`
            : '';
        const removeBtn = canRemove
          ? `<button type="button" class="queue-remove" data-q-remove="${idx}" aria-label="Remove">×</button>`
          : '';
        return `<li class="queue-item ${item.status}">
          <div class="queue-item-main">
            <span class="queue-item-name" title="${escapeHtml(item.path)}">${escapeHtml(baseName(item.path))}</span>
            <span class="queue-item-meta"><bdi>${meta}</bdi></span>
          </div>
          <div class="queue-item-right">
            ${actions}
            <span class="queue-badge ${item.status}">${escapeHtml(queueStatusLabel(item.status))}</span>
            ${removeBtn}
          </div>
        </li>`;
      })
      .join('');
    updateTrimUI();
  }

  /* ------------------------------------------------------------------ */
  /* State rendering                                                    */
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
    if (el.codecGroup) {
      el.codecGroup.querySelectorAll('.seg-btn').forEach((b) => {
        const active = b.dataset.value === (s.codec || 'h264');
        b.classList.toggle('active', active);
        b.setAttribute('aria-checked', active ? 'true' : 'false');
      });
    }
    if (el.preserveStreamsToggle) {
      el.preserveStreamsToggle.checked = s.preserveStreams !== false;
    }
    if (el.imgScaleGroup) {
      el.imgScaleGroup.querySelectorAll('.seg-btn').forEach((b) => {
        const active = Number(b.dataset.value) === (Number(s.imageScale) === 4 ? 4 : 2);
        b.classList.toggle('active', active);
        b.setAttribute('aria-checked', active ? 'true' : 'false');
      });
    }
    if (el.imgFormatGroup) {
      el.imgFormatGroup.querySelectorAll('.seg-btn').forEach((b) => {
        const active = b.dataset.value === (s.imageFormat || 'png');
        b.classList.toggle('active', active);
        b.setAttribute('aria-checked', active ? 'true' : 'false');
      });
    }
    if (el.aiModelSelect && s.aiModel) {
      el.aiModelSelect.value = s.aiModel;
    }
    el.aiOptions.classList.toggle('hidden', s.mode !== 'ai');
    renderHardwareBar();
    updateSummary();
  }

  function renderAiModels() {
    if (!el.aiModelSelect) return;
    const list = state.aiModels && state.aiModels.length
      ? state.aiModels
      : [{ id: 'realesr-animevideov3', label: 'Real-ESRGAN Fast (×2)', scale: 2, builtin: true }];
    el.aiModelSelect.innerHTML = list
      .map((m) => `<option value="${escapeHtml(m.id)}">${escapeHtml(m.label || m.id)}</option>`)
      .join('');
    const wanted = state.settings.aiModel || list[0].id;
    const exists = list.some((m) => m.id === wanted);
    el.aiModelSelect.value = exists ? wanted : list[0].id;
    if (!exists) {
      state.settings.aiModel = list[0].id;
    }
  }

  const RECOMMENDED_MODELS = [
    {
      id: 'realesr-animevideov3',
      name: 'Real-ESRGAN Fast',
      scale: '2×',
      size: '~1.3 MB',
      gpuFa: 'هر GPU یا CPU کم‌مصرف',
      gpuEn: 'Any GPU / CPU Eco',
      descFa: 'مدل داخلی پیش‌فرض؛ فوق‌العاده سریع و پایدار برای ویدیو با کمترین مصرف رم.',
      descEn: 'Built-in default; ultra-fast with strong temporal stability and minimal RAM.',
      builtin: true,
    },
    {
      id: 'upscayl-lite-4x',
      name: 'Upscayl Lite',
      scale: '4×',
      size: '~2.4 MB',
      gpuFa: 'گرافیک ۲ گیگ+',
      gpuEn: '2 GB+ GPU',
      descFa: 'بهترین ارتقای سبک ۴× برای ویدیوهای روزمره؛ شارپ‌تر از ۲× با مصرف کم VRAM.',
      descEn: 'Best lightweight 4× upgrade for everyday footage; sharper than 2× with low VRAM.',
      binUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.bin',
      paramUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/upscayl-lite-4x.param',
    },
    {
      id: 'digital-art-4x',
      name: 'Digital Art / Anime',
      scale: '4×',
      size: '~8.9 MB',
      gpuFa: 'گرافیک ۴ گیگ+',
      gpuEn: '4 GB+ GPU',
      descFa: 'خطوط تمیز و رنگ‌های یکدست برای انیمه، انیمیشن، رندرهای ۲D/۳D و ضبط صفحه‌نمایش.',
      descEn: 'Crisp lines & clean flat colors for anime, cartoons, 2D/3D renders & screen recordings.',
      binUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.bin',
      paramUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/digital-art-4x.param',
    },
    {
      id: 'ultrasharp-4x',
      name: '4x-UltraSharp',
      scale: '4×',
      size: '~33.5 MB',
      gpuFa: 'RTX 3060 / ۶ گیگ+',
      gpuEn: 'RTX 3060 / 6 GB+',
      descFa: 'حداکثر شارپنس و بازسازی بافت‌های ریز در ویدیوهای واقعی (چهره، پارچه، معماری).',
      descEn: 'Maximum sharpness & fine texture reconstruction on live-action footage.',
      binUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.bin',
      paramUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/ultrasharp-4x.param',
    },
    {
      id: 'remacri-4x',
      name: '4x-Remacri Filmic',
      scale: '4×',
      size: '~33.5 MB',
      gpuFa: 'RTX 3060 / ۶ گیگ+',
      gpuEn: 'RTX 3060 / 6 GB+',
      descFa: 'بافت طبیعی و سینمایی بدون تیزشدگی مصنوعی؛ عالی برای فیلم‌های قدیمی و فشرده.',
      descEn: 'Natural filmic detail without over-sharpening; great for old movies & compressed clips.',
      binUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.bin',
      paramUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/remacri-4x.param',
    },
    {
      id: 'high-fidelity-4x',
      name: 'High-Fidelity Photo',
      scale: '4×',
      size: '~33.5 MB',
      gpuFa: 'RTX 3060 / ۶ گیگ+',
      gpuEn: 'RTX 3060 / 6 GB+',
      descFa: 'بازسازی واقع‌گرایانه برای ویدیوهای دوربین کم‌نور، نویزدار یا کمی تار.',
      descEn: 'Photorealistic restoration for noisy, low-light, or soft camera footage.',
      binUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.bin',
      paramUrl: 'https://raw.githubusercontent.com/upscayl/upscayl/main/resources/models/high-fidelity-4x.param',
    },
  ];

  const downloadingModels = new Set();

  function renderModelGuide() {
    if (!el.modelsGuideList) return;
    const isEn = i18n.getLang() === 'en';
    const installedIds = new Set((state.aiModels || []).map((m) => m.id));
    el.modelsGuideList.innerHTML = RECOMMENDED_MODELS.map((m) => {
      const installed = m.builtin || installedIds.has(m.id);
      const isBusy = downloadingModels.has(m.id);
      const statusBadge = m.builtin
        ? `<span class="badge badge-teal">${escapeHtml(t('modelGuideBuiltin'))}</span>`
        : (installed ? `<span class="badge badge-teal">${escapeHtml(t('modelGuideInstalled'))}</span>` : '');
      const actions = m.builtin || installed
        ? ''
        : `<div class="model-card-actions">
            <button type="button" class="btn primary xs" data-download-model="${escapeHtml(m.id)}" ${isBusy ? 'disabled' : ''}>
              ${escapeHtml(isBusy ? t('modelGuideDownloading') : t('modelGuideDownloadBtn'))}
            </button>
          </div>`;
      return `<article class="model-card ${installed ? 'installed' : ''}">
        <div class="model-card-head">
          <span class="model-card-title">${escapeHtml(m.name)}</span>
          <span class="model-card-badges">
            <span class="badge badge-violet">${escapeHtml(m.scale)}</span>
            ${statusBadge}
          </span>
        </div>
        <div class="model-card-meta">
          <span><bdi>${escapeHtml(m.size)}</bdi></span>
          <span>•</span>
          <span>${escapeHtml(isEn ? m.gpuEn : m.gpuFa)}</span>
        </div>
        <p class="model-card-desc">${escapeHtml(isEn ? m.descEn : m.descFa)}</p>
        ${actions}
      </article>`;
    }).join('');
  }

  async function downloadRecommendedModel(modelId) {
    if (!modelId || downloadingModels.has(modelId)) return;
    const spec = RECOMMENDED_MODELS.find((m) => m.id === modelId);
    if (typeof window.ups.downloadAiModel !== 'function') return;
    downloadingModels.add(modelId);
    renderModelGuide();
    let res;
    try {
      res = await window.ups.downloadAiModel(modelId);
    } catch (err) {
      res = { ok: false, error: String(err || 'download error') };
    }
    downloadingModels.delete(modelId);
    if (res && res.ok) {
      if (Array.isArray(res.models) && res.models.length) {
        state.aiModels = res.models;
      } else {
        await refreshAiModels();
      }
      state.settings.aiModel = modelId;
      renderAiModels();
      applySettingsToUI();
      persistSettings();
      renderModelGuide();
      toast(t('modelDownloadDone', spec ? spec.name : modelId), 'success', 5000);
    } else {
      renderModelGuide();
      toast(t('modelDownloadFail', (res && res.error) || 'error'), 'error', 6000);
    }
  }

  function openModelGuide() {
    if (!el.modelsModal) return;
    renderModelGuide();
    el.modelsModal.classList.remove('hidden');
  }

  function closeModelGuide() {
    if (!el.modelsModal) return;
    el.modelsModal.classList.add('hidden');
  }

  async function refreshAiModels() {
    if (typeof window.ups.listAiModels !== 'function') {
      renderAiModels();
      return;
    }
    try {
      const res = await window.ups.listAiModels();
      if (res && Array.isArray(res.models) && res.models.length) {
        state.aiModels = res.models;
      }
    } catch (_) { /* ignore */ }
    renderAiModels();
    if (el.modelsModal && !el.modelsModal.classList.contains('hidden')) {
      renderModelGuide();
    }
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
      const dims = !isImageTab() ? computeOutDims(state.info, targetH) : null;
      if (dims) {
        sub.innerHTML = `<bdi>${fmtNum(dims.width)}×${fmtNum(dims.height)}</bdi>`;
      } else {
        sub.textContent = RES_LABELS[targetH] || '';
      }
    });
    if (el.imgScaleGroup) {
      el.imgScaleGroup.querySelectorAll('.seg-sub').forEach((sub) => {
        const scale = Number(sub.dataset.imgSub) === 4 ? 4 : 2;
        const dims = isImageTab() ? computeImgOutDims(state.info, scale) : null;
        if (dims) {
          sub.innerHTML = `<bdi>${fmtNum(dims.width)}×${fmtNum(dims.height)}</bdi>`;
        } else {
          sub.textContent = scale === 4 ? t('imgScale4Sub') : t('imgScale2Sub');
        }
      });
    }
  }

  function updateSummary() {
    const s = state.settings;
    const info = state.info;
    const img = isImageTab();
    if (!info) {
      el.summaryTitle.textContent = t('summaryIdleTitle');
      el.summarySub.textContent = img ? t('summaryIdleSubImage') : t('summaryIdleSub');
      if (el.startBtnText) el.startBtnText.textContent = t('startBtn');
      el.startBtn.disabled = true;
      return;
    }
    const mLabel = modeLabel(s.mode);
    const isBatch = state.queue.length > 1;
    const srcHtml = `<bdi>${fmtNum(info.displayWidth || info.width)}×${fmtNum(info.displayHeight || info.height)}</bdi>`;

    if (img) {
      const dims = computeImgOutDims(info, s.imageScale);
      const dimsHtml = dims ? `<bdi>${fmtNum(dims.width)}×${fmtNum(dims.height)}</bdi>` : '';
      const fmtLabel = imageFormatLabel(s.imageFormat);
      el.targetNote.innerHTML = `${escapeHtml(t('targetOutputPrefix'))} ${dimsHtml} · ${escapeHtml(mLabel)} · <bdi>${escapeHtml(fmtLabel)}</bdi>`;
      el.summaryTitle.textContent = isBatch
        ? t('summaryReadyQueueImageTitle', fmtNum(state.queue.length))
        : t('summaryReadyTitle');
      el.summarySub.innerHTML = t('summaryFromToImage', srcHtml, dimsHtml, escapeHtml(mLabel), escapeHtml(fmtLabel));
      if (el.startBtnText) {
        el.startBtnText.textContent = isBatch ? t('startQueueImageBtn', fmtNum(state.queue.length)) : t('startBtn');
      }
      el.startBtn.disabled = state.status === 'busy';
      return;
    }

    const dims = computeOutDims(info, s.targetHeight);
    const dimsHtml = dims ? `<bdi>${fmtNum(dims.width)}×${fmtNum(dims.height)}</bdi>` : '';
    const qLabel = qualityLabel(s.quality);
    const srcPixels = (Number(info.displayWidth) || Number(info.width) || 0) * (Number(info.displayHeight) || Number(info.height) || 0);
    const downscale = dims && srcPixels > 0 && dims.width * dims.height < srcPixels;
    const warnHtml = downscale ? ` · <span class="target-warn">${escapeHtml(t('targetWarnDownscale'))}</span>` : '';
    const targetLine = `${escapeHtml(t('targetOutputPrefix'))} ${dimsHtml} · ${escapeHtml(mLabel)} · ${escapeHtml(t('targetQualityPrefix'))} ${escapeHtml(qLabel)}${warnHtml}`;
    el.targetNote.innerHTML = targetLine;

    el.summaryTitle.textContent = isBatch
      ? t('summaryReadyQueueTitle', fmtNum(state.queue.length))
      : t('summaryReadyTitle');
    el.summarySub.innerHTML = t('summaryFromTo', srcHtml, dimsHtml, escapeHtml(mLabel), escapeHtml(qLabel));
    if (el.startBtnText) {
      el.startBtnText.textContent = isBatch ? t('startQueueBtn', fmtNum(state.queue.length)) : t('startBtn');
    }
    el.startBtn.disabled = state.status === 'busy' || (!isBatch && !state.trim.valid);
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
    chips.push(`<span class="chip"><bdi>${fmtNum(info.displayWidth || info.width)}×${fmtNum(info.displayHeight || info.height)}</bdi></span>`);
    if (isImageTab()) {
      if (info.format) chips.push(`<span class="chip">${t('chipFormat', escapeHtml(info.format))}</span>`);
      chips.push(`<span class="chip">${escapeHtml(formatBytes(info.sizeBytes))}</span>`);
    } else {
      if (el.trimEnd && !el.trimEnd.value) {
        el.trimEnd.placeholder = clockAscii(info.durationSec);
      }
      chips.push(`<span class="chip">${t('chipDuration', clock(info.durationSec))}</span>`);
      if (info.fpsText) chips.push(`<span class="chip">${t('chipFps', fmtNum(info.fpsText))}</span>`);
      chips.push(`<span class="chip">${escapeHtml(formatBytes(info.sizeBytes))}</span>`);
      if (info.hasAudio) {
        chips.push(`<span class="chip">${t('chipAudio', escapeHtml(String(info.audioCodec || 'AAC').toUpperCase()))}</span>`);
      } else {
        chips.push(`<span class="chip">${escapeHtml(t('chipNoAudio'))}</span>`);
      }
    }
    el.fileChips.innerHTML = chips.join('');
    updateTrimUI();
  }

  async function loadThumbnail(info) {
    el.thumb.removeAttribute('src');
    const previewTime = isImageTab() ? 0 : pickPreviewTime(info.durationSec);
    const res = await window.ups.thumbnail(info.path, previewTime);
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
  /* File & batch queue selection                                       */
  /* ------------------------------------------------------------------ */

  let selectSeq = 0;

  async function probeCurrentMedia(filePath) {
    if (isImageTab() && typeof window.ups.probeImage === 'function') {
      return window.ups.probeImage(filePath);
    }
    return window.ups.probe(filePath);
  }

  async function selectPath(filePath) {
    if (!filePath) return;
    if (state.status === 'busy') {
      toast(t('toastWaitBusy'), 'info');
      return;
    }
    const seq = ++selectSeq;
    resetCompare();
    el.dropEmpty.classList.add('hidden');
    el.fileView.classList.add('hidden');
    el.fileLoading.classList.remove('hidden');
    const res = await probeCurrentMedia(filePath);
    if (seq !== selectSeq) return;
    if (!res || !res.ok) {
      resetFileLoading();
      toast((res && res.error) || (isImageTab() ? t('toastProbeImageFailed') : t('toastProbeFailed')), 'error', 5000);
      return;
    }
    state.info = res.info;
    state.queue = [{ path: res.info.path, info: res.info, status: 'queued', result: null, error: null }];
    state.queueRunning = false;
    state.queueIndex = -1;
    state.result = null;
    state.error = null;
    state.status = 'idle';
    state.cancelRequested = false;
    resetTrim();
    hideNotice();
    if (!state.appInfo.aiAvailable && state.settings.mode === 'ai') {
      state.settings.mode = 'fast';
      persistSettings();
    }
    showPanel('idle');
    renderFile();
    renderQueue();
    loadThumbnail(res.info);
  }

  async function addPathsToQueue(paths, replace) {
    const clean = (Array.isArray(paths) ? paths : []).filter(Boolean);
    if (!clean.length) return;
    if (state.status === 'busy') {
      toast(t('toastWaitBusy'), 'info');
      return;
    }
    if (replace && clean.length === 1) {
      await selectPath(clean[0]);
      return;
    }
    if (replace) {
      state.queue = [];
      state.info = null;
    }
    let added = 0;
    for (const p of clean) {
      if (state.queue.some((item) => item.path === p)) continue;
      const res = await probeCurrentMedia(p);
      if (res && res.ok && res.info) {
        state.queue.push({ path: res.info.path, info: res.info, status: 'queued', result: null, error: null });
        added += 1;
      }
    }
    if (!state.queue.length) {
      toast(isImageTab() ? t('toastProbeImageFailed') : t('toastProbeFailed'), 'error', 5000);
      return;
    }
    state.info = state.queue[0].info;
    state.result = null;
    state.error = null;
    state.status = 'idle';
    state.queueRunning = false;
    state.queueIndex = -1;
    resetTrim();
    hideNotice();
    showPanel('idle');
    renderFile();
    renderQueue();
    loadThumbnail(state.info);
    if (added > 0 && state.queue.length > 1) {
      toast(isImageTab() ? t('toastAddedQueueImage', fmtNum(added)) : t('toastAddedQueue', fmtNum(added)), 'info');
    }
  }

  async function pickFile(appendToQueue = false) {
    if (state.status === 'busy') return;
    if (isImageTab() && typeof window.ups.pickImageFiles === 'function') {
      const res = await window.ups.pickImageFiles();
      if (res && !res.canceled && Array.isArray(res.paths) && res.paths.length) {
        await addPathsToQueue(res.paths, !appendToQueue);
      }
      return;
    }
    if (typeof window.ups.pickFiles === 'function') {
      const res = await window.ups.pickFiles();
      if (res && !res.canceled && Array.isArray(res.paths) && res.paths.length) {
        await addPathsToQueue(res.paths, !appendToQueue);
      }
      return;
    }
    const res = await window.ups.pickFile();
    if (res && !res.canceled && res.path) {
      if (appendToQueue) {
        await addPathsToQueue([res.path], false);
      } else {
        await selectPath(res.path);
      }
    }
  }

  /* ------------------------------------------------------------------ */
  /* Settings                                                           */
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
    if (patch.language !== undefined) {
      applyLanguage();
    }
    applySettingsToUI();
    persistSettings();
  }

  /* ------------------------------------------------------------------ */
  /* Start / Cancel / Done (single & batch queue)                       */
  /* ------------------------------------------------------------------ */

  function stageLabelsFor(p) {
    const stage = p.stage || 'encode';
    const img = p.mediaType === 'image' || isImageTab();
    if (img) {
      if (stage === 'ai') {
        return { title: t('stageImageAiTitle'), sub: t('stageImageAiSub') };
      }
      return { title: t('stageImageEncodeTitle'), sub: t('stageImageEncodeSub') };
    }
    if (stage === 'ai') {
      const active = Number(p.activeFramePercent) || 0;
      return active > 0
        ? { title: t('stageAiActiveTitle'), sub: t('stageAiActiveSub') }
        : { title: t('stageAiStartTitle'), sub: t('stageAiStartSub') };
    }
    if (stage === 'extract') {
      return { title: t('stageExtractTitle'), sub: t('stageExtractSub') };
    }
    if (stage === 'encode' && p.mode === 'ai') {
      return { title: t('stageEncodeAiTitle'), sub: t('stageEncodeAiSub') };
    }
    return { title: t('stageEncodeTitle'), sub: t('stageEncodeSub') };
  }

  function renderBusyStats() {
    const p = state.progress || {};
    const stage = p.stage || 'encode';
    const parts = [];
    if (state.queueRunning && state.queue.length > 1) {
      const qLabel = isImageTab()
        ? t('queueProgressImage', fmtNum(state.queueIndex + 1), fmtNum(state.queue.length))
        : t('queueProgress', fmtNum(state.queueIndex + 1), fmtNum(state.queue.length));
      parts.push(`<b>${escapeHtml(qLabel)}</b>`);
    }
    if (stage === 'ai') {
      if (p.framesTotal && !isImageTab()) {
        parts.push(t('statFrame', fmtNum(p.framesDone || 0), fmtNum(p.framesTotal)));
      }
      const active = Number(p.activeFramePercent) || 0;
      if (active > 0) {
        parts.push(t('statActiveFrame', fmtNum(Math.round(active))));
      }
    } else {
      const sp = formatSpeed(p.speed);
      if (sp) parts.push(t('statSpeed', sp));
    }
    if (state.startedAt) {
      const elapsed = Math.max(0, (Date.now() - state.startedAt) / 1000);
      parts.push(t('statElapsed', clock(elapsed)));
    }
    const eta = formatEta(p.etaSeconds);
    if (eta) parts.push(t('statEta', eta));
    el.busyStats.innerHTML = parts.join('<span class="sep">•</span>');
  }

  function setProgressUI(p) {
    const percent = Math.max(0, Math.min(100, Number(p.percent) || 0));
    const rounded = Math.round(percent);
    el.percentLabel.textContent = `${fmtNum(rounded)}${t('percentSuffix')}`;
    el.progressFill.style.width = `${percent}%`;
    el.progressBar.setAttribute('aria-valuenow', String(rounded));

    const labels = stageLabelsFor(p);
    el.stageLabel.textContent = labels.title;
    el.stageSub.textContent = labels.sub;
    renderBusyStats();
  }

  function enterBusy() {
    resetCompare();
    state.status = 'busy';
    state.startedAt = Date.now();
    state.progress = {
      percent: 0,
      stage: state.settings.mode === 'ai' ? (isImageTab() ? 'ai' : 'extract') : 'encode',
      mode: state.settings.mode,
      mediaType: isImageTab() ? 'image' : 'video',
      speed: null,
      etaSeconds: null,
    };
    state.result = null;
    state.error = null;
    state.cancelRequested = false;
    document.body.classList.add('is-busy');
    el.cancelBtn.disabled = false;
    el.cancelBtn.textContent = t('cancelBtn');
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
    el.cancelBtn.textContent = t('cancelBtn');
    updateSummary();
  }

  function buildStartPayload(inputPath, allowTrim) {
    if (isImageTab()) {
      return {
        inputPath,
        mediaType: 'image',
        mode: state.settings.mode,
        imageScale: Number(state.settings.imageScale) === 4 ? 4 : 2,
        imageFormat: state.settings.imageFormat || 'png',
        aiResource: state.settings.aiResource,
        aiModel: state.settings.aiModel || 'realesr-animevideov3',
      };
    }
    const payload = {
      inputPath,
      targetHeight: state.settings.targetHeight,
      mode: state.settings.mode,
      aiResource: state.settings.aiResource,
      aiModel: state.settings.aiModel || 'realesr-animevideov3',
      quality: state.settings.quality,
      codec: state.settings.codec || 'h264',
      preserveStreams: state.settings.preserveStreams !== false,
      hwEncode: state.settings.hwEncode !== false,
    };
    if (allowTrim && state.trim.valid && state.trim.startSec !== null && state.trim.endSec !== null) {
      payload.trimStartSec = state.trim.startSec;
      payload.trimEndSec = state.trim.endSec;
    }
    return payload;
  }

  async function dispatchCurrentItem(inputPath, allowTrim) {
    let res;
    try {
      res = await window.ups.start(buildStartPayload(inputPath, allowTrim));
    } catch (_) {
      res = { ok: false, error: t('errStartFailed') };
    }
    if (!res || !res.ok) {
      state.queueRunning = false;
      leaveBusy();
      state.status = 'error';
      state.error = { error: res && res.error === 'BUSY' ? t('errBusy') : (res && res.error) || t('errStartFailed') };
      el.errorText.textContent = state.error.error;
      showPanel('error');
      return;
    }
    if (state.progress && res.jobId !== undefined) state.progress.jobId = res.jobId;
  }

  async function startJob() {
    if (!state.info || state.status === 'busy') return;
    const isBatch = state.queue.length > 1;
    if (!isBatch && !state.trim.valid) return;

    if (isBatch) {
      state.queue.forEach((item) => {
        if (item.status !== 'done') item.status = 'queued';
      });
      const firstIdx = state.queue.findIndex((item) => item.status === 'queued');
      if (firstIdx < 0) return;
      state.queueRunning = true;
      state.queueIndex = firstIdx;
      state.queue[firstIdx].status = 'running';
      state.info = state.queue[firstIdx].info;
      renderFile();
      renderQueue();
      enterBusy();
      await dispatchCurrentItem(state.queue[firstIdx].path, false);
    } else {
      state.queueRunning = false;
      state.queueIndex = -1;
      enterBusy();
      await dispatchCurrentItem(state.info.path, true);
    }
  }

  async function cancelJob() {
    if (state.status !== 'busy' || state.cancelRequested) return;
    state.cancelRequested = true;
    el.cancelBtn.disabled = true;
    el.cancelBtn.textContent = t('cancellingBtn');
    try {
      await window.ups.cancel();
    } catch (_) { /* ignore */ }
  }

  function onProgress(p) {
    if (!p || state.status !== 'busy') return;
    if (p.jobId !== undefined && state.progress && state.progress.jobId !== undefined && p.jobId !== state.progress.jobId) return;
    if (p.stage === 'extract' && state.progress && (state.progress.stage === 'ai' || state.progress.stage === 'encode')) return;
    state.progress = { ...(state.progress || {}), ...p };
    state.lastProgressAt = Date.now();
    setProgressUI(state.progress);
  }

  function onNotice(n) {
    if (!n) return;
    if (n.type === 'ai_fallback') {
      showNotice('warn', t('noticeAiFallback'));
    }
  }

  async function onDone(result) {
    if (!result) return;
    state.lastProgressAt = Date.now();

    // Handle multi-video batch queue progression
    if (state.queueRunning && state.queue.length > 1 && state.queueIndex >= 0) {
      const current = state.queue[state.queueIndex];
      if (current) {
        if (result.status === 'done') {
          current.status = 'done';
          current.result = result;
        } else if (result.status === 'cancelled') {
          current.status = 'cancelled';
        } else {
          current.status = 'error';
          current.error = result.error || t('errUnexpected');
        }
      }
      renderQueue();

      if (result.status !== 'cancelled') {
        const nextIdx = state.queue.findIndex((item, idx) => idx > state.queueIndex && item.status === 'queued');
        if (nextIdx >= 0) {
          state.queueIndex = nextIdx;
          state.queue[nextIdx].status = 'running';
          state.info = state.queue[nextIdx].info;
          state.startedAt = Date.now();
          state.progress = {
            percent: 0,
            stage: state.settings.mode === 'ai' ? 'extract' : 'encode',
            mode: state.settings.mode,
            speed: null,
            etaSeconds: null,
          };
          renderFile();
          renderQueue();
          setProgressUI(state.progress);
          await dispatchCurrentItem(state.queue[nextIdx].path, false);
          return;
        }
      }

      // Queue finished or cancelled
      state.queueRunning = false;
      leaveBusy();
      if (result.status === 'cancelled') {
        state.status = 'idle';
        state.result = null;
        showPanel('idle');
        toast(t('toastCancelled'), 'info');
        renderQueue();
        updateSummary();
        return;
      }
      const okItems = state.queue.filter((item) => item.status === 'done');
      const lastOk = okItems[okItems.length - 1];
      if (lastOk && lastOk.result) {
        state.status = 'done';
        state.result = lastOk.result;
        if (el.doneTitle) el.doneTitle.textContent = t('doneQueueTitle', fmtNum(okItems.length), fmtNum(state.queue.length));
        el.doneName.textContent = baseName(lastOk.result.outputPath);
        el.doneName.title = lastOk.result.outputPath;
        renderResultChips(lastOk.result);
        showPanel('done');
        renderQueue();
        return;
      }
    }

    leaveBusy();
    if (result.status === 'done') {
      state.status = 'done';
      state.result = result;
      state.error = null;
      if (el.doneTitle) el.doneTitle.textContent = isImageTab() ? t('doneTitleImage') : t('doneTitle');
      el.doneName.textContent = baseName(result.outputPath);
      el.doneName.title = result.outputPath;
      const devices = result.aiStats && result.aiStats.gpuDevices;
      if (result.mode === 'ai' && state.settings.aiResource === 'auto' && isSoftwareGpuNames(devices)) {
        toast(t('toastSoftwareGpu'), 'info', 9000);
      }
      renderResultChips(result);
      showPanel('done');
      requestAnimationFrame(() => {
        try { el.donePanel.scrollIntoView({ behavior: 'smooth', block: 'nearest' }); } catch (_) { /* ignore */ }
      });
    } else if (result.status === 'cancelled') {
      state.status = 'idle';
      state.result = null;
      showPanel('idle');
      toast(t('toastCancelled'), 'info');
      updateSummary();
    } else {
      state.status = 'error';
      state.error = result;
      el.errorText.textContent = result.error || t('errUnexpected');
      showPanel('error');
      requestAnimationFrame(() => {
        try { el.errorPanel.scrollIntoView({ behavior: 'smooth', block: 'nearest' }); } catch (_) { /* ignore */ }
      });
    }
  }

  function renderResultChips(result) {
    const chips = [];
    if (result.outWidth && result.outHeight) {
      chips.push(`<span class="chip teal">${t('chipRes', fmtNum(result.outWidth), fmtNum(result.outHeight))}</span>`);
    }
    chips.push(`<span class="chip">${t('chipSize', escapeHtml(formatBytes(result.sizeBytes)))}</span>`);
    chips.push(`<span class="chip">${t('chipElapsed', escapeHtml(formatDurationText((result.elapsedMs || 0) / 1000)))}</span>`);
    chips.push(
      result.mode === 'ai'
        ? `<span class="chip violet">${escapeHtml(modeLabel('ai'))}</span>`
        : result.mode === 'smart'
          ? `<span class="chip teal">${escapeHtml(modeLabel('smart'))}</span>`
          : `<span class="chip">${escapeHtml(modeLabel('fast'))}</span>`
    );
    if (result.encoderUsed) {
      const encLabel = ENCODER_LABELS[result.encoderUsed] || result.encoderUsed;
      const isImg = result.mediaType === 'image' || isImageTab();
      chips.push(`<span class="chip">${isImg ? t('chipFormat', escapeHtml(encLabel)) : t('chipEncoder', escapeHtml(encLabel))}</span>`);
    }
    if (result.fallback) chips.push(`<span class="chip">${escapeHtml(t('chipFallback'))}</span>`);
    el.resultChips.innerHTML = chips.join('');
  }

  function resetToNew() {
    if (state.status === 'busy') return;
    resetCompare();
    state.info = null;
    state.queue = [];
    state.queueRunning = false;
    state.queueIndex = -1;
    state.result = null;
    state.error = null;
    state.status = 'idle';
    resetTrim();
    hideNotice();
    el.thumb.removeAttribute('src');
    renderFile();
    renderQueue();
    showPanel('idle');
    updateResLabels();
    updateSummary();
  }

  /* ------------------------------------------------------------------ */
  /* Before / After Compare Modal                                       */
  /* ------------------------------------------------------------------ */

  function setComparePosition(p) {
    const v = Math.max(0, Math.min(100, p));
    state.compare.p = v;
    el.compareStage.style.setProperty('--p', `${v}%`);
    el.cmpDivider.setAttribute('aria-valuenow', String(Math.round(v)));
  }

  function setCompareZoom(z) {
    const zoom = [1, 2, 4].includes(Number(z)) ? Number(z) : 1;
    state.compare.zoom = zoom;
    el.compareStage.style.setProperty('--zoom', String(zoom));
    if (el.cmpZoomGroup) {
      el.cmpZoomGroup.querySelectorAll('.zoom-btn').forEach((b) => {
        const active = Number(b.dataset.zoom) === zoom;
        b.classList.toggle('active', active);
        b.setAttribute('aria-checked', active ? 'true' : 'false');
      });
    }
  }

  async function fetchCompareFrame(outputPath, result, seekSec) {
    el.cmpLoading.classList.remove('hidden');
    el.cmpError.classList.add('hidden');
    el.compareSub.textContent = t('compareLoading');
    const img = isImageTab() || result.mediaType === 'image';
    if (el.cmpSeekWrap) el.cmpSeekWrap.classList.toggle('hidden', img);
    const payload = {
      inputPath: state.info.path,
      outputPath,
      targetHeight: result.targetHeight || state.settings.targetHeight,
      info: img ? null : state.info,
    };
    if (img) {
      payload.mediaType = 'image';
    } else if (typeof seekSec === 'number' && Number.isFinite(seekSec) && seekSec >= 0) {
      payload.timeSec = seekSec;
    }
    let res;
    try {
      res = await window.ups.compare(payload);
    } catch (_) {
      res = { ok: false, error: 'PREVIEW_FAILED' };
    }
    if (!state.compare.open || state.status !== 'done' || !state.result || state.result.outputPath !== outputPath) return;
    if (!res || !res.ok) {
      el.cmpLoading.classList.add('hidden');
      el.cmpError.classList.remove('hidden');
      el.cmpError.textContent = res && res.error === 'OUTPUT_NOT_FOUND' ? t('compareOutputMissing') : t('compareError');
      el.compareSub.textContent = t('compareUnavailable');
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
      ? t('compareOutAi')
      : (result.fallback ? t('compareOutFallback') : t('compareOutFast'));
    if (img) {
      el.compareSub.textContent = t('compareSubImage', outputLabel);
      return;
    }
    const dur = Number(res.durationSec) || Number(state.info.durationSec) || 0;
    const tSec = Number(res.timeSec) || 0;
    state.compare.timeSec = tSec;
    state.compare.durationSec = dur;
    if (el.cmpTimeSlider) {
      el.cmpTimeSlider.max = String(Math.max(0.2, dur));
      el.cmpTimeSlider.value = String(tSec);
    }
    if (el.cmpTimeReadout) {
      el.cmpTimeReadout.textContent = clockAscii(tSec);
    }
    el.compareSub.textContent = t('compareSubLine', fmtNum(Math.round(tSec)), outputLabel);
  }

  async function openCompare() {
    if (state.status !== 'done' || !state.info || !state.result || !state.result.outputPath) return;
    if (state.compare.open) return;
    const outputPath = state.result.outputPath;
    const result = state.result;
    state.compare.open = true;
    state.compare.loaded = false;
    el.compareModal.classList.remove('hidden');
    el.cmpBefore.removeAttribute('src');
    el.cmpAfter.removeAttribute('src');
    el.compareStage.style.aspectRatio = '';
    state.compare.p = 50;
    setComparePosition(50);
    setCompareZoom(1);
    await fetchCompareFrame(outputPath, result, null);
  }

  function resetCompare() {
    state.compare.open = false;
    state.compare.loaded = false;
    state.compare.dragging = false;
    state.compare.p = 50;
    state.compare.zoom = 1;
    el.compareModal.classList.add('hidden');
    el.cmpBefore.removeAttribute('src');
    el.cmpAfter.removeAttribute('src');
    el.cmpError.classList.add('hidden');
    el.cmpError.textContent = t('compareError');
    el.compareStage.style.aspectRatio = '';
    el.compareStage.style.setProperty('--zoom', '1');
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
  /* Event bindings                                                     */
  /* ------------------------------------------------------------------ */

  function bindEvents() {
    if (el.mediaTabGroup) {
      el.mediaTabGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.media-tab');
        if (btn && btn.dataset.tab) {
          setMediaTab(btn.dataset.tab);
        }
      });
    }

    if (el.langGroup) {
      el.langGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.lang-btn');
        if (btn && btn.dataset.lang) {
          updateSetting({ language: btn.dataset.lang });
        }
      });
    }

    el.dropEmpty.addEventListener('click', () => pickFile(false));
    el.pickBtn.addEventListener('click', (e) => {
      e.stopPropagation();
      pickFile(false);
    });
    el.changeBtn.addEventListener('click', () => pickFile(false));
    if (el.addQueueBtn) {
      el.addQueueBtn.addEventListener('click', () => pickFile(true));
    }
    if (el.queueAddBtn) {
      el.queueAddBtn.addEventListener('click', () => pickFile(true));
    }
    if (el.queueClearBtn) {
      el.queueClearBtn.addEventListener('click', () => {
        if (state.status === 'busy') return;
        resetToNew();
      });
    }
    if (el.queueList) {
      el.queueList.addEventListener('click', (e) => {
        const rm = e.target.closest('[data-q-remove]');
        if (rm && state.status !== 'busy') {
          const idx = Number(rm.dataset.qRemove);
          if (idx >= 0 && idx < state.queue.length) {
            state.queue.splice(idx, 1);
            if (!state.queue.length) {
              resetToNew();
            } else {
              state.info = state.queue[0].info;
              renderFile();
              renderQueue();
              updateSummary();
            }
          }
          return;
        }
        const rev = e.target.closest('[data-q-reveal]');
        if (rev) {
          const idx = Number(rev.dataset.qReveal);
          const item = state.queue[idx];
          if (item && item.result && item.result.outputPath) {
            window.ups.reveal(item.result.outputPath);
          }
        }
      });
    }

    if (el.trimStart) el.trimStart.addEventListener('input', updateTrimFromInputs);
    if (el.trimEnd) el.trimEnd.addEventListener('input', updateTrimFromInputs);
    if (el.trimResetBtn) el.trimResetBtn.addEventListener('click', () => {
      resetTrim();
      updateSummary();
    });

    if (el.hwEncodeToggle) {
      el.hwEncodeToggle.addEventListener('change', () => {
        updateSetting({ hwEncode: !!el.hwEncodeToggle.checked });
      });
    }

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

    // Settings
    el.resGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ targetHeight: Number(btn.dataset.value) });
    });
    if (el.imgScaleGroup) {
      el.imgScaleGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.seg-btn');
        if (btn) updateSetting({ imageScale: Number(btn.dataset.value) });
      });
    }
    el.qualityGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ quality: btn.dataset.value });
    });
    if (el.imgFormatGroup) {
      el.imgFormatGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.seg-btn');
        if (btn) updateSetting({ imageFormat: btn.dataset.value });
      });
    }
    if (el.codecGroup) {
      el.codecGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.seg-btn');
        if (btn) updateSetting({ codec: btn.dataset.value });
      });
    }
    if (el.preserveStreamsToggle) {
      el.preserveStreamsToggle.addEventListener('change', () => {
        updateSetting({ preserveStreams: !!el.preserveStreamsToggle.checked });
      });
    }
    if (el.aiModelSelect) {
      el.aiModelSelect.addEventListener('change', () => {
        updateSetting({ aiModel: el.aiModelSelect.value });
      });
    }
    if (el.openModelsDirBtn) {
      el.openModelsDirBtn.addEventListener('click', () => {
        if (typeof window.ups.openModelsDir === 'function') window.ups.openModelsDir();
      });
    }
    if (el.refreshModelsBtn) {
      el.refreshModelsBtn.addEventListener('click', () => refreshAiModels());
    }
    if (el.modelGuideBtn) {
      el.modelGuideBtn.addEventListener('click', openModelGuide);
    }
    if (el.modalOpenModelsDirBtn) {
      el.modalOpenModelsDirBtn.addEventListener('click', () => {
        if (typeof window.ups.openModelsDir === 'function') window.ups.openModelsDir();
      });
    }
    if (el.modalRefreshModelsBtn) {
      el.modalRefreshModelsBtn.addEventListener('click', () => refreshAiModels());
    }
    if (el.modelsModal) {
      el.modelsModal.addEventListener('click', (e) => {
        if (e.target.closest('[data-close-models]')) {
          closeModelGuide();
          return;
        }
        const dlBtn = e.target.closest('[data-download-model]');
        if (dlBtn && dlBtn.dataset.downloadModel) {
          downloadRecommendedModel(dlBtn.dataset.downloadModel);
        }
      });
    }
    if (el.cmpZoomGroup) {
      el.cmpZoomGroup.addEventListener('click', (e) => {
        const btn = e.target.closest('.zoom-btn');
        if (btn) setCompareZoom(Number(btn.dataset.zoom));
      });
    }
    if (el.cmpTimeSlider) {
      el.cmpTimeSlider.addEventListener('input', () => {
        if (el.cmpTimeReadout) el.cmpTimeReadout.textContent = clockAscii(Number(el.cmpTimeSlider.value));
      });
      el.cmpTimeSlider.addEventListener('change', () => {
        if (state.compare.open && state.result && state.result.outputPath) {
          fetchCompareFrame(state.result.outputPath, state.result, Number(el.cmpTimeSlider.value));
        }
      });
    }
    el.modeGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.mode-option');
      if (btn) updateSetting({ mode: btn.dataset.mode });
    });
    el.aiResourceGroup.addEventListener('click', (e) => {
      const btn = e.target.closest('.seg-btn');
      if (btn) updateSetting({ aiResource: btn.dataset.value });
    });

    // Native Tauri Drag & Drop (supports single & multi-file drops)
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
            toast(t('toastWaitBusy'), 'info');
            return;
          }
          const paths = Array.isArray(ev.paths) && ev.paths.length
            ? ev.paths
            : (ev.path ? [ev.path] : []);
          if (!paths.length) {
            toast(t('toastNoPath'), 'error');
            return;
          }
          // Auto-switch to the matching tab if dropped files are clearly images or videos
          const firstIsImage = isImageFilePath(paths[0]);
          if (firstIsImage && !isImageTab()) {
            setMediaTab('image');
          } else if (!firstIsImage && isImageTab()) {
            setMediaTab('video');
          }
          if (paths.length === 1 && state.queue.length <= 1) {
            await selectPath(paths[0]);
          } else {
            await addPathsToQueue(paths, state.queue.length === 0);
          }
        }
      });
      window.addEventListener('dragover', (e) => {
        if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files')) e.preventDefault();
      });
      window.addEventListener('drop', (e) => {
        if (e.dataTransfer && Array.from(e.dataTransfer.types || []).includes('Files')) e.preventDefault();
      });
    }

    // Modal
    el.compareModal.addEventListener('click', (e) => {
      if (e.target.closest('[data-close]')) closeCompare();
    });
    window.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        if (state.compare.open) closeCompare();
        if (el.modelsModal && !el.modelsModal.classList.contains('hidden')) closeModelGuide();
      }
    });
    bindCompareEvents();

    // Backend events
    window.ups.onProgress(onProgress);
    window.ups.onNotice(onNotice);
    window.ups.onDone(onDone);
  }

  /* ------------------------------------------------------------------ */
  /* Startup                                                            */
  /* ------------------------------------------------------------------ */

  async function init() {
    bindEvents();
    try {
      const [settings, appInfo] = await Promise.all([window.ups.getSettings(), window.ups.getAppInfo()]);
      if (settings) state.settings = { ...state.settings, ...settings };
      if (appInfo) state.appInfo = appInfo;
    } catch (_) { /* ignore */ }
    applyLanguage();
    applySettingsToUI();
    renderFile();
    renderQueue();
    showPanel('idle');
    updateResLabels();
    updateSummary();
    if (state.appInfo && state.appInfo.e2e) exposeTestHooks();
    if (!state.appInfo.hasTools) {
      showNotice('error', t('noToolsWarn'));
    }
    detectHardwareOnStartup();
    refreshAiModels();
  }

  function exposeTestHooks() {
    window.upsTest = { enabled: true };
    window.__upsSelectFile = selectPath;
    window.__upsAddPaths = (paths, replace = false) => addPathsToQueue(paths, replace);
    window.__upsSetTab = setMediaTab;
    window.__upsState = () => ({
      mediaTab: state.mediaTab,
      status: state.status,
      language: state.settings.language,
      hwEncode: state.settings.hwEncode,
      hardware: state.hardware,
      trim: { ...state.trim },
      queueLength: state.queue.length,
      queueStatuses: state.queue.map((q) => q.status),
      settings: { ...state.settings },
      info: state.info,
      result: state.result,
      error: state.error,
      progress: state.progress,
      busy: state.status === 'busy',
      compareOpen: !!state.compare.open && !el.compareModal.classList.contains('hidden'),
      compareLoaded: !!state.compare.loaded,
      compareP: state.compare.p,
      compareZoom: state.compare.zoom,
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
