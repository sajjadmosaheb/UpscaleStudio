package com.upscalestudio.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import com.upscalestudio.app.MainActivity
import com.upscalestudio.app.engine.NativeUpscaler

class UpscaleForegroundService : Service() {
    companion object {
        const val CHANNEL_ID = "upscalestudio_progress"
        const val NOTIFICATION_ID = 4102
        const val ACTION_UPDATE = "com.upscalestudio.app.ACTION_UPDATE"
        const val ACTION_STOP = "com.upscalestudio.app.ACTION_STOP"
        const val ACTION_CANCEL_JOB = "com.upscalestudio.app.ACTION_CANCEL_JOB"
        const val EXTRA_TITLE = "title"
        const val EXTRA_SUB = "sub"
        const val EXTRA_PERCENT = "percent"

        @Volatile
        var onCancelRequested: (() -> Unit)? = null

        fun createChannel(context: Context) {
            val nm = context.getSystemService(NotificationManager::class.java) ?: return
            val channel = NotificationChannel(
                CHANNEL_ID,
                "UpscaleStudio Processing",
                NotificationManager.IMPORTANCE_LOW,
            ).apply {
                description = "Live progress for offline photo and video upscaling"
            }
            nm.createNotificationChannel(channel)
        }

        fun updateProgress(context: Context, title: String, sub: String, percent: Int) {
            val intent = Intent(context, UpscaleForegroundService::class.java).apply {
                action = ACTION_UPDATE
                putExtra(EXTRA_TITLE, title)
                putExtra(EXTRA_SUB, sub)
                putExtra(EXTRA_PERCENT, percent.coerceIn(0, 100))
            }
            runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    context.startForegroundService(intent)
                } else {
                    context.startService(intent)
                }
            }
        }

        fun stop(context: Context) {
            runCatching {
                context.stopService(Intent(context, UpscaleForegroundService::class.java))
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_STOP -> {
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            ACTION_CANCEL_JOB -> {
                NativeUpscaler.nativeCancel()
                onCancelRequested?.invoke()
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
                return START_NOT_STICKY
            }
            else -> {
                val title = intent?.getStringExtra(EXTRA_TITLE) ?: "UpscaleStudio"
                val sub = intent?.getStringExtra(EXTRA_SUB) ?: "Processing…"
                val percent = intent?.getIntExtra(EXTRA_PERCENT, 0) ?: 0
                val notif = buildNotification(title, sub, percent)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    startForeground(NOTIFICATION_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
                } else {
                    startForeground(NOTIFICATION_ID, notif)
                }
            }
        }
        return START_NOT_STICKY
    }

    private fun buildNotification(title: String, sub: String, percent: Int): Notification {
        val openIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val openPi = PendingIntent.getActivity(
            this,
            0,
            openIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val cancelIntent = Intent(this, UpscaleForegroundService::class.java).apply {
            action = ACTION_CANCEL_JOB
        }
        val cancelPi = PendingIntent.getService(
            this,
            1,
            cancelIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_upload)
            .setContentTitle(title)
            .setContentText("$sub ($percent%)")
            .setProgress(100, percent, percent == 0)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(openPi)
            .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Cancel", cancelPi)
            .build()
    }
}
