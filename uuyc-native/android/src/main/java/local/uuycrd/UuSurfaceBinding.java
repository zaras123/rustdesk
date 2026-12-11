package local.uuycrd;

import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import java.nio.ByteBuffer;

/** One binding per session, never a shared global screen. */
public final class UuSurfaceBinding implements SurfaceHolder.Callback, AutoCloseable {
    static { System.loadLibrary("uuycrd_surface"); }
    private final SurfaceHolder holder;
    private long handle;
    private volatile int lastError;
    private ByteBuffer frame;
    public UuSurfaceBinding(SurfaceView view) {
        holder = view.getHolder();
        handle = create();
        if (handle == 0) throw new IllegalStateException("native surface context allocation failed");
        holder.addCallback(this);
        if (holder.getSurface().isValid()) surfaceCreated(holder);
    }
    public synchronized long handle() { return handle; }
    public int lastError() { return lastError; }
    public synchronized int present(byte[] bgra, int width, int height, int stride) {
        if(handle == 0) return -10;
        if(frame == null || frame.capacity() != bgra.length) frame = ByteBuffer.allocateDirect(bgra.length);
        frame.clear(); frame.put(bgra); frame.flip();
        lastError = presentDirect(handle, frame, width, height, stride);
        return lastError;
    }
    @Override public synchronized void surfaceCreated(SurfaceHolder h) {
        if (handle != 0) lastError = attach(handle, h.getSurface());
    }
    @Override public synchronized void surfaceChanged(SurfaceHolder h, int format, int w, int height) {
        surfaceCreated(h);
    }
    @Override public synchronized void surfaceDestroyed(SurfaceHolder h) {
        if (handle != 0) lastError = attach(handle, null);
    }
    @Override public synchronized void close() {
        holder.removeCallback(this);
        if (handle != 0) { destroy(handle); handle = 0; }
        frame = null;
    }
    private static native long create();
    private static native int attach(long handle, Surface surface);
    private static native void destroy(long handle);
    private static native int presentDirect(long handle, ByteBuffer buffer, int width, int height, int stride);
}
