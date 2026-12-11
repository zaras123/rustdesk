# UU native RustDesk core integration

This is an opt-in Android native controller SDK, **not the completed modified UU app**.
Build RustDesk with `flutter,hwcodec,uuyc-native`. Existing Flutter clients and connection logic are unchanged when the new feature is disabled.

The JNI methods are real core calls: native session creation, normal RustDesk login, bounded event polling, input, refresh, frame read, and close. They do not simulate authentication or translate UU network packets into guessed RustDesk packets.

Use `android/src/main/java/ffi/FFI.java` only in a standalone host, not alongside the Kotlin `ffi.FFI` already used by the RustDesk app. `NativeRustDeskSession` delivers core JSON events on Android's main thread and owned BGRA frame arrays on its polling thread. Configure private app directories and your own ID/relay server before connecting. Initialization does not start an inbound service.

Include `librustdesk.so`, `libc++_shared.so`, and the `rustls:rustls-platform-verifier:0.1.1` AAR from the exact Cargo `rustls-platform-verifier-android` Maven directory (see existing Flutter Android Gradle file). Keep JNI names via the included rules. A valid remote endpoint/password/approval is still required. No server secrets are embedded.

Event overflow is an error, not a successful connection. Each native session has one event consumer; each pending frame is copied into owned memory before acknowledgement. Call close on page teardown. Native frame copying is deliberately conservative and is not a zero-copy performance claim.

Remaining work: adapting core `peer_info`, `msgbox`, display/cursor/permissions and connection events to the original UU page model, connecting its Surface and original input widgets, replacing UU cloud-dependent connection entry, merged APK packaging and device end-to-end verification. Unit tests and successful compilation alone do not establish this integration.
