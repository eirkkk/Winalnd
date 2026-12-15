use jni::JNIEnv;
use jni::objects::JClass;

#[no_mangle]
/// # Safety
///
/// Called from the JVM when the Android activity goes to background (onStop) or
/// when the Surface is destroyed (surfaceDestroyed). Freezes Wayland compositor
/// rendering to save power and CPU, and destroys the EGL surface so the
/// compositor thread won't attempt to render into a stale/dead ANativeWindow
/// BufferQueue (avoids "BufferQueue abandoned" errors on resume).
pub unsafe extern "system" fn Java_com_winland_server_NativeBridge_suspendRendering(
    _env: JNIEnv,
    _class: JClass,
) {
    log::info!("Bridge: suspendRendering");
    #[cfg(feature = "smithay_android")]
    {
        crate::android::backend::wayland::engine_timing::set_rendering_active(false);
        // Fire-and-forget: destroy EGL surface and release ANativeWindow on
        // the compositor thread so stale BufferQueue won't be used for rendering.
        // If the surface/context was already destroyed, this is a no-op.
        crate::android::command_channel::send_command(
            crate::android::command_channel::JniCommand::SuspendRendering,
        );
    }
}

#[no_mangle]
/// # Safety
///
/// Called from the JVM when the Android activity returns to foreground (onResume).
/// Resumes Wayland compositor rendering.
pub unsafe extern "system" fn Java_com_winland_server_NativeBridge_resumeRendering(
    _env: JNIEnv,
    _class: JClass,
) {
    log::info!("Bridge: resumeRendering");
    #[cfg(feature = "smithay_android")]
    {
        // Order mirrors suspendRendering (flag first, command second):
        // the ResumeRendering handler ends in render_all(), which early-
        // outs while the flag is false — so the flag MUST be set before
        // the (async) command is processed. Previously the command was
        // never sent at all, leaving refresh_layers_on_resume() and the
        // resume damage pulse unreachable (dead code): resume reactivated
        // rendering but never re-arranged/re-configured layers, so a
        // suspended panel stayed stale until a chance pointer.motion.
        crate::android::backend::wayland::engine_timing::set_rendering_active(true);
        crate::android::command_channel::send_command(
            crate::android::command_channel::JniCommand::ResumeRendering,
        );
    }
}
