//! Raw EGL / GLES2 FFI for the capability probe (lorie-style: link the
//! base libraries directly, resolve extension entry points at runtime).
//!
//! No behavior change: used only by `super::probe`. Values are stable
//! Khronos ABI constants (same numbers lorie hardcodes).

use std::ffi::{c_char, c_void};

pub type EGLDisplay = *mut c_void;
pub type EGLContext = *mut c_void;
pub type EGLSurface = *mut c_void;
pub type EGLConfig = *mut c_void;
pub type EGLImage = *mut c_void;
pub type EGLClientBuffer = *mut c_void;
pub type EGLint = i32;
pub type EGLBoolean = u32;
pub type EGLenum = u32;

pub const EGL_DEFAULT_DISPLAY: EGLDisplay = std::ptr::null_mut();
pub const EGL_NO_CONTEXT: EGLContext = std::ptr::null_mut();
pub const EGL_NO_SURFACE: EGLSurface = std::ptr::null_mut();
pub const EGL_NO_DISPLAY: EGLDisplay = std::ptr::null_mut();
pub const EGL_NO_IMAGE_KHR: EGLImage = std::ptr::null_mut();
pub const EGL_TRUE: EGLBoolean = 1;

pub const EGL_NONE: EGLint = 0x3038;
pub const EGL_WIDTH: EGLint = 0x3057;
pub const EGL_HEIGHT: EGLint = 0x3056;
pub const EGL_SURFACE_TYPE: EGLint = 0x3033;
pub const EGL_PBUFFER_BIT: EGLint = 0x0001;
pub const EGL_RENDERABLE_TYPE: EGLint = 0x3040;
pub const EGL_OPENGL_ES2_BIT: EGLint = 0x0004;
pub const EGL_RED_SIZE: EGLint = 0x3024;
pub const EGL_GREEN_SIZE: EGLint = 0x3023;
pub const EGL_BLUE_SIZE: EGLint = 0x3022;
pub const EGL_ALPHA_SIZE: EGLint = 0x3021;
pub const EGL_CONTEXT_CLIENT_VERSION: EGLint = 0x3098;
pub const EGL_OPENGL_ES_API: EGLenum = 0x30A0;
pub const EGL_NATIVE_BUFFER_ANDROID: EGLenum = 0x3140;
pub const EGL_IMAGE_PRESERVED_KHR: EGLint = 0x129E;

#[link(name = "EGL")]
extern "C" {
    pub fn eglGetDisplay(display_id: EGLDisplay) -> EGLDisplay;
    pub fn eglInitialize(dpy: EGLDisplay, major: *mut EGLint, minor: *mut EGLint) -> EGLBoolean;
    pub fn eglBindAPI(api: EGLenum) -> EGLBoolean;
    pub fn eglChooseConfig(
        dpy: EGLDisplay,
        attrib_list: *const EGLint,
        configs: *mut EGLConfig,
        config_size: EGLint,
        num_config: *mut EGLint,
    ) -> EGLBoolean;
    pub fn eglCreateContext(
        dpy: EGLDisplay,
        config: EGLConfig,
        share_context: EGLContext,
        attrib_list: *const EGLint,
    ) -> EGLContext;
    pub fn eglCreatePbufferSurface(
        dpy: EGLDisplay,
        config: EGLConfig,
        attrib_list: *const EGLint,
    ) -> EGLSurface;
    pub fn eglMakeCurrent(
        dpy: EGLDisplay,
        draw: EGLSurface,
        read: EGLSurface,
        ctx: EGLContext,
    ) -> EGLBoolean;
    pub fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> EGLBoolean;
    pub fn eglDestroySurface(dpy: EGLDisplay, surface: EGLSurface) -> EGLBoolean;
    pub fn eglCreateImageKHR(
        dpy: EGLDisplay,
        ctx: EGLContext,
        target: EGLenum,
        buffer: EGLClientBuffer,
        attrib_list: *const EGLint,
    ) -> EGLImage;
    pub fn eglDestroyImageKHR(dpy: EGLDisplay, image: EGLImage) -> EGLBoolean;
    pub fn eglGetError() -> EGLenum;
    pub fn eglGetProcAddress(procname: *const c_char) -> *mut c_void;
}

pub type GlUint = u32;
pub type GlEnum = u32;
pub type GlInt = i32;
pub type GlSizei = i32;
pub type GlBoolean = u8;
pub type GlFloat = f32;
pub type GlUbyte = u8;

pub const GL_TEXTURE_2D: GlEnum = 0x0DE1;
pub const GL_RGBA: GlEnum = 0x1908;
pub const GL_UNSIGNED_BYTE: GlEnum = 0x1401;
pub const GL_TEXTURE_MIN_FILTER: GlEnum = 0x2801;
pub const GL_TEXTURE_MAG_FILTER: GlEnum = 0x2800;
pub const GL_TEXTURE_WRAP_S: GlEnum = 0x2802;
pub const GL_TEXTURE_WRAP_T: GlEnum = 0x2803;
pub const GL_NEAREST: GlInt = 0x2600;
pub const GL_CLAMP_TO_EDGE: GlInt = 0x812F;
pub const GL_FRAMEBUFFER: GlEnum = 0x8D40;
pub const GL_COLOR_ATTACHMENT0: GlEnum = 0x8CE0;
pub const GL_RENDERER: GlEnum = 0x1F01;
pub const GL_TEXTURE0: GlEnum = 0x84C0;
pub const GL_NO_ERROR: GlEnum = 0;

#[link(name = "GLESv2")]
extern "C" {
    pub fn glActiveTexture(texture: GlEnum);
    pub fn glGenTextures(n: GlSizei, textures: *mut GlUint);
    pub fn glBindTexture(target: GlEnum, texture: GlUint);
    pub fn glTexParameteri(target: GlEnum, pname: GlEnum, param: GlInt);
    pub fn glGenFramebuffers(n: GlSizei, framebuffers: *mut GlUint);
    pub fn glBindFramebuffer(target: GlEnum, framebuffer: GlUint);
    pub fn glFramebufferTexture2D(
        target: GlEnum,
        attachment: GlEnum,
        textarget: GlEnum,
        texture: GlUint,
        level: GlInt,
    );
    pub fn glReadPixels(
        x: GlInt,
        y: GlInt,
        width: GlSizei,
        height: GlSizei,
        format: GlEnum,
        type_: GlEnum,
        pixels: *mut c_void,
    );
    pub fn glGetString(name: GlEnum) -> *const GlUbyte;
    pub fn glGetError() -> GlEnum;
    pub fn glDeleteTextures(n: GlSizei, textures: *const GlUint);
    pub fn glDeleteFramebuffers(n: GlSizei, framebuffers: *const GlUint);
}

// Extension entry points (resolved via eglGetProcAddress at runtime).
pub type GlEGLImageTargetTexture2DOESFn = unsafe extern "C" fn(target: GlEnum, image: EGLImage);
pub type EglGetNativeClientBufferAndroidFn =
    unsafe extern "C" fn(buffer: *const c_void) -> EGLClientBuffer;
