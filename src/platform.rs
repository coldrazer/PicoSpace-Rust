//! Android services accessed from Rust through the OS-provided NativeActivity.
use android_activity::AndroidApp;
use jni::{
    errors::{Error, Result},
    jni_sig, jni_str,
    objects::{JObject, JValue},
    refs::Global,
    Env, JavaVM,
};
const HAND: &str = "com.picovr.permission.HAND_TRACKING";

fn with_activity<T>(
    app: &AndroidApp,
    call: impl FnOnce(&mut Env, &JObject) -> Result<T>,
) -> Option<T> {
    let vm_ptr = app.vm_as_ptr();
    let act_ptr = app.activity_as_ptr();
    if vm_ptr.is_null() || act_ptr.is_null() {
        return None;
    }
    let act_raw = act_ptr.cast();
    // SAFETY: AndroidApp owns a valid JavaVM and a global NativeActivity reference
    // for the lifetime of this call. `as_cast_raw::<Global<JObject>>` borrows that
    // global reference without assuming ownership or treating it as a local ref.
    let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) };
    match vm.attach_current_thread(|env| -> Result<T> {
        let obj = unsafe { env.as_cast_raw::<Global<JObject>>(&act_raw)? };
        call(env, obj.as_ref())
    }) {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("Android service: {e}");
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
                jni_str!("checkSelfPermission"),
                jni_sig!("(Ljava/lang/String;)I"),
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
            let list = env.new_object_array(1, jni_str!("java/lang/String"), &name)?;
            env.call_method(
                obj,
                jni_str!("requestPermissions"),
                jni_sig!("([Ljava/lang/String;I)V"),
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
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&name)],
            )?
            .l()?;
        if manager.is_null() {
            return Err(Error::NullPtr("ClipboardManager unavailable"));
        }
        let label = env.new_string("Spatial Bench material")?;
        let text = env.new_string(snippet)?;
        let clip = env
            .call_static_method(
                jni_str!("android/content/ClipData"),
                jni_str!("newPlainText"),
                jni_sig!(
                    "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;"
                ),
                &[JValue::Object(&label), JValue::Object(&text)],
            )?
            .l()?;
        env.call_method(
            &manager,
            jni_str!("setPrimaryClip"),
            jni_sig!("(Landroid/content/ClipData;)V"),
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
        let process = env.find_class(jni_str!("android/os/Process"))?;
        let priority = env
            .get_static_field(&process, jni_str!("THREAD_PRIORITY_DISPLAY"), jni_sig!("I"))?
            .i()?;
        env.call_static_method(
            &process,
            jni_str!("setThreadPriority"),
            jni_sig!("(I)V"),
            &[JValue::Int(priority)],
        )?;
        log::info!("Requested Android display priority {priority}");
        Ok(())
    });
}
