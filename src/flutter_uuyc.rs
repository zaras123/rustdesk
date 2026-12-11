use super::*;
use crate::uuyc_native::NativeEvents;

pub(crate) fn session_start_native(sid: &SessionID, events: NativeEvents) -> ResultType<()> {
    let session = sessions::get_session_by_session_id(sid)
        .ok_or_else(|| anyhow!("core session is missing"))?;
    {
        let mut handlers = session
            .ui_handler
            .session_handlers
            .write()
            .map_err(|_| anyhow!("session handlers unavailable"))?;
        if handlers.len() != 1 {
            bail!("native bridge requires an independent session");
        }
        let handler = handlers
            .get_mut(sid)
            .ok_or_else(|| anyhow!("session handler is missing"))?;
        if handler.event_stream.is_some() || handler.native_stream.is_some() {
            bail!("session already has an event consumer");
        }
        handler.native_stream = Some(events);
    }
    session.use_texture_render.store(false, Ordering::Relaxed);
    let session = (*session).clone();
    std::thread::spawn(move || {
        let round = match session.connection_round_state.lock() {
            Ok(mut state) => state.new_round(),
            Err(_) => return,
        };
        io_loop(session, round);
    });
    Ok(())
}

pub(crate) fn session_copy_native_frame(sid: &SessionID, display: usize) -> ResultType<Vec<u8>> {
    let session = sessions::get_session_by_session_id(sid)
        .ok_or_else(|| anyhow!("core session is missing"))?;
    let mut frames = session
        .display_rgbas
        .write()
        .map_err(|_| anyhow!("frame state unavailable"))?;
    let Some(frame) = frames.get_mut(&display) else {
        return Ok(Vec::new());
    };
    if !frame.valid {
        return Ok(Vec::new());
    }
    // Own the bytes before acknowledgement; JNI must never expose a mutable core pointer.
    let bytes = frame.data.clone();
    frame.valid = false;
    Ok(bytes)
}
