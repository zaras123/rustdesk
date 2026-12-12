package ffi;

import android.content.Context;

/** Standalone native host. Do not combine with RustDesk's Kotlin ffi.FFI class. */
public final class FFI {
    static { System.loadLibrary("rustdesk"); }
    private FFI() {}
    public static native void init(Context context);
    public static native void onAppStart(Context context);
    public static native String uuInitialize(String appDir, String homeDir, String serverOptions);
    public static native String uuOpen(String peer, String password, boolean forceRelay);
    public static native String uuPeers(String request);
    public static native String uuPoll(String session, int timeoutMs);
    public static native String uuCall(String session, String request);
    public static native byte[] uuReadFrame(String session, int display);
}
