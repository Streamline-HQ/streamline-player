package com.datahearth.player

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.IntentCompat
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlin.concurrent.thread

object Updater {
    private val waiting = ConcurrentHashMap<Int, (status: String, error: String?) -> Unit>()

    fun install(context: Context, apk: File, done: (status: String, error: String?) -> Unit) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            context.startActivity(
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
            done("permission", null)
            return
        }
        val installer = context.packageManager.packageInstaller
        val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        params.setAppPackageName(context.packageName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
        }
        val id = installer.createSession(params)
        waiting[id] = done
        // Commands arrive on the main thread, and the copy is the whole APK. Nothing may escape
        // the thread: an uncaught exception there ends the process instead of rejecting the command.
        thread {
            try {
                installer.openSession(id).use { session ->
                    session.openWrite("update", 0, apk.length()).use { out ->
                        apk.inputStream().use { it.copyTo(out) }
                        session.fsync(out)
                    }
                    // The installer fills in the status extras, so the intent has to be mutable.
                    val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
                    val result = PendingIntent.getBroadcast(context, id, Intent(context, UpdateReceiver::class.java), mutable)
                    session.commit(result.intentSender)
                }
            } catch (e: Exception) {
                runCatching { installer.abandonSession(id) }
                finish(id, "", e.toString())
            }
        }
    }

    fun finish(session: Int, status: String, error: String?) {
        waiting.remove(session)?.invoke(status, error)
    }
}

class UpdateReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val session = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1)
        when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_INTENT, Intent::class.java)!!
                context.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                Updater.finish(session, "confirm", null)
            }
            PackageInstaller.STATUS_SUCCESS -> Updater.finish(session, "installing", null)
            else -> Updater.finish(
                session,
                "",
                intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "install failed with status $status",
            )
        }
    }
}
