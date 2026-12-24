//! Android services accessed from Rust through the OS-provided NativeActivity.
use android_activity::AndroidApp;
use jni::{
    errors::Result,
    objects::{JObject, JValue},
    JNIEnv, JavaVM,
};
const HAND: &str = "com.picovr.permission.HAND_TRACKING";

fn with_activity<T>(
    app: &AndroidApp,
    call: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>,
) -> Option<T> {
    // AndroidApp owns the global Activity reference and VM for this call.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let obj = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
    match env.with_local_frame(16, |env| call(env, &obj)) {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("Android service: {e}");
            let _ = env.exception_clear();
            None
        }
    }
}
pub fn allowed(app: &AndroidApp) -> bool {
    with_activity(app, |env, obj| {
        let name = env.new_string(HAND)?;
        Ok(env
            .call_method(
                obj,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&name)],
            )?
            .i()?
            == 0)
    })
    .unwrap_or(false)
}
pub fn request(app: &AndroidApp) {
    let activity = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        with_activity(&activity, |env, obj| {
            let name = env.new_string(HAND)?;
            let list = env.new_object_array(1, "java/lang/String", &name)?;
            env.call_method(
                obj,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&list), JValue::Int(42)],
            )?;
            Ok(())
        });
    }));
}
pub fn copy(app: &AndroidApp, snippet: &str) -> bool {
    with_activity(app, |env, obj| {
        let name = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                obj,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        let label = env.new_string("Spatial Bench material")?;
        let text = env.new_string(snippet)?;
        let clip = env
            .call_static_method(
                "android/content/ClipData",
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JValue::Object(&label), JValue::Object(&text)],
            )?
            .l()?;
        env.call_method(
            manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip)],
        )?;
        Ok(())
    })
    .is_some()
}

// android_main also performs all Vulkan queue submissions. Request the
// platform's display priority once, leaving driver and runtime threads alone.
pub fn display_priority(app: &AndroidApp) {
    with_activity(app, |env, _| {
        let process = env.find_class("android/os/Process")?;
        let priority = env
            .get_static_field(&process, "THREAD_PRIORITY_DISPLAY", "I")?
            .i()?;
        env.call_static_method(
            &process,
            "setThreadPriority",
            "(I)V",
            &[JValue::Int(priority)],
        )?;
        log::info!("Requested Android display priority {priority}");
        Ok(())
    });
}
