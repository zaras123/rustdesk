// ffi.kt

package ffi

import android.content.Context
import java.nio.ByteBuffer

import com.carriez.flutter_hbb.RdClipboardManager

object FFI {
    init {
        System.loadLibrary("rustdesk")
    }

    external fun init(ctx: Context)
    external fun onAppStart(ctx: Context)
    external fun setClipboardManager(clipboardManager: RdClipboardManager)
    external fun startServer(app_dir: String, home_dir: String, custom_client_config: String)
    external fun startService()
    external fun onVideoFrameUpdate(buf: ByteBuffer)
    external fun onAudioFrameUpdate(buf: ByteBuffer)
    external fun translateLocale(localeName: String, input: String): String
    external fun refreshScreen()
    external fun closeAllSessions()
    external fun setFrameRawEnable(name: String, value: Boolean)
    external fun setCodecInfo(info: String)
    external fun getLocalOption(key: String): String
    external fun getBuildinOption(key: String): String
    external fun onClipboardUpdate(clips: ByteBuffer)
    external fun isServiceClipboardEnabled(): Boolean
    external fun setDocumentLogsEnabled(enabled: Boolean)
    external fun setInputServiceOpen(open: Boolean)

    // Available only in builds with the uuyc-native Cargo feature.
    external fun uuInitialize(appDir: String, homeDir: String, serverOptions: String): String
    external fun uuOpen(peer: String, password: String, forceRelay: Boolean): String
    external fun uuPeers(request: String): String
    external fun uuPoll(session: String, timeoutMs: Int): String
    external fun uuCall(session: String, request: String): String
    external fun uuReadFrame(session: String, display: Int): ByteArray
}
