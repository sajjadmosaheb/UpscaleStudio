package com.upscalestudio.app

import android.app.Application
import com.upscalestudio.app.service.UpscaleForegroundService

class UpscaleApp : Application() {
    override fun onCreate() {
        super.onCreate()
        UpscaleForegroundService.createChannel(this)
    }
}
