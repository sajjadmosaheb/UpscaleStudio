'use strict';

/**
 * bridge.js — پل بین renderer و هستهٔ Tauri (جانشین preload.js در Electron)
 *
 * همان API شیء window.ups را ارائه می‌دهد تا app.js بدون تغییر ساختار کار کند.
 * فراخوانی‌ها با window.__TAURI__.core.invoke و رویدادها با
 * window.__TAURI__.event.listen انجام می‌شوند.
 * کشیدن و رهاکردن فایل به‌صورت بومی Tauri (onDragDropEvent) مدیریت می‌شود.
 */

(function () {
  const tauri = window.__TAURI__;
  const core = tauri && tauri.core;
  const eventApi = tauri && tauri.event;

  function invoke(cmd, args) {
    if (!core || typeof core.invoke !== 'function') {
      return Promise.reject(new Error('Tauri bridge is not available'));
    }
    return core.invoke(cmd, args);
  }

  function subscribe(channel, cb) {
    if (!eventApi || typeof eventApi.listen !== 'function') return () => {};
    let unlisten = null;
    let disposed = false;
    eventApi
      .listen(channel, (event) => {
        try {
          cb(event && event.payload);
        } catch (err) {
          console.error('listener error', err);
        }
      })
      .then((fn) => {
        if (disposed) {
          try { fn(); } catch (_) { /* ignore */ }
        } else {
          unlisten = fn;
        }
      })
      .catch((err) => console.error('listen error', err));
    return () => {
      disposed = true;
      if (unlisten) {
        try { unlisten(); } catch (_) { /* ignore */ }
        unlisten = null;
      }
    };
  }

  function getCurrentWebview() {
    try {
      if (tauri && tauri.webview && typeof tauri.webview.getCurrentWebview === 'function') {
        return tauri.webview.getCurrentWebview();
      }
    } catch (_) { /* ignore */ }
    return null;
  }

  const api = {
    // Electron's webUtils.getPathForFile has no equivalent in Tauri; drag & drop
    // is handled natively through onFileDrop below.
    getPathForFile() {
      return '';
    },
    getSettings: () => invoke('get_settings'),
    saveSettings: (s) => invoke('save_settings', { settings: s }),
    detectHardware: () => invoke('detect_hardware'),
    listAiModels: () => invoke('list_ai_models'),
    downloadAiModel: (modelId) => invoke('download_ai_model', { modelId }),
    openModelsDir: () => invoke('open_models_dir'),
    pickFile: () => invoke('pick_file'),
    pickFiles: () => invoke('pick_files'),
    pickImageFiles: () => invoke('pick_image_files'),
    probe: (filePath) => invoke('probe_video', { filePath }),
    probeImage: (filePath) => invoke('probe_image', { filePath }),
    thumbnail: (filePath, timeSec) => invoke('make_thumbnail', { filePath, timeSec }),
    compare: (opts) => invoke('make_compare', { opts }),
    start: (opts) => invoke('start_job', { opts }),
    cancel: () => invoke('cancel_job'),
    reveal: (filePath) => invoke('reveal_path', { filePath }),
    open: (filePath) => invoke('open_path', { filePath }),
    openUrl: (url) => invoke('open_external_url', { url }),
    getAppInfo: () => invoke('get_app_info'),
    onProgress: (cb) => subscribe('job:progress', cb),
    onDone: (cb) => subscribe('job:done', cb),
    onNotice: (cb) => subscribe('job:notice', cb),
    /**
     * Registers a native Tauri drag & drop listener.
     * `cb` receives `{ type: 'over' | 'leave' | 'drop', path?: string }`.
     * Returns an unsubscribe function.
     */
    onFileDrop(cb) {
      const wv = getCurrentWebview();
      if (!wv || typeof wv.onDragDropEvent !== 'function') return () => {};
      let unlisten = null;
      let disposed = false;
      wv.onDragDropEvent((event) => {
        const p = event && event.payload ? event.payload : event;
        if (!p || !p.type) return;
        try {
          if (p.type === 'enter' || p.type === 'over') {
            cb({ type: 'over' });
          } else if (p.type === 'drop') {
            const paths = Array.isArray(p.paths) ? p.paths : [];
            cb({ type: 'drop', path: paths[0] || '', paths });
          } else if (p.type === 'leave') {
            cb({ type: 'leave' });
          }
        } catch (err) {
          console.error('file drop listener error', err);
        }
      })
        .then((fn) => {
          if (disposed) {
            try { fn(); } catch (_) { /* ignore */ }
          } else {
            unlisten = fn;
          }
        })
        .catch((err) => console.error('file drop listen error', err));
      return () => {
        disposed = true;
        if (unlisten) {
          try { unlisten(); } catch (_) { /* ignore */ }
          unlisten = null;
        }
      };
    },
  };

  window.ups = api;
})();
