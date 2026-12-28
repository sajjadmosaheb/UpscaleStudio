#include <jni.h>
#include <android/bitmap.h>
#include <android/log.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>

#include "net.h"
#include "gpu.h"
#include "cpu.h"

#define LOG_TAG "UpscaleStudioNative"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)

namespace {

std::atomic<bool> g_cancelled{false};
std::mutex g_net_mutex;

struct CachedNet {
    std::string param_path;
    std::string bin_path;
    bool use_vulkan = false;
    std::unique_ptr<ncnn::Net> net;
    int input_index = -1;
    int output_index = -1;
};

CachedNet g_cache;

inline uint8_t clamp_u8(float v) {
    if (v <= 0.0f) return 0;
    if (v >= 255.0f) return 255;
    return static_cast<uint8_t>(v + 0.5f);
}

inline int clamp_i(int v, int lo, int hi) {
    return std::max(lo, std::min(v, hi));
}

bool ensure_model_loaded(const std::string& param_path,
                         const std::string& bin_path,
                         bool want_vulkan) {
    const int gpu_count = ncnn::get_gpu_count();
    const bool use_vulkan = want_vulkan && gpu_count > 0;

    if (g_cache.net &&
        g_cache.param_path == param_path &&
        g_cache.bin_path == bin_path &&
        g_cache.use_vulkan == use_vulkan) {
        return true;
    }

    g_cache.net.reset();
    g_cache.param_path.clear();
    g_cache.bin_path.clear();

    auto net = std::make_unique<ncnn::Net>();
    net->opt.use_vulkan_compute = use_vulkan;
    net->opt.use_fp16_packed = true;
    net->opt.use_fp16_storage = true;
    net->opt.use_fp16_arithmetic = false;
    net->opt.use_int8_storage = false;
    net->opt.num_threads = std::max(1, std::min(4, ncnn::get_big_cpu_count()));

    if (net->load_param(param_path.c_str()) != 0) {
        LOGE("Failed to load param: %s", param_path.c_str());
        return false;
    }
    if (net->load_model(bin_path.c_str()) != 0) {
        LOGE("Failed to load bin: %s", bin_path.c_str());
        return false;
    }

    const auto& in_idx = net->input_indexes();
    const auto& out_idx = net->output_indexes();
    if (in_idx.empty() || out_idx.empty()) {
        LOGE("Model has no input or output blobs");
        return false;
    }

    g_cache.input_index = in_idx[0];
    g_cache.output_index = out_idx[0];
    g_cache.param_path = param_path;
    g_cache.bin_path = bin_path;
    g_cache.use_vulkan = use_vulkan;
    g_cache.net = std::move(net);

    LOGI("Loaded NCNN model (%s), vulkan=%d", param_path.c_str(), use_vulkan ? 1 : 0);
    return true;
}

// Catmull-Rom cubic kernel for crisp image resampling
inline float cubic_weight(float x) {
    x = std::fabs(x);
    if (x < 1.0f) {
        return (1.5f * x - 2.5f) * x * x + 1.0f;
    } else if (x < 2.0f) {
        return ((-0.5f * x + 2.5f) * x - 4.0f) * x + 2.0f;
    }
    return 0.0f;
}

// Fast 3x3 edge-preserving spatial denoise (for Smart mode on compressed JPEG photos/frames)
void spatial_denoise_rgba(const uint8_t* src, uint8_t* dst, int w, int h, float sigma_color) {
    const float inv_2sigma2 = 1.0f / (2.0f * sigma_color * sigma_color);
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const int idx0 = (y * w + x) * 4;
            const float r0 = src[idx0];
            const float g0 = src[idx0 + 1];
            const float b0 = src[idx0 + 2];
            float sum_r = 0.0f, sum_g = 0.0f, sum_b = 0.0f, sum_w = 0.0f;
            for (int dy = -1; dy <= 1; ++dy) {
                const int yy = clamp_i(y + dy, 0, h - 1);
                for (int dx = -1; dx <= 1; ++dx) {
                    const int xx = clamp_i(x + dx, 0, w - 1);
                    const int idx = (yy * w + xx) * 4;
                    const float r = src[idx];
                    const float g = src[idx + 1];
                    const float b = src[idx + 2];
                    const float dr = r - r0;
                    const float dg = g - g0;
                    const float db = b - b0;
                    const float dist2 = (dr * dr + dg * dg + db * db) * (1.0f / 3.0f);
                    const float spatial = (dx == 0 && dy == 0) ? 1.5f : ((dx == 0 || dy == 0) ? 1.0f : 0.7f);
                    const float wgt = spatial * std::exp(-dist2 * inv_2sigma2);
                    sum_r += r * wgt;
                    sum_g += g * wgt;
                    sum_b += b * wgt;
                    sum_w += wgt;
                }
            }
            const float inv = sum_w > 0.0f ? (1.0f / sum_w) : 1.0f;
            dst[idx0] = clamp_u8(sum_r * inv);
            dst[idx0 + 1] = clamp_u8(sum_g * inv);
            dst[idx0 + 2] = clamp_u8(sum_b * inv);
            dst[idx0 + 3] = src[idx0 + 3];
        }
    }
}

// Separable Catmull-Rom resize on RGBA8888
void bicubic_resize_rgba(const uint8_t* src, int sw, int sh, uint8_t* dst, int dw, int dh) {
    std::vector<float> tmp(static_cast<size_t>(dw) * sh * 4);
    const float sx_scale = static_cast<float>(sw) / static_cast<float>(dw);
    const float sy_scale = static_cast<float>(sh) / static_cast<float>(dh);

    // Horizontal pass
    for (int x = 0; x < dw; ++x) {
        const float fx = (x + 0.5f) * sx_scale - 0.5f;
        const int ix = static_cast<int>(std::floor(fx));
        const float frac = fx - ix;
        float wx[4];
        int xs[4];
        float wsum = 0.0f;
        for (int k = 0; k < 4; ++k) {
            wx[k] = cubic_weight(frac - (k - 1));
            xs[k] = clamp_i(ix + k - 1, 0, sw - 1);
            wsum += wx[k];
        }
        const float inv_w = wsum != 0.0f ? (1.0f / wsum) : 1.0f;
        for (int k = 0; k < 4; ++k) wx[k] *= inv_w;

        for (int y = 0; y < sh; ++y) {
            const uint8_t* row = src + static_cast<size_t>(y) * sw * 4;
            float c0 = 0, c1 = 0, c2 = 0, c3 = 0;
            for (int k = 0; k < 4; ++k) {
                const uint8_t* p = row + xs[k] * 4;
                const float w = wx[k];
                c0 += p[0] * w;
                c1 += p[1] * w;
                c2 += p[2] * w;
                c3 += p[3] * w;
            }
            float* out = &tmp[(static_cast<size_t>(y) * dw + x) * 4];
            out[0] = c0;
            out[1] = c1;
            out[2] = c2;
            out[3] = c3;
        }
    }

    // Vertical pass
    for (int y = 0; y < dh; ++y) {
        const float fy = (y + 0.5f) * sy_scale - 0.5f;
        const int iy = static_cast<int>(std::floor(fy));
        const float frac = fy - iy;
        float wy[4];
        int ys[4];
        float wsum = 0.0f;
        for (int k = 0; k < 4; ++k) {
            wy[k] = cubic_weight(frac - (k - 1));
            ys[k] = clamp_i(iy + k - 1, 0, sh - 1);
            wsum += wy[k];
        }
        const float inv_w = wsum != 0.0f ? (1.0f / wsum) : 1.0f;
        for (int k = 0; k < 4; ++k) wy[k] *= inv_w;

        uint8_t* out_row = dst + static_cast<size_t>(y) * dw * 4;
        for (int x = 0; x < dw; ++x) {
            float c0 = 0, c1 = 0, c2 = 0, c3 = 0;
            for (int k = 0; k < 4; ++k) {
                const float* p = &tmp[(static_cast<size_t>(ys[k]) * dw + x) * 4];
                const float w = wy[k];
                c0 += p[0] * w;
                c1 += p[1] * w;
                c2 += p[2] * w;
                c3 += p[3] * w;
            }
            uint8_t* out = out_row + x * 4;
            out[0] = clamp_u8(c0);
            out[1] = clamp_u8(c1);
            out[2] = clamp_u8(c2);
            out[3] = clamp_u8(c3);
        }
    }
}

// Contrast-Adaptive Sharpening (CAS) + subtle perceptual contrast/saturation lift
void apply_cas_and_clarity(const uint8_t* src, uint8_t* dst, int w, int h, float sharpness, float contrast, float sat) {
    const float peak = -1.0f / (8.0f - 3.0f * std::clamp(sharpness, 0.0f, 1.0f));
    for (int y = 0; y < h; ++y) {
        const int ym = std::max(0, y - 1);
        const int yp = std::min(h - 1, y + 1);
        for (int x = 0; x < w; ++x) {
            const int xm = std::max(0, x - 1);
            const int xp = std::min(w - 1, x + 1);
            const uint8_t* c = src + (static_cast<size_t>(y) * w + x) * 4;
            const uint8_t* n = src + (static_cast<size_t>(ym) * w + x) * 4;
            const uint8_t* s = src + (static_cast<size_t>(yp) * w + x) * 4;
            const uint8_t* l = src + (static_cast<size_t>(y) * w + xm) * 4;
            const uint8_t* r = src + (static_cast<size_t>(y) * w + xp) * 4;

            float out_rgb[3];
            for (int ch = 0; ch < 3; ++ch) {
                const float fc = c[ch] / 255.0f;
                const float fn = n[ch] / 255.0f;
                const float fs = s[ch] / 255.0f;
                const float fl = l[ch] / 255.0f;
                const float fr = r[ch] / 255.0f;
                const float mn = std::min({fc, fn, fs, fl, fr});
                const float mx = std::max({fc, fn, fs, fl, fr});
                const float amp = std::sqrt(std::clamp(std::min(mn, 1.0f - mx) / std::max(mx, 1e-4f), 0.0f, 1.0f));
                const float w_cas = amp * peak;
                const float val = ((fn + fs + fl + fr) * w_cas + fc) / (1.0f + 4.0f * w_cas);
                out_rgb[ch] = std::clamp(val, 0.0f, 1.0f);
            }

            // Subtle perceptual contrast & saturation lift
            const float luma = 0.299f * out_rgb[0] + 0.587f * out_rgb[1] + 0.114f * out_rgb[2];
            uint8_t* out = dst + (static_cast<size_t>(y) * w + x) * 4;
            for (int ch = 0; ch < 3; ++ch) {
                float v = luma + (out_rgb[ch] - luma) * sat;
                v = (v - 0.5f) * contrast + 0.5f;
                out[ch] = clamp_u8(v * 255.0f);
            }
            out[3] = c[3];
        }
    }
}

} // namespace

extern "C" {

JNIEXPORT jstring JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeGetVulkanInfo(JNIEnv* env, jclass) {
    const int count = ncnn::get_gpu_count();
    if (count <= 0) {
        return env->NewStringUTF("");
    }
    const ncnn::GpuInfo& info = ncnn::get_gpu_info(0);
    return env->NewStringUTF(info.device_name());
}

JNIEXPORT void JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeCancel(JNIEnv*, jclass) {
    g_cancelled.store(true, std::memory_order_seq_cst);
}

JNIEXPORT void JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeResetCancel(JNIEnv*, jclass) {
    g_cancelled.store(false, std::memory_order_seq_cst);
}

JNIEXPORT jint JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeUpscaleBitmap(
    JNIEnv* env,
    jclass,
    jstring j_param_path,
    jstring j_bin_path,
    jint model_scale,
    jint tile_size,
    jboolean j_use_vulkan,
    jobject in_bitmap,
    jobject out_bitmap,
    jobject progress_cb) {

    g_cancelled.store(false, std::memory_order_seq_cst);

    const char* param_c = env->GetStringUTFChars(j_param_path, nullptr);
    const char* bin_c = env->GetStringUTFChars(j_bin_path, nullptr);
    std::string param_path(param_c ? param_c : "");
    std::string bin_path(bin_c ? bin_c : "");
    if (param_c) env->ReleaseStringUTFChars(j_param_path, param_c);
    if (bin_c) env->ReleaseStringUTFChars(j_bin_path, bin_c);

    AndroidBitmapInfo in_info{}, out_info{};
    if (AndroidBitmap_getInfo(env, in_bitmap, &in_info) != ANDROID_BITMAP_RESULT_SUCCESS ||
        AndroidBitmap_getInfo(env, out_bitmap, &out_info) != ANDROID_BITMAP_RESULT_SUCCESS) {
        return -1;
    }
    if (in_info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 ||
        out_info.format != ANDROID_BITMAP_FORMAT_RGBA_8888) {
        return -3;
    }

    const int scale = (model_scale == 4) ? 4 : 2;
    const int w = static_cast<int>(in_info.width);
    const int h = static_cast<int>(in_info.height);
    const int out_w = static_cast<int>(out_info.width);
    const int out_h = static_cast<int>(out_info.height);
    if (out_w != w * scale || out_h != h * scale) {
        LOGE("Output bitmap size mismatch: expected %dx%d got %dx%d", w * scale, h * scale, out_w, out_h);
        return -4;
    }

    void* in_pixels_raw = nullptr;
    void* out_pixels_raw = nullptr;
    if (AndroidBitmap_lockPixels(env, in_bitmap, &in_pixels_raw) != ANDROID_BITMAP_RESULT_SUCCESS) {
        return -5;
    }
    if (AndroidBitmap_lockPixels(env, out_bitmap, &out_pixels_raw) != ANDROID_BITMAP_RESULT_SUCCESS) {
        AndroidBitmap_unlockPixels(env, in_bitmap);
        return -5;
    }

    jmethodID on_progress_mid = nullptr;
    if (progress_cb != nullptr) {
        jclass cb_cls = env->GetObjectClass(progress_cb);
        if (cb_cls) {
            on_progress_mid = env->GetMethodID(cb_cls, "onProgress", "(II)V");
            env->DeleteLocalRef(cb_cls);
        }
    }

    int rc = 0;
    {
        std::lock_guard<std::mutex> lock(g_net_mutex);
        if (!ensure_model_loaded(param_path, bin_path, j_use_vulkan == JNI_TRUE)) {
            rc = -6;
        } else {
            const auto* src = static_cast<const uint8_t*>(in_pixels_raw);
            auto* dst = static_cast<uint8_t*>(out_pixels_raw);
            const int src_stride = static_cast<int>(in_info.stride);
            const int dst_stride = static_cast<int>(out_info.stride);

            const int tile = std::clamp(static_cast<int>(tile_size), 64, 400);
            const int pad = 10;
            const int tiles_x = (w + tile - 1) / tile;
            const int tiles_y = (h + tile - 1) / tile;
            const int total_tiles = tiles_x * tiles_y;
            int done_tiles = 0;

            const float norm_vals[3] = {1.0f / 255.0f, 1.0f / 255.0f, 1.0f / 255.0f};
            const float denorm_vals[3] = {255.0f, 255.0f, 255.0f};

            for (int ty = 0; ty < tiles_y && rc == 0; ++ty) {
                for (int tx = 0; tx < tiles_x && rc == 0; ++tx) {
                    if (g_cancelled.load(std::memory_order_seq_cst)) {
                        rc = -2;
                        break;
                    }

                    const int x0 = tx * tile;
                    const int y0 = ty * tile;
                    const int x1 = std::min(x0 + tile, w);
                    const int y1 = std::min(y0 + tile, h);

                    const int px0 = std::max(0, x0 - pad);
                    const int py0 = std::max(0, y0 - pad);
                    const int px1 = std::min(w, x1 + pad);
                    const int py1 = std::min(h, y1 + pad);
                    const int pw = px1 - px0;
                    const int ph = py1 - py0;

                    // Pack RGBA tile into tightly-packed RGB buffer
                    std::vector<uint8_t> tile_rgb(static_cast<size_t>(pw) * ph * 3);
                    for (int row = 0; row < ph; ++row) {
                        const uint8_t* srow = src + static_cast<size_t>(py0 + row) * src_stride + px0 * 4;
                        uint8_t* drow = &tile_rgb[static_cast<size_t>(row) * pw * 3];
                        for (int col = 0; col < pw; ++col) {
                            drow[col * 3] = srow[col * 4];
                            drow[col * 3 + 1] = srow[col * 4 + 1];
                            drow[col * 3 + 2] = srow[col * 4 + 2];
                        }
                    }

                    ncnn::Mat in_mat = ncnn::Mat::from_pixels(tile_rgb.data(), ncnn::Mat::PIXEL_RGB, pw, ph);
                    in_mat.substract_mean_normalize(nullptr, norm_vals);

                    ncnn::Extractor ex = g_cache.net->create_extractor();
                    ex.input(g_cache.input_index, in_mat);

                    ncnn::Mat out_mat;
                    if (ex.extract(g_cache.output_index, out_mat) != 0 || out_mat.empty()) {
                        LOGE("NCNN extract failed on tile (%d,%d)", tx, ty);
                        rc = -7;
                        break;
                    }

                    out_mat.substract_mean_normalize(nullptr, denorm_vals);
                    std::vector<uint8_t> out_rgb(static_cast<size_t>(out_mat.w) * out_mat.h * 3);
                    out_mat.to_pixels(out_rgb.data(), ncnn::Mat::PIXEL_RGB);

                    const int crop_x = (x0 - px0) * scale;
                    const int crop_y = (y0 - py0) * scale;
                    const int copy_w = (x1 - x0) * scale;
                    const int copy_h = (y1 - y0) * scale;

                    for (int row = 0; row < copy_h; ++row) {
                        const int sy = std::min(crop_y + row, out_mat.h - 1);
                        const int dy = y0 * scale + row;
                        const int src_alpha_y = std::min(y0 + row / scale, h - 1);
                        const uint8_t* arow = src + static_cast<size_t>(src_alpha_y) * src_stride;
                        const uint8_t* orow = &out_rgb[static_cast<size_t>(sy) * out_mat.w * 3];
                        uint8_t* drow = dst + static_cast<size_t>(dy) * dst_stride + x0 * scale * 4;
                        for (int col = 0; col < copy_w; ++col) {
                            const int sx = std::min(crop_x + col, out_mat.w - 1);
                            const int src_alpha_x = std::min(x0 + col / scale, w - 1);
                            drow[col * 4] = orow[sx * 3];
                            drow[col * 4 + 1] = orow[sx * 3 + 1];
                            drow[col * 4 + 2] = orow[sx * 3 + 2];
                            drow[col * 4 + 3] = arow[src_alpha_x * 4 + 3];
                        }
                    }

                    done_tiles += 1;
                    if (progress_cb && on_progress_mid) {
                        env->CallVoidMethod(progress_cb, on_progress_mid, done_tiles, total_tiles);
                        if (env->ExceptionCheck()) {
                            env->ExceptionClear();
                        }
                    }
                }
            }
        }
    }

    AndroidBitmap_unlockPixels(env, out_bitmap);
    AndroidBitmap_unlockPixels(env, in_bitmap);
    return rc;
}

JNIEXPORT jint JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeEnhanceBitmap(
    JNIEnv* env,
    jclass,
    jobject in_bitmap,
    jobject out_bitmap,
    jboolean j_smart) {

    AndroidBitmapInfo in_info{}, out_info{};
    if (AndroidBitmap_getInfo(env, in_bitmap, &in_info) != ANDROID_BITMAP_RESULT_SUCCESS ||
        AndroidBitmap_getInfo(env, out_bitmap, &out_info) != ANDROID_BITMAP_RESULT_SUCCESS) {
        return -1;
    }
    if (in_info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 ||
        out_info.format != ANDROID_BITMAP_FORMAT_RGBA_8888) {
        return -2;
    }

    void* in_raw = nullptr;
    void* out_raw = nullptr;
    if (AndroidBitmap_lockPixels(env, in_bitmap, &in_raw) != ANDROID_BITMAP_RESULT_SUCCESS) {
        return -3;
    }
    if (AndroidBitmap_lockPixels(env, out_bitmap, &out_raw) != ANDROID_BITMAP_RESULT_SUCCESS) {
        AndroidBitmap_unlockPixels(env, in_bitmap);
        return -3;
    }

    const int sw = static_cast<int>(in_info.width);
    const int sh = static_cast<int>(in_info.height);
    const int dw = static_cast<int>(out_info.width);
    const int dh = static_cast<int>(out_info.height);
    const bool smart = (j_smart == JNI_TRUE);

    // Compact source rows in case stride > width * 4
    std::vector<uint8_t> src_compact(static_cast<size_t>(sw) * sh * 4);
    for (int y = 0; y < sh; ++y) {
        std::memcpy(
            &src_compact[static_cast<size_t>(y) * sw * 4],
            static_cast<const uint8_t*>(in_raw) + static_cast<size_t>(y) * in_info.stride,
            static_cast<size_t>(sw) * 4);
    }

    const uint8_t* resize_in = src_compact.data();
    std::vector<uint8_t> denoised;
    if (smart) {
        denoised.resize(src_compact.size());
        spatial_denoise_rgba(src_compact.data(), denoised.data(), sw, sh, 18.0f);
        resize_in = denoised.data();
    }

    std::vector<uint8_t> resized(static_cast<size_t>(dw) * dh * 4);
    bicubic_resize_rgba(resize_in, sw, sh, resized.data(), dw, dh);

    std::vector<uint8_t> final_buf(resized.size());
    if (smart) {
        apply_cas_and_clarity(resized.data(), final_buf.data(), dw, dh, 0.92f, 1.045f, 1.06f);
    } else {
        apply_cas_and_clarity(resized.data(), final_buf.data(), dw, dh, 0.72f, 1.025f, 1.035f);
    }

    for (int y = 0; y < dh; ++y) {
        std::memcpy(
            static_cast<uint8_t*>(out_raw) + static_cast<size_t>(y) * out_info.stride,
            &final_buf[static_cast<size_t>(y) * dw * 4],
            static_cast<size_t>(dw) * 4);
    }

    AndroidBitmap_unlockPixels(env, out_bitmap);
    AndroidBitmap_unlockPixels(env, in_bitmap);
    return 0;
}

JNIEXPORT jint JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeYuvToBitmap(
    JNIEnv* env,
    jclass,
    jobject y_buf,
    jobject u_buf,
    jobject v_buf,
    jint y_row_stride,
    jint uv_row_stride,
    jint uv_pixel_stride,
    jint width,
    jint height,
    jobject out_bitmap) {

    const auto* y_ptr = static_cast<const uint8_t*>(env->GetDirectBufferAddress(y_buf));
    const auto* u_ptr = static_cast<const uint8_t*>(env->GetDirectBufferAddress(u_buf));
    const auto* v_ptr = static_cast<const uint8_t*>(env->GetDirectBufferAddress(v_buf));
    if (!y_ptr || !u_ptr || !v_ptr) return -1;

    AndroidBitmapInfo info{};
    if (AndroidBitmap_getInfo(env, out_bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS) return -2;
    void* out_raw = nullptr;
    if (AndroidBitmap_lockPixels(env, out_bitmap, &out_raw) != ANDROID_BITMAP_RESULT_SUCCESS) return -3;

    for (int y = 0; y < height; ++y) {
        uint8_t* dst = static_cast<uint8_t*>(out_raw) + static_cast<size_t>(y) * info.stride;
        const uint8_t* yr = y_ptr + static_cast<size_t>(y) * y_row_stride;
        const int uvy = y >> 1;
        const uint8_t* ur = u_ptr + static_cast<size_t>(uvy) * uv_row_stride;
        const uint8_t* vr = v_ptr + static_cast<size_t>(uvy) * uv_row_stride;
        for (int x = 0; x < width; ++x) {
            const int Y = static_cast<int>(yr[x]) - 16;
            const int uvx = (x >> 1) * uv_pixel_stride;
            const int U = static_cast<int>(ur[uvx]) - 128;
            const int V = static_cast<int>(vr[uvx]) - 128;
            const int y1192 = 1192 * std::max(0, Y);
            const int r = (y1192 + 1634 * V) >> 10;
            const int g = (y1192 - 833 * V - 400 * U) >> 10;
            const int b = (y1192 + 2066 * U) >> 10;
            dst[x * 4] = static_cast<uint8_t>(clamp_i(r, 0, 255));
            dst[x * 4 + 1] = static_cast<uint8_t>(clamp_i(g, 0, 255));
            dst[x * 4 + 2] = static_cast<uint8_t>(clamp_i(b, 0, 255));
            dst[x * 4 + 3] = 255;
        }
    }

    AndroidBitmap_unlockPixels(env, out_bitmap);
    return 0;
}

JNIEXPORT jint JNICALL
Java_com_upscalestudio_app_engine_NativeUpscaler_nativeBitmapToYuv420(
    JNIEnv* env,
    jclass,
    jobject in_bitmap,
    jbyteArray out_yuv,
    jboolean semi_planar) {

    AndroidBitmapInfo info{};
    if (AndroidBitmap_getInfo(env, in_bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS) return -1;
    void* in_raw = nullptr;
    if (AndroidBitmap_lockPixels(env, in_bitmap, &in_raw) != ANDROID_BITMAP_RESULT_SUCCESS) return -2;

    const int w = static_cast<int>(info.width);
    const int h = static_cast<int>(info.height);
    const int frame_size = w * h;
    jbyte* yuv_bytes = env->GetByteArrayElements(out_yuv, nullptr);
    if (!yuv_bytes) {
        AndroidBitmap_unlockPixels(env, in_bitmap);
        return -3;
    }

    auto* dst = reinterpret_cast<uint8_t*>(yuv_bytes);
    uint8_t* y_plane = dst;
    uint8_t* uv_plane = dst + frame_size;
    uint8_t* v_plane = dst + frame_size + (frame_size / 4);
    const bool nv12 = (semi_planar == JNI_TRUE);

    int uv_idx = 0;
    for (int y = 0; y < h; ++y) {
        const uint8_t* row = static_cast<const uint8_t*>(in_raw) + static_cast<size_t>(y) * info.stride;
        for (int x = 0; x < w; ++x) {
            const int r = row[x * 4];
            const int g = row[x * 4 + 1];
            const int b = row[x * 4 + 2];
            const int Y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            y_plane[y * w + x] = static_cast<uint8_t>(clamp_i(Y, 0, 255));
            if ((y & 1) == 0 && (x & 1) == 0) {
                const int U = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
                const int V = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
                if (nv12) {
                    uv_plane[uv_idx++] = static_cast<uint8_t>(clamp_i(U, 0, 255));
                    uv_plane[uv_idx++] = static_cast<uint8_t>(clamp_i(V, 0, 255));
                } else {
                    uv_plane[uv_idx] = static_cast<uint8_t>(clamp_i(U, 0, 255));
                    v_plane[uv_idx] = static_cast<uint8_t>(clamp_i(V, 0, 255));
                    uv_idx++;
                }
            }
        }
    }

    env->ReleaseByteArrayElements(out_yuv, yuv_bytes, 0);
    AndroidBitmap_unlockPixels(env, in_bitmap);
    return 0;
}

} // extern "C"
