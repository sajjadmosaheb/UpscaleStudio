cmake_minimum_required(VERSION 3.22.1)
project(upscalestudio_native LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(ncnn_DIR "${CMAKE_CURRENT_SOURCE_DIR}/ncnn-android-vulkan/${ANDROID_ABI}/lib/cmake/ncnn")
find_package(ncnn REQUIRED)

add_library(realesrgan_jni SHARED
    realesrgan_jni.cpp
)

find_library(log-lib log)
find_library(jnigraphics-lib jnigraphics)
find_library(vulkan-lib vulkan)

target_link_libraries(realesrgan_jni
    ncnn
    ${jnigraphics-lib}
    ${vulkan-lib}
    ${log-lib}
)
