# Keep JNI native methods and callbacks used from C++
-keep class com.upscalestudio.app.engine.NativeUpscaler { *; }
-keep interface com.upscalestudio.app.engine.NativeUpscaler$ProgressCallback { *; }
