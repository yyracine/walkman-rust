package dev.walkman2.desktop

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.View
import android.view.ViewGroup
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    requestAllFilesAccess()
    requestNotificationPermission()
    installMediaBridge()
  }

  // Le serveur embarqué scanne /storage/emulated/0/Music : Android 11+
  // demande « Accès à tous les fichiers » via une page des réglages.
  private fun requestAllFilesAccess() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return
    if (Environment.isExternalStorageManager()) return
    val app = Uri.parse("package:$packageName")
    try {
      startActivity(Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, app))
    } catch (error: Exception) {
      try {
        startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
      } catch (ignored: Exception) {}
    }
  }

  // Android 13+ : sans cette permission, la notification de lecture (et donc
  // les boutons de l'écran verrouillé) n'apparaît pas dans le volet.
  private fun requestNotificationPermission() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
    try {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 11)
    } catch (ignored: Exception) {}
  }

  // La WebView est créée par Tauri après `super.onCreate` : on la cherche
  // dans l'arbre des vues, puis on lui ajoute le pont média.
  private fun installMediaBridge() {
    val handler = Handler(Looper.getMainLooper())
    var tries = 0
    val find = object : Runnable {
      override fun run() {
        val web = findWebView(window.decorView)
        if (web != null) {
          try {
            // Sans cela, Chromium refuse `audio.play()` déclenché par les
            // boutons de l'écran verrouillé : aucun geste n'a eu lieu dans la
            // page, la musique ne démarrait donc jamais depuis la notification.
            web.settings.mediaPlaybackRequiresUserGesture = false
          } catch (ignored: Exception) {}
          try {
            web.addJavascriptInterface(WalkmanNative(this@MainActivity), "WalkmanNative")
            MediaBridge.attach(web)
          } catch (ignored: Exception) {}
          return
        }
        if (tries++ < 60) handler.postDelayed(this, 250)
      }
    }
    handler.post(find)
  }

  private fun findWebView(view: View): WebView? {
    if (view is WebView) return view
    if (view is ViewGroup) {
      for (index in 0 until view.childCount) {
        val found = findWebView(view.getChildAt(index))
        if (found != null) return found
      }
    }
    return null
  }
}
