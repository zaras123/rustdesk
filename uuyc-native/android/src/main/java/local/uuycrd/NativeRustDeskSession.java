package local.uuycrd;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.view.SurfaceView;
import ffi.FFI;
import java.io.File;
import java.util.concurrent.atomic.AtomicBoolean;
import org.json.JSONException;
import org.json.JSONObject;

/** Actual RustDesk JNI transport. Original UU page model adaptation is a separate host concern. */
public final class NativeRustDeskSession implements AutoCloseable {
    public interface Listener {
        void onEvent(JSONObject event);
        // Runs on the polling thread. Frame bytes are owned by Java, not a borrowed native pointer.
        void onFrame(int display, int width, int height, int stride, byte[] bgra);
        void onError(String message);
    }
    private final String session;
    private final Listener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final AtomicBoolean closed = new AtomicBoolean();
    private volatile UuSurfaceBinding surface;
    private final UuJsonInputMapper inputMapper = new UuJsonInputMapper();

    /** Call once per process before opening sessions; no remote-control server is started. */
    public static void initialize(Context context, String idServer, String relayServer, String publicKey) throws JSONException {
        if (idServer == null || idServer.trim().isEmpty()) throw new IllegalArgumentException("self-hosted ID server is required");
        Context app = context.getApplicationContext();
        File root = new File(app.getFilesDir(), "rustdesk-native");
        FFI.init(app);
        FFI.onAppStart(app);
        JSONObject options = new JSONObject();
        options.put("custom-rendezvous-server", idServer.trim());
        options.put("relay-server", relayServer == null ? "" : relayServer.trim());
        options.put("key", publicKey == null ? "" : publicKey.trim());
        FFI.uuInitialize(new File(root,"config").getAbsolutePath(), new File(root,"home").getAbsolutePath(), options.toString());
    }
    public NativeRustDeskSession(String peer, String password, boolean forceRelay, Listener listener) throws JSONException {
        if (listener == null) throw new IllegalArgumentException("listener is required");
        this.listener = listener;
        session = new JSONObject(FFI.uuOpen(peer,password == null ? "" : password,forceRelay)).getString("session");
        new Thread(this::poll,"RustDeskNativeEvents").start();
    }
    private void poll() {
        try {
            while (!closed.get()) {
                String raw = FFI.uuPoll(session,500);
                if (closed.get() || "null".equals(raw)) continue;
                JSONObject event = new JSONObject(raw);
                String kind = event.getString("kind");
                if ("closed".equals(kind)) break;
                if ("frame".equals(kind)) {
                    int display=event.getInt("display"), w=event.getInt("width"), h=event.getInt("height");
                    byte[] bytes=FFI.uuReadFrame(session,display);
                    if (closed.get()) break;
                    if (bytes == null) throw new IllegalStateException("JNI frame allocation failed");
                    if (bytes.length == 0) continue;
                    if (w<=0 || h<=0 || w>16384 || h>16384 || bytes.length != event.getInt("bytes") || bytes.length%h != 0 || bytes.length/h < w*4) {
                        refresh(display); continue;
                    }
                    UuSurfaceBinding target=surface;
                    if(target != null) target.present(bytes,w,h,bytes.length/h);
                    listener.onFrame(display,w,h,bytes.length/h,bytes);
                } else {
                    main.post(() -> { if(!closed.get()) listener.onEvent(event); });
                }
            }
        } catch (Exception e) {
            if (!closed.get()) main.post(() -> listener.onError("Native RustDesk session failed: " + e.getClass().getSimpleName()));
        } finally { close(); }
    }
    private void call(JSONObject request) {
        if(closed.get()) throw new IllegalStateException("session closed");
        FFI.uuCall(session,request.toString());
    }
    public void login(String password) throws JSONException {
        call(new JSONObject().put("command","login").put("password",password));
    }
    public void sendText(String text) throws JSONException {
        call(new JSONObject().put("command","text").put("text",text));
    }
    public void sendMouse(JSONObject mouse) throws JSONException {
        call(new JSONObject().put("command","mouse").put("mouse",mouse));
    }
    public void sendKey(String key, boolean down, boolean press, boolean alt, boolean ctrl, boolean shift, boolean commandKey) throws JSONException {
        call(new JSONObject().put("command","key").put("key",key).put("down",down).put("press",press)
            .put("alt",alt).put("ctrl",ctrl).put("shift",shift).put("commandKey",commandKey));
    }
    public void refresh(int display) throws JSONException {
        call(new JSONObject().put("command","refresh").put("display",display));
    }
    public synchronized void attachSurface(SurfaceView view) {
        if(closed.get()) throw new IllegalStateException("session closed");
        if(surface != null) surface.close();
        surface=view == null ? null : new UuSurfaceBinding(view);
        try { refresh(0); } catch(JSONException e) { throw new IllegalStateException(e); }
    }
    /** RawEvent is the pre-UU-conversion JSON from the original gesture dispatch layer. */
    public void sendUuInput(String rawEvent) throws JSONException {
        UuInputMapper.Command mapped=inputMapper.translate(rawEvent);
        if("session_input_string".equals(mapped.rustFunction)) sendText(mapped.text);
        else sendMouse(new JSONObject(mapped.mouse));
    }
    @Override public void close() {
        if(closed.compareAndSet(false,true)) {
            try { FFI.uuCall(session,"{\"command\":\"close\"}"); }
            catch (RuntimeException error) { main.post(() -> listener.onError("Native close failed: " + error.getClass().getSimpleName())); }
            synchronized(this) { if(surface != null) { surface.close(); surface=null; } }
        }
    }
}
