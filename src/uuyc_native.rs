//! Android-native controller entry points. No Dart isolate or Flutter UI is required.
use crate::{flutter, flutter_ffi as ffi};
use hbb_common::{anyhow::anyhow, bail, config, ResultType};
use jni::{
    objects::{JClass, JString},
    sys::{jbyteArray, jstring},
    JNIEnv,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};

#[derive(Clone)]
pub(crate) struct NativeEvents {
    sender: SyncSender<Value>,
    overflow: Arc<AtomicBool>,
}
impl NativeEvents {
    pub(crate) fn send(&self, value: Value) -> bool {
        match self.sender.try_send(value) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                self.overflow.store(true, Ordering::Release);
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
    pub(crate) fn event(&self, event: &str) {
        self.send(json!({"kind":"event", "event":serde_json::from_str::<Value>(event).unwrap_or_else(|_|json!(event))}));
    }
    pub(crate) fn frame(&self, display: usize, w: usize, h: usize, bytes: usize) -> bool {
        self.send(json!({"kind":"frame","display":display,"width":w,"height":h,"bytes":bytes,"format":"BGRA"}))
    }
}

struct Entry {
    receiver: Mutex<Receiver<Value>>,
    overflow: Arc<AtomicBool>,
    access: Mutex<bool>, // true after close; serializes commands and frame access with close
    peer: String,
    files: bool,
}
static ENTRIES: OnceLock<Mutex<HashMap<ffi::SessionID, Arc<Entry>>>> = OnceLock::new();
static INITIALIZED: AtomicBool = AtomicBool::new(false);
fn entries() -> &'static Mutex<HashMap<ffi::SessionID, Arc<Entry>>> {
    ENTRIES.get_or_init(Default::default)
}
fn text(env: &mut JNIEnv, value: &JString) -> ResultType<String> {
    Ok(env.get_string(value)?.into())
}
fn id(env: &mut JNIEnv, value: &JString) -> ResultType<ffi::SessionID> {
    Ok(text(env, value)?.parse()?)
}
fn lookup(sid: &ffi::SessionID) -> ResultType<Arc<Entry>> {
    entries()
        .lock()
        .map_err(|_| anyhow!("native registry unavailable"))?
        .get(sid)
        .cloned()
        .ok_or_else(|| anyhow!("native session is closed"))
}
fn output(env: &mut JNIEnv, result: ResultType<Value>) -> jstring {
    match result {
        Ok(value) => match env.new_string(value.to_string()) {
            Ok(s) => s.into_raw(),
            Err(_) => std::ptr::null_mut(),
        },
        Err(e) => {
            let _ = env.throw_new("java/lang/IllegalStateException", e.to_string());
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuInitialize(
    mut env: JNIEnv,
    _: JClass,
    app: JString,
    home: JString,
    options: JString,
) -> jstring {
    let result = (|| {
        let app = text(&mut env, &app)?;
        let home = text(&mut env, &home)?;
        let values: HashMap<String, String> = serde_json::from_str(&text(&mut env, &options)?)?;
        let registry = entries()
            .lock()
            .map_err(|_| anyhow!("native registry unavailable"))?;
        if INITIALIZED.load(Ordering::Acquire) {
            bail!("native engine already initialized");
        }
        if !registry.is_empty() {
            bail!("cannot change server during a session");
        }
        if app.is_empty() || home.is_empty() {
            bail!("private app directories are required");
        }
        for key in values.keys() {
            if !["custom-rendezvous-server", "relay-server", "key"].contains(&key.as_str()) {
                bail!("unsupported server setting");
            }
        }
        std::fs::create_dir_all(&app)?;
        std::fs::create_dir_all(&home)?;
        *config::APP_DIR
            .write()
            .map_err(|_| anyhow!("app directory lock unavailable"))? = app;
        *config::APP_HOME_DIR
            .write()
            .map_err(|_| anyhow!("home directory lock unavailable"))? = home;
        crate::common::init_sodium();
        for (key, value) in values {
            config::Config::set_option(key, value);
        }
        // Native controller does not start an inbound remote-control server.
        INITIALIZED.store(true, Ordering::Release);
        Ok(json!({"ok":true}))
    })();
    output(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuOpen(
    env: JNIEnv,
    _: JClass,
    peer: JString,
    password: JString,
    force_relay: jni::sys::jboolean,
) -> jstring {
    open_native(env, peer, password, force_relay, false)
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuOpenFiles(
    env: JNIEnv,
    _: JClass,
    peer: JString,
    password: JString,
    force_relay: jni::sys::jboolean,
) -> jstring {
    open_native(env, peer, password, force_relay, true)
}

fn open_native(
    mut env: JNIEnv,
    peer: JString,
    password: JString,
    force_relay: jni::sys::jboolean,
    files: bool,
) -> jstring {
    let result = (|| {
        if !INITIALIZED.load(Ordering::Acquire) {
            bail!("initialize the native engine first");
        }
        let peer = text(&mut env, &peer)?;
        if peer.is_empty() || peer.len() > 1024 {
            bail!("invalid peer address");
        }
        let password = text(&mut env, &password)?;
        let mut registry = entries()
            .lock()
            .map_err(|_| anyhow!("native registry unavailable"))?;
        if registry
            .values()
            .any(|e| e.peer == peer && e.files == files)
        {
            bail!("peer already has a native session");
        }
        let sid = ffi::SessionID::new_v4();
        let (sender, receiver) = mpsc::sync_channel(512);
        let overflow = Arc::new(AtomicBool::new(false));
        let event_sender = NativeEvents {
            sender,
            overflow: overflow.clone(),
        };
        flutter::session_add(
            &sid,
            &peer,
            files,
            false,
            false,
            false,
            false,
            "",
            force_relay != 0,
            password,
            false,
            None,
            "",
        )?;
        let entry = Arc::new(Entry {
            receiver: Mutex::new(receiver),
            overflow,
            access: Mutex::new(false),
            peer: peer.clone(),
            files,
        });
        registry.insert(sid, entry);
        if flutter::session_start_native(&sid, event_sender).is_err() {
            registry.remove(&sid);
            ffi::session_close(sid);
            bail!("cannot start native session");
        }
        Ok(json!({"session":sid.to_string()}))
    })();
    output(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuPoll(
    mut env: JNIEnv,
    _: JClass,
    session: JString,
    timeout: jni::sys::jint,
) -> jstring {
    let result = (|| {
        let sid = id(&mut env, &session)?;
        let e = lookup(&sid)?;
        if e.overflow.load(Ordering::Acquire) {
            bail!("native event queue overflow; close this session");
        }
        let receiver = e
            .receiver
            .lock()
            .map_err(|_| anyhow!("native receiver unavailable"))?;
        match receiver.recv_timeout(Duration::from_millis(timeout.clamp(0, 1000) as u64)) {
            Ok(v) => Ok(v),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(Value::Null),
            Err(mpsc::RecvTimeoutError::Disconnected) => Ok(json!({"kind":"closed"})),
        }
    })();
    output(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuCall(
    mut env: JNIEnv,
    _: JClass,
    session: JString,
    request: JString,
) -> jstring {
    let result = (|| {
        let sid = id(&mut env, &session)?;
        let request: Value = serde_json::from_str(&text(&mut env, &request)?)?;
        let e = lookup(&sid)?;
        let mut closed = e
            .access
            .lock()
            .map_err(|_| anyhow!("native session unavailable"))?;
        if *closed {
            bail!("native session is closed");
        }
        let session = flutter::sessions::get_session_by_session_id(&sid)
            .ok_or_else(|| anyhow!("core session is closed"))?;
        let command = request["command"]
            .as_str()
            .ok_or_else(|| anyhow!("command is required"))?;
        if ["mouse", "key", "text"].contains(&command) {
            if !*session
                .server_keyboard_enabled
                .read()
                .map_err(|_| anyhow!("permission state unavailable"))?
                || session.get_toggle_option("view-only".into())
            {
                bail!("remote input is not permitted");
            }
        }
        if !matches!(command, "close" | "login") && command.starts_with("file_") != e.files {
            bail!("wrong session type");
        }
        if command.starts_with("file_")
            && command != "file_cancel"
            && !*session
                .server_file_transfer_enabled
                .read()
                .map_err(|_| anyhow!("permission state unavailable"))?
        {
            bail!("file transfer denied");
        }
        let job = || -> ResultType<i32> {
            let n = request["id"].as_i64().unwrap_or_default();
            if n <= 0 || n > i32::MAX as i64 {
                bail!("invalid file job");
            }
            Ok(n as i32)
        };
        match command {
            "file_list" => {
                ffi::session_read_remote_dir(sid, required_string(&request, "path")?, false)
            }
            "file_cancel" => ffi::session_cancel_job(sid, job()?),
            "file_send" | "file_resume" => {
                let resume = command == "file_resume";
                let local = required_string(&request, "local")?;
                let root = std::path::PathBuf::from(
                    config::APP_HOME_DIR
                        .read()
                        .map_err(|_| anyhow!("home unavailable"))?
                        .clone(),
                )
                .join("transfer");
                let path = std::path::Path::new(&local);
                let download = flag(&request, "download");
                if path.parent() != Some(root.as_path())
                    || path.file_name().is_none()
                    || path.is_symlink()
                    || (download && path.exists() && (!resume || !path.is_file()))
                    || (!download && !path.is_file())
                {
                    bail!("invalid private staging path");
                }
                let remote = required_string(&request, "remote")?;
                if remote.is_empty() || remote.contains('\0') {
                    bail!("invalid file path");
                }
                let (from, to) = if download {
                    (remote, local)
                } else {
                    (local, remote)
                };
                let act = job()?;
                if resume {
                    ffi::session_add_job(sid, act, from, to, 0, false, download);
                    ffi::session_resume_job(sid, act, download);
                } else {
                    ffi::session_send_files(sid, act, from, to, 0, false, download, false);
                }
            }
            "audio_state" => {
                return Ok(
                    json!({"ok":true,"muted":session.get_toggle_option("disable-audio".into())}),
                )
            }
            "audio_mute" => {
                if session.get_toggle_option("disable-audio".into()) != flag(&request, "muted") {
                    ffi::session_toggle_option(sid, "disable-audio".into());
                }
            }
            "voice_start" => ffi::session_request_voice_call(sid),
            "voice_stop" => ffi::session_close_voice_call(sid),
            "clipboard_text" => {
                use crate::client::{Data, Interface};
                use base::message_proto::{Clipboard, Message};
                if !session.is_text_clipboard_required() {
                    bail!("clipboard denied");
                }
                let value = required_string(&request, "text")?;
                if value.is_empty() || value.len() > 65536 {
                    bail!("invalid clipboard length");
                }
                let mut clip = Clipboard::new();
                clip.content = value.into_bytes().into();
                let mut msg = Message::new();
                msg.set_clipboard(clip);
                session.send(Data::Message(msg));
            }
            "login" => ffi::session_login(
                sid,
                String::new(),
                String::new(),
                required_string(&request, "password")?,
                false,
            ),
            "mouse" => {
                let mouse: HashMap<String, String> =
                    serde_json::from_value(request["mouse"].clone())?;
                ffi::session_send_mouse(sid, serde_json::to_string(&mouse)?);
            }
            "text" => ffi::session_input_string(sid, required_string(&request, "text")?),
            "key" => ffi::session_input_key(
                sid,
                required_string(&request, "key")?,
                flag(&request, "down"),
                flag(&request, "press"),
                flag(&request, "alt"),
                flag(&request, "ctrl"),
                flag(&request, "shift"),
                flag(&request, "commandKey"),
            ),
            "video_settings" => {
                return Ok(json!({
                    "ok": true,
                    "preset": ffi::session_get_image_quality(sid),
                    "quality": ffi::session_get_custom_image_quality(sid).and_then(|q| q.first().copied()),
                    "fps": ffi::session_get_option(sid, "custom-fps".into()),
                }));
            }
            "video" => {
                let preset = required_string(&request, "preset")?;
                match preset.as_str() {
                    "low" | "balanced" | "best" => ffi::session_set_image_quality(sid, preset),
                    "custom" => {
                        let quality = request["quality"].as_i64().unwrap_or(0);
                        let fps = request["fps"].as_i64().unwrap_or(0);
                        if !(10..=100).contains(&quality) || !(5..=60).contains(&fps) {
                            bail!("invalid video settings");
                        }
                        ffi::session_set_custom_image_quality(sid, quality as i32);
                        ffi::session_set_custom_fps(sid, fps as i32);
                    }
                    _ => bail!("invalid video preset"),
                }
            }
            "switch_display" => {
                let display = request["display"].as_i64().unwrap_or(-1);
                if !(0..64).contains(&display) {
                    bail!("invalid display index");
                }
                ffi::session_switch_display(false, sid, vec![display as i32]);
                ffi::session_refresh(sid, display as usize);
            }
            "refresh" => {
                ffi::session_refresh(sid, request["display"].as_u64().unwrap_or(0) as usize)
            }
            "close" => {
                *closed = true;
                ffi::session_close(sid);
                entries()
                    .lock()
                    .map_err(|_| anyhow!("native registry unavailable"))?
                    .remove(&sid);
            }
            _ => bail!("unsupported native command"),
        }
        Ok(json!({"ok":true}))
    })();
    output(&mut env, result)
}
fn required_string(v: &Value, key: &str) -> ResultType<String> {
    v[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("required string is missing"))
}
fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}

#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuReadFrame(
    mut env: JNIEnv,
    _: JClass,
    session: JString,
    display: jni::sys::jint,
) -> jbyteArray {
    let result = (|| -> ResultType<Vec<u8>> {
        if display < 0 {
            bail!("invalid display");
        }
        let sid = id(&mut env, &session)?;
        let e = lookup(&sid)?;
        let closed = e
            .access
            .lock()
            .map_err(|_| anyhow!("native session unavailable"))?;
        if *closed {
            bail!("native session is closed");
        }
        flutter::session_copy_native_frame(&sid, display as usize)
    })();
    match result {
        Ok(bytes) => env
            .byte_array_from_slice(&bytes)
            .map(|a| a.into_raw())
            .unwrap_or(std::ptr::null_mut()),
        Err(e) => {
            let _ = env.throw_new("java/lang/IllegalStateException", e.to_string());
            std::ptr::null_mut()
        }
    }
}

// Blocking Android API: call only from the device-list worker, never the UI thread.
#[no_mangle]
pub extern "system" fn Java_ffi_FFI_uuPeers(
    mut env: JNIEnv,
    _: JClass,
    request: JString,
) -> jstring {
    static LOCK: Mutex<()> = Mutex::new(());
    let result = (|| -> ResultType<Value> {
        if !INITIALIZED.load(Ordering::Acquire) {
            bail!("initialize the native engine first");
        }
        let _guard = LOCK
            .lock()
            .map_err(|_| anyhow!("peer worker unavailable"))?;
        let req: Value = serde_json::from_str(&text(&mut env, &request)?)?;
        match req["action"].as_str() {
            Some("discover") | Some("cache") | Some("clear") => {
                if req["action"] == "clear" {
                    config::LanPeers::store(&[]);
                }
                let mut failed = false;
                if req["action"] == "discover" {
                    failed = crate::lan::discover().is_err();
                }
                let peers = crate::ui_interface::get_lan_peers();
                let live: Vec<String> = config::LanPeers::load()
                    .peers
                    .into_iter()
                    .filter(|p| !failed && p.online)
                    .map(|p| p.id)
                    .collect();
                Ok(json!({"peers":peers,"live":live,"failed":failed}))
            }
            Some("online") => {
                let ids: Vec<String> = serde_json::from_value(req["ids"].clone())?;
                if ids.len() > 256
                    || ids
                        .iter()
                        .any(|id| !crate::common::is_valid_untrusted_peer_id(id))
                {
                    bail!("invalid peer list");
                }
                let mut states = Value::Null;
                let rt = hbb_common::tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                rt.block_on(crate::client::peer_online::query_online_states(
                    ids,
                    |on, off| {
                        states = json!({"online":on, "offline":off});
                    },
                ));
                Ok(states)
            }
            _ => bail!("unsupported peer action"),
        }
    })();
    output(&mut env, result)
}
