//! The whole bridge: create the engine once, then exchange JSON strings.

use std::path::Path;
use std::sync::OnceLock;
use tofu_core::Engine;

static ENGINE: OnceLock<Engine> = OnceLock::new();

fn init(data_dir: &str) -> bool {
    if ENGINE.get().is_none() {
        match Engine::new(Path::new(data_dir)) {
            Ok(engine) => {
                let _ = ENGINE.set(engine);
            }
            Err(_) => return false,
        }
    }
    true
}

fn call(request: &str) -> String {
    let Some(engine) = ENGINE.get() else {
        return r#"{"error":"engine is not initialised"}"#.into();
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.handle(request)))
        .unwrap_or_else(|_| r#"{"error":"internal error"}"#.into())
}

#[cfg(not(target_os = "android"))]
mod c_abi {
    use std::ffi::{c_char, CStr, CString};

    /// # Safety
    /// `data_dir` must be a valid NUL terminated string.
    #[no_mangle]
    pub unsafe extern "C" fn tofu_init(data_dir: *const c_char) -> bool {
        !data_dir.is_null() && CStr::from_ptr(data_dir).to_str().is_ok_and(super::init)
    }

    /// The result must be released with [`tofu_free`].
    ///
    /// # Safety
    /// `request` must be a valid NUL terminated string.
    #[no_mangle]
    pub unsafe extern "C" fn tofu_call(request: *const c_char) -> *mut c_char {
        let request = if request.is_null() {
            ""
        } else {
            CStr::from_ptr(request).to_str().unwrap_or("")
        };
        CString::new(super::call(request).replace('\0', ""))
            .unwrap_or_default()
            .into_raw()
    }

    /// # Safety
    /// `response` must come from [`tofu_call`] and be freed only once.
    #[no_mangle]
    pub unsafe extern "C" fn tofu_free(response: *mut c_char) {
        if !response.is_null() {
            drop(CString::from_raw(response));
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JClass, JString};
    use jni::sys::{jboolean, jstring};
    use jni::JNIEnv;

    #[no_mangle]
    pub extern "system" fn Java_app_tofu_Core_init(mut env: JNIEnv, _: JClass, data_dir: JString) -> jboolean {
        let dir: String = env.get_string(&data_dir).map(Into::into).unwrap_or_default();
        u8::from(!dir.is_empty() && super::init(&dir))
    }

    #[no_mangle]
    pub extern "system" fn Java_app_tofu_Core_call(mut env: JNIEnv, _: JClass, request: JString) -> jstring {
        let request: String = env.get_string(&request).map(Into::into).unwrap_or_default();
        env.new_string(super::call(&request))
            .map(|s| s.into_raw())
            .unwrap_or(std::ptr::null_mut())
    }
}
