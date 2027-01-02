//! System file dialogs. Desktop: `rfd`. Browser: file selection via `host.rs`.
//! Android: Storage Access Framework via JNI. iOS: temporary cancellation adapter
//! for compiler bring-up; UIKit document selection is not implemented yet.
#[cfg(not(target_os = "ios"))]
use std::path::PathBuf;

#[cfg(target_os = "ios")]
#[path = "dialoge_ios.rs"]
mod ios;
#[cfg(target_os = "ios")]
pub use ios::{pick_file, pick_files, pick_folder, save_file};

#[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

/// Android: the app's own folder in external storage (`Android/data/ch.kritzel.rust/files/Kritzel`), where notebooks
/// live until the user chooses another folder.
#[cfg(target_os = "android")]
pub static ANDROID_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
/// Android: the system's folder picker (GitHub #9: "Choose folder" did nothing). Notebooks are ordinary files, so the
/// chosen folder must have a real path; the Java helper first asks for file access, only when it is missing.
/// Blocks the calling background thread. Why nothing was chosen is said in a system message.
pub fn pick_folder(_title: &str) -> Option<PathBuf> {
    use jni::objects::JValue;
    let hint =
        crate::i18n::t("Erlaube Kritzl den Zugriff auf Dateien und wähle danach den Ordner.");
    let picked = {
        let helper = JAVA_HELPER.get()?;
        let mut env = helper.vm.attach_current_thread().ok()?;
        let hint = env.new_string(hint).ok()?;
        let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
        let value = env
            .call_static_method(
                &class,
                "pickFolder",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&hint)],
            )
            .ok()?
            .l()
            .ok()?;
        if value.is_null() {
            let _ = env.exception_clear();
            return None;
        }
        let picked: String = env
            .get_string(&jni::objects::JString::from(value))
            .ok()?
            .into();
        picked
    };
    if picked == "!" {
        show_note("Ohne Zugriff auf Dateien kann Kritzl keinen anderen Ordner verwenden.");
        return None;
    }
    let mut lines = picked.lines();
    let provider = lines.next();
    if provider == Some(GOOGLE_DRIVE_DOCUMENTS) {
        show_note(
            "Google Drive ist noch nicht als Notizbuchordner verfügbar. Wähle einen lokalen Ordner.",
        );
        return None;
    }
    let folder = provider
        .zip(lines.next())
        .zip(lines.next())
        .and_then(|((provider, id), storage)| tree_path(provider, id, storage))
        .filter(|dir| writable(dir));
    if folder.is_none() {
        show_note(
            "Dieser Ordner lässt sich nicht verwenden. Wähle einen Ordner auf dem Gerät oder der Speicherkarte.",
        );
    }
    folder
}

#[cfg(any(target_os = "android", all(test, unix)))]
const GOOGLE_DRIVE_DOCUMENTS: &str = "com.google.android.apps.docs.storage";

/// Android: a short system message in the app's language (also above the system's own pages).
#[cfg(target_os = "android")]
fn show_note(text: &str) {
    let Some(helper) = JAVA_HELPER.get() else {
        return;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return;
    };
    let result = (|| -> Result<(), jni::errors::Error> {
        let text = env.new_string(crate::i18n::tx(text))?;
        let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
        env.call_static_method(
            &class,
            "showNote",
            "(Ljava/lang/String;)V",
            &[jni::objects::JValue::Object(&text)],
        )?;
        Ok(())
    })();
    if result.is_err() {
        let _ = env.exception_clear();
    }
}

/// Whether files can really be created in `dir` (a file is written and removed again).
#[cfg(target_os = "android")]
fn writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(format!(".kritzl-{}.tmp", std::process::id()));
    let ok = std::fs::write(&probe, b"kritzl").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

/// Path of a folder chosen in Android's picker: `provider` and folder `id` of the tree address (`primary:Notes`,
/// `1A2B-3C4D:Notes` on a memory card, `raw:/storage/…` from Downloads), `storage` is the shared storage
/// (`/storage/emulated/0`). `None` for folders without a path on the device (cloud apps).
#[cfg(any(target_os = "android", all(test, unix)))]
fn tree_path(provider: &str, id: &str, storage: &str) -> Option<PathBuf> {
    let storage = std::path::Path::new(storage);
    let path = match provider {
        "com.android.externalstorage.documents" => {
            let (volume, rest) = id.split_once(':')?;
            let base = match volume {
                "primary" => storage.to_path_buf(),
                "home" => storage.join("Documents"),
                "" => return None,
                card => std::path::Path::new("/storage").join(card),
            };
            if rest.is_empty() {
                base
            } else {
                base.join(rest)
            }
        }
        "com.android.providers.downloads.documents" => match id {
            "downloads" => storage.join("Download"),
            _ => PathBuf::from(id.strip_prefix("raw:")?),
        },
        _ => return None,
    };
    let plain = path.is_absolute()
        && !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir));
    plain.then_some(path)
}

#[cfg(target_arch = "wasm32")]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn pick_folder(_title: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
pub fn pick_file(
    title: &str,
    filter: (&str, &[&str]),
    directory: Option<PathBuf>,
) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter.0, filter.1);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.pick_file()
}

/// Pick several files (e.g. import several PDFs at once). Empty = cancelled.
#[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
pub fn pick_files(
    title: &str,
    filter: (&str, &[&str]),
    directory: Option<PathBuf>,
) -> Vec<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter.0, filter.1);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.pick_files().unwrap_or_default()
}

/// Android: the Java helper's system file picker does not support multi-select yet; one file per selection.
#[cfg(target_os = "android")]
pub fn pick_files(
    title: &str,
    filter: (&str, &[&str]),
    directory: Option<PathBuf>,
) -> Vec<PathBuf> {
    pick_file(title, filter, directory).into_iter().collect()
}

/// Android: JVM and class `ch.kritzel.rust.KritzelActivity` (Java helper in `kritzl-android/java`).
/// The class must be resolved on the activity's main thread: native threads do not see the
/// app class loader, so `find_class` would not find it there.
#[cfg(target_os = "android")]
struct JavaHelper {
    vm: jni::JavaVM,
    class: jni::objects::GlobalRef,
    activity: jni::objects::GlobalRef,
    /// Cached `KritzelActivity.requestFrame()V` method ID, resolved once at startup.
    request_frame: jni::objects::JStaticMethodID,
}

#[cfg(target_os = "android")]
static JAVA_HELPER: std::sync::OnceLock<JavaHelper> = std::sync::OnceLock::new();

/// Call once at startup from `run_android` (`vm`/`activity` are the pointers of the `AndroidApp`).
#[cfg(target_os = "android")]
pub fn init_android_helper(vm: *mut std::ffi::c_void, activity: *mut std::ffi::c_void) {
    let result = (|| -> Result<JavaHelper, jni::errors::Error> {
        let vm = unsafe { jni::JavaVM::from_raw(vm.cast()) }?;
        let (class, activity, request_frame) = {
            let mut env = vm.attach_current_thread()?;
            let activity = unsafe { jni::objects::JObject::from_raw(activity.cast()) };
            let class = env.get_object_class(&activity)?;
            env.register_native_methods(
                &class,
                &[
                    jni::NativeMethod {
                        name: "nativeOnFrameGranted".into(),
                        sig: "(J)V".into(),
                        fn_ptr: native_on_frame_granted as *mut std::ffi::c_void,
                    },
                    jni::NativeMethod {
                        name: "nativeRenderCostNanos".into(),
                        sig: "()J".into(),
                        fn_ptr: native_render_cost_nanos as *mut std::ffi::c_void,
                    },
                ],
            )?;
            let request_frame = env.get_static_method_id(&class, "requestFrame", "()V")?;
            (
                env.new_global_ref(class)?,
                env.new_global_ref(&activity)?,
                request_frame,
            )
        };
        Ok(JavaHelper {
            vm,
            class,
            activity,
            request_frame,
        })
    })();
    match result {
        Ok(helper) => {
            let _ = JAVA_HELPER.set(helper);
        }
        Err(error) => eprintln!("Kritzl: Java-Helfer nicht verfügbar: {error}"),
    }
}

/// JNI callback from `KritzelActivity` when a paced frame is released, on the Java UI thread.
#[cfg(target_os = "android")]
extern "system" fn native_on_frame_granted(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
    grant_nanos: jni::sys::jlong,
) {
    crate::native_latency::note_android_grant(grant_nanos);
    winit::platform::android::frame_granted();
}

/// JNI getter for the smoothed time from grant to finished present, used to size the pacing lead.
#[cfg(target_os = "android")]
extern "system" fn native_render_cost_nanos(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) -> jni::sys::jlong {
    crate::native_latency::android_render_cost_ns()
}

/// Android: has the opt-in frame log been selected in system settings?
#[cfg(target_os = "android")]
pub fn frame_log_enabled() -> bool {
    let Some(helper) = JAVA_HELPER.get() else {
        return false;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return false;
    };
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    env.call_static_method(&class, "frameLogEnabled", "()Z", &[])
        .ok()
        .and_then(|value| value.z().ok())
        .unwrap_or(false)
}

/// Android: ask the activity to post one Choreographer frame callback (called on the UI thread there).
/// Winit calls this from the event loop thread when a redraw must wait for the next display vsync.
#[cfg(target_os = "android")]
pub fn request_frame() {
    let Some(helper) = JAVA_HELPER.get() else {
        return;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return;
    };
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let _ = unsafe {
        env.call_static_method_unchecked(
            &class,
            &helper.request_frame,
            jni::signature::ReturnType::Primitive(jni::signature::Primitive::Void),
            &[],
        )
    };
}

/// MIME types for the filter's extensions (empty = all files).
#[cfg(any(target_os = "android", test))]
fn mime_types(extensions: &[&str]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for ext in extensions {
        let mime = match ext.to_ascii_lowercase().as_str() {
            "pdf" => "application/pdf",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "svg" => "image/svg+xml",
            "mp3" => "audio/mpeg",
            "wav" => "audio/wav",
            "ogg" | "opus" => "audio/ogg",
            "m4a" | "aac" => "audio/mp4",
            "flac" => "audio/flac",
            "mp4" | "m4v" => "video/mp4",
            "webm" => "video/webm",
            "mkv" => "video/x-matroska",
            "mov" => "video/quicktime",
            "csv" => "text/csv",
            "txt" => "text/plain",
            "json" => "application/json",
            "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "xlsm" => "application/vnd.ms-excel.sheet.macroEnabled.12",
            // Unknown extension: do not restrict the filter, otherwise the file could not be selected.
            _ => return Vec::new(),
        };
        if !out.contains(&mime) {
            out.push(mime);
        }
    }
    out
}

/// Android: system file picker (Storage Access Framework). Blocks the calling
/// background thread (`host::pick_file` calls from a thread). Returns a copy of the file in the app cache.
#[cfg(target_os = "android")]
pub fn pick_file(
    _title: &str,
    filter: (&str, &[&str]),
    _directory: Option<PathBuf>,
) -> Option<PathBuf> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let mimes = mime_types(filter.1);
    let string_class = env.find_class("java/lang/String").ok()?;
    let empty = env.new_string("").ok()?;
    let array = env
        .new_object_array(mimes.len() as i32, string_class, empty)
        .ok()?;
    for (index, mime) in mimes.iter().enumerate() {
        let value = env.new_string(mime).ok()?;
        env.set_object_array_element(&array, index as i32, value)
            .ok()?;
    }
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let value = env
        .call_static_method(
            &class,
            "pickFile",
            "([Ljava/lang/String;)Ljava/lang/String;",
            &[jni::objects::JValue::Object(&array)],
        )
        .ok()?
        .l()
        .ok()?;
    if value.is_null() {
        let _ = env.exception_clear();
        return None;
    }
    let path: String = env
        .get_string(&jni::objects::JString::from(value))
        .ok()?
        .into();
    Some(PathBuf::from(path))
}

#[cfg(target_arch = "wasm32")]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn pick_file(
    _title: &str,
    _filter: (&str, &[&str]),
    _directory: Option<PathBuf>,
) -> Option<PathBuf> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_arch = "wasm32")))]
pub fn save_file(
    title: &str,
    name: String,
    filter: (&str, &[&str]),
    directory: Option<PathBuf>,
) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter.0, filter.1)
        .set_file_name(name);
    if let Some(directory) = directory {
        dialog = dialog.set_directory(directory);
    }
    dialog.save_file()
}

/// Android: "Save as" via the system file picker (ACTION_CREATE_DOCUMENT). Returns a path in the
/// app cache that the caller writes to; `host::write_linked` then calls [`commit_save`], which
/// copies the file to the chosen location. Blocks the background thread until the answer arrives.
#[cfg(target_os = "android")]
pub fn save_file(
    _title: &str,
    name: String,
    filter: (&str, &[&str]),
    _directory: Option<PathBuf>,
) -> Option<PathBuf> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let mime = match mime_types(filter.1).as_slice() {
        [single] => *single,
        _ => "*/*",
    };
    let name = env.new_string(name).ok()?;
    let mime = env.new_string(mime).ok()?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let value = env
        .call_static_method(
            &class,
            "saveFile",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[
                jni::objects::JValue::Object(&name),
                jni::objects::JValue::Object(&mime),
            ],
        )
        .ok()?
        .l()
        .ok()?;
    if value.is_null() {
        let _ = env.exception_clear();
        return None;
    }
    let path: String = env
        .get_string(&jni::objects::JString::from(value))
        .ok()?
        .into();
    Some(PathBuf::from(path))
}

/// Android: language tag of the system (or of the per-app language), e.g. `en-US`.
#[cfg(target_os = "android")]
pub fn system_language() -> Option<String> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let result = (|| -> Result<String, jni::errors::Error> {
        let locale = env
            .call_static_method(
                "java/util/Locale",
                "getDefault",
                "()Ljava/util/Locale;",
                &[],
            )?
            .l()?;
        let tag = env
            .call_method(&locale, "toLanguageTag", "()Ljava/lang/String;", &[])?
            .l()?;
        let tag: String = env.get_string(&jni::objects::JString::from(tag))?.into();
        Ok(tag)
    })();
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result.ok()
}

/// Android: put text on the system clipboard (`ClipboardManager.setPrimaryClip`), purely via JNI from Rust.
/// Android rejects very large texts (binder limit around 1 MB); then only the app-internal copy remains.
#[cfg(target_os = "android")]
pub fn clipboard_set(text: &str) -> bool {
    let Some(helper) = JAVA_HELPER.get() else {
        return false;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return false;
    };
    let result = (|| -> Result<(), jni::errors::Error> {
        use jni::objects::JValue;
        let service = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                helper.activity.as_obj(),
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let label = env.new_string("Kritzl")?;
        let value = env.new_string(text)?;
        let clip = env
            .call_static_method(
                "android/content/ClipData",
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JValue::Object(&label), JValue::Object(&value)],
            )?
            .l()?;
        env.call_method(
            &manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JValue::Object(&clip)],
        )?;
        Ok(())
    })();
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result.is_ok()
}

/// Android: put an image (encoded PNG/JPEG/GIF/WebP) on the system clipboard, through the app's own content
/// provider (`ClipImageProvider.java`). Writes a file: call it from a background thread only.
#[cfg(target_os = "android")]
pub fn clipboard_set_image(bytes: &[u8]) -> bool {
    let extension = match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        Ok(image::ImageFormat::Gif) => "gif",
        Ok(image::ImageFormat::WebP) => "webp",
        _ => return false,
    };
    let Some(helper) = JAVA_HELPER.get() else {
        return false;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return false;
    };
    let result = (|| -> Result<bool, jni::errors::Error> {
        use jni::objects::JValue;
        let array = env.byte_array_from_slice(bytes)?;
        let extension = env.new_string(extension)?;
        // The class reference of the activity: `find_class` does not see app classes from a native thread.
        let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
        env.call_static_method(
            &class,
            "copyImage",
            "([BLjava/lang/String;)Z",
            &[JValue::Object(&array), JValue::Object(&extension)],
        )?
        .z()
    })();
    result.unwrap_or_else(|_| {
        let _ = env.exception_clear();
        false
    })
}

/// Tablet: when something was last copied inside the app (Unix milliseconds); a screenshot must be newer.
#[cfg(target_os = "android")]
static COPIED_AT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

#[cfg(target_os = "android")]
fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Android: remember that the app itself just copied something.
#[cfg(target_os = "android")]
pub fn note_own_copy() {
    COPIED_AT.store(now_millis(), std::sync::atomic::Ordering::Relaxed);
}

/// Android: ask for access to pictures (system dialog); nothing happens if it was granted already.
#[cfg(target_os = "android")]
pub fn ask_screenshot_access() {
    let Some(helper) = JAVA_HELPER.get() else {
        return;
    };
    let Ok(mut env) = helper.vm.attach_current_thread() else {
        return;
    };
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    if env
        .call_static_method(&class, "askScreenshotAccess", "()V", &[])
        .is_err()
    {
        let _ = env.exception_clear();
    }
}

/// Android: the newest screenshot of the last ten minutes, if it is newer than the system clipboard and the app's own
/// copy. The screenshot tools of some tablets (Lenovo) only save the picture and never copy it (2026-12-29).
#[cfg(target_os = "android")]
pub fn newest_screenshot() -> Option<Vec<u8>> {
    const RECENT_MS: i64 = 10 * 60 * 1000;
    let after = (now_millis() - RECENT_MS)
        .max(clipboard_stamp().unwrap_or(0))
        .max(COPIED_AT.load(std::sync::atomic::Ordering::Relaxed));
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let result = (|| -> Result<Option<Vec<u8>>, jni::errors::Error> {
        let value = env
            .call_static_method(
                &class,
                "newestScreenshot",
                "(J)[B",
                &[jni::objects::JValue::Long(after)],
            )?
            .l()?;
        if value.is_null() {
            return Ok(None);
        }
        let bytes = env.convert_byte_array(jni::objects::JByteArray::from(value))?;
        Ok(Some(bytes).filter(|b| !b.is_empty()))
    })();
    let found = result.unwrap_or_else(|_| {
        let _ = env.exception_clear();
        None
    });
    eprintln!(
        "Kritzl: newest screenshot: {}",
        found
            .as_ref()
            .map_or("none".to_owned(), |b| format!("{} bytes", b.len()))
    );
    found
}

/// Android: request from the home screen widget (notebook ID, or `"NEW"` for a new notebook), taken once.
/// Cheap static call, the caller throttles it.
#[cfg(target_os = "android")]
pub fn take_open_request() -> Option<String> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let value = env
        .call_static_method(&class, "takeOpenRequest", "()Ljava/lang/String;", &[])
        .ok()?
        .l()
        .ok()?;
    if value.is_null() {
        let _ = env.exception_clear();
        return None;
    }
    let text: String = env
        .get_string(&jni::objects::JString::from(value))
        .ok()?
        .into();
    Some(text)
}

/// Android: text of the on-screen keyboard that never arrives as key events (umlauts, accents, emoji, whole words),
/// taken once. Only call this shortly after winit reported such an event.
#[cfg(target_os = "android")]
pub fn take_typed_text() -> Option<String> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let value = env
        .call_static_method(&class, "takeTypedText", "()Ljava/lang/String;", &[])
        .ok()?
        .l()
        .ok()?;
    if value.is_null() {
        return None;
    }
    let text: String = env
        .get_string(&jni::objects::JString::from(value))
        .ok()?
        .into();
    Some(text)
}

/// Android: height in pixels at the lower edge of the window that the on-screen keyboard covers (0: closed or floating).
#[cfg(target_os = "android")]
pub fn keyboard_height() -> Option<i32> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    env.call_static_method(&class, "keyboardHeight", "()I", &[])
        .ok()?
        .i()
        .ok()
}

/// Android: time stamp of the current system clipboard content (`ClipDescription.getTimestamp`, API 26). Reads only
/// the description, never the content, so it shows no pop-up. `None` if the clipboard is empty or not readable.
#[cfg(target_os = "android")]
pub fn clipboard_stamp() -> Option<i64> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let result = (|| -> Result<Option<i64>, jni::errors::Error> {
        use jni::objects::JValue;
        let service = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                helper.activity.as_obj(),
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let description = env
            .call_method(
                &manager,
                "getPrimaryClipDescription",
                "()Landroid/content/ClipDescription;",
                &[],
            )?
            .l()?;
        if description.is_null() {
            return Ok(None);
        }
        Ok(Some(
            env.call_method(&description, "getTimestamp", "()J", &[])?
                .j()?,
        ))
    })();
    result.unwrap_or_else(|_| {
        let _ = env.exception_clear();
        None
    })
}

/// Android: text from the system clipboard (first item, as text). `None` if it is empty or
/// Android denies access (from Android 10 on, only for the app in the foreground).
#[cfg(target_os = "android")]
pub fn clipboard_text() -> Option<String> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let result = (|| -> Result<Option<String>, jni::errors::Error> {
        use jni::objects::JValue;
        let activity = helper.activity.as_obj();
        let service = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let clip = env
            .call_method(
                &manager,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        if clip.is_null() {
            return Ok(None);
        }
        if env.call_method(&clip, "getItemCount", "()I", &[])?.i()? < 1 {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        let text = env
            .call_method(
                &item,
                "coerceToText",
                "(Landroid/content/Context;)Ljava/lang/CharSequence;",
                &[JValue::Object(activity)],
            )?
            .l()?;
        if text.is_null() {
            return Ok(None);
        }
        let string = env
            .call_method(&text, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let string = jni::objects::JString::from(string);
        let value: String = env.get_string(&string)?.into();
        Ok(Some(value))
    })();
    match result {
        Ok(value) => {
            eprintln!(
                "Kritzl: Systemablage gelesen: {}",
                value.as_ref().map_or("leer".to_owned(), |v| format!(
                    "{} Zeichen",
                    v.chars().count()
                ))
            );
            value
        }
        Err(error) => {
            eprintln!("Kritzl: Systemablage nicht lesbar: {error}");
            let _ = env.exception_clear();
            None
        }
    }
}

/// Android: image from the system clipboard (item with URI and image type, e.g. copied from Gallery, Photos
/// or a browser). Reads the bytes via `ContentResolver.openInputStream`. `None` if it holds no image.
/// At most 40 MB, so that a huge file does not fill memory.
#[cfg(target_os = "android")]
pub fn clipboard_image() -> Option<Vec<u8>> {
    let helper = JAVA_HELPER.get()?;
    let mut env = helper.vm.attach_current_thread().ok()?;
    let result = (|| -> Result<Option<Vec<u8>>, jni::errors::Error> {
        use jni::objects::{JByteArray, JValue};
        let activity = helper.activity.as_obj();
        let service = env.new_string("clipboard")?;
        let manager = env
            .call_method(
                activity,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )?
            .l()?;
        let clip = env
            .call_method(
                &manager,
                "getPrimaryClip",
                "()Landroid/content/ClipData;",
                &[],
            )?
            .l()?;
        if clip.is_null() || env.call_method(&clip, "getItemCount", "()I", &[])?.i()? < 1 {
            return Ok(None);
        }
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(0)],
            )?
            .l()?;
        let uri = env
            .call_method(&item, "getUri", "()Landroid/net/Uri;", &[])?
            .l()?;
        if uri.is_null() {
            return Ok(None);
        }
        let resolver = env
            .call_method(
                activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let mime = env
            .call_method(
                &resolver,
                "getType",
                "(Landroid/net/Uri;)Ljava/lang/String;",
                &[JValue::Object(&uri)],
            )?
            .l()?;
        if mime.is_null() {
            return Ok(None);
        }
        let mime: String = env.get_string(&jni::objects::JString::from(mime))?.into();
        if !mime.starts_with("image/") {
            return Ok(None);
        }
        let stream = env
            .call_method(
                &resolver,
                "openInputStream",
                "(Landroid/net/Uri;)Ljava/io/InputStream;",
                &[JValue::Object(&uri)],
            )?
            .l()?;
        if stream.is_null() {
            return Ok(None);
        }
        let buffer: JByteArray = env.new_byte_array(64 * 1024)?;
        let mut bytes: Vec<u8> = Vec::new();
        let mut chunk = vec![0i8; 64 * 1024];
        loop {
            let n = env
                .call_method(&stream, "read", "([B)I", &[JValue::Object(&buffer)])?
                .i()?;
            if n < 0 {
                break;
            }
            let n = n as usize;
            env.get_byte_array_region(&buffer, 0, &mut chunk[..n])?;
            bytes.extend(chunk[..n].iter().map(|b| *b as u8));
            if bytes.len() > 40 * 1024 * 1024 {
                let _ = env.call_method(&stream, "close", "()V", &[]);
                return Ok(None);
            }
        }
        let _ = env.call_method(&stream, "close", "()V", &[]);
        Ok(Some(bytes).filter(|b| !b.is_empty()))
    })();
    match result {
        Ok(value) => {
            eprintln!(
                "Kritzl: Systemablage Bild: {}",
                value
                    .as_ref()
                    .map_or("keins".to_owned(), |v| format!("{} Bytes", v.len()))
            );
            value
        }
        Err(error) => {
            eprintln!("Kritzl: Systemablage Bild nicht lesbar: {error}");
            let _ = env.exception_clear();
            None
        }
    }
}

/// Android: open a URI with the responsible app (`Intent.ACTION_VIEW`), purely via JNI from Rust.
/// The caller validates the URI (http/https/mailto, `normalize_link`).
#[cfg(target_os = "android")]
pub fn view_url(url: &str) -> Result<(), String> {
    let helper = JAVA_HELPER
        .get()
        .ok_or("Link öffnen: Java-Helfer fehlt.".to_string())?;
    let mut env = helper
        .vm
        .attach_current_thread()
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), jni::errors::Error> {
        use jni::objects::JValue;
        let action = env.new_string("android.intent.action.VIEW")?;
        let url = env.new_string(url)?;
        let uri = env
            .call_static_method(
                "android/net/Uri",
                "parse",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&url)],
            )?
            .l()?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;Landroid/net/Uri;)V",
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        // Start from a native thread without its own task.
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000)],
        )?;
        env.call_method(
            helper.activity.as_obj(),
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    })();
    if result.is_err() {
        // E.g. ActivityNotFoundException: clear the exception, otherwise the next JNI call aborts.
        let _ = env.exception_clear();
    }
    result.map_err(|e| format!("Link konnte nicht geöffnet werden ({e})"))
}

/// Android: hand a file to the system share sheet (`ACTION_SEND`), purely via JNI from Rust.
/// Android requires a `content://` URI; without a FileProvider (Java), the file is created in `MediaStore.Downloads`
/// for that (`Download/Kritzel/`, Android 10 and later). Android renames on name clashes itself ("Name (1).png").
#[cfg(target_os = "android")]
pub fn share_bytes(bytes: &[u8], name: &str, mime: &str, title: &str) -> Result<(), String> {
    let helper = JAVA_HELPER
        .get()
        .ok_or("Teilen: Java-Helfer fehlt.".to_string())?;
    let mut env = helper
        .vm
        .attach_current_thread()
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        use jni::objects::JValue;
        let jni_err = |e: jni::errors::Error| e.to_string();
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")
            .and_then(|v| v.i())
            .map_err(jni_err)?;
        if sdk < 29 {
            return Err("Teilen braucht mindestens Android 10.".into());
        }
        let activity = helper.activity.as_obj();
        let values = env
            .new_object("android/content/ContentValues", "()V", &[])
            .map_err(jni_err)?;
        for (key, value) in [
            ("_display_name", name),
            ("mime_type", mime),
            ("relative_path", "Download/Kritzel"),
        ] {
            let key = env.new_string(key).map_err(jni_err)?;
            let value = env.new_string(value).map_err(jni_err)?;
            env.call_method(
                &values,
                "put",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&key), JValue::Object(&value)],
            )
            .map_err(jni_err)?;
        }
        let collection = env
            .get_static_field(
                "android/provider/MediaStore$Downloads",
                "EXTERNAL_CONTENT_URI",
                "Landroid/net/Uri;",
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        let resolver = env
            .call_method(
                activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        let uri = env
            .call_method(
                &resolver,
                "insert",
                "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;",
                &[JValue::Object(&collection), JValue::Object(&values)],
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        if uri.is_null() {
            return Err("Teilen: Android hat die Datei nicht angelegt.".into());
        }
        let stream = env
            .call_method(
                &resolver,
                "openOutputStream",
                "(Landroid/net/Uri;)Ljava/io/OutputStream;",
                &[JValue::Object(&uri)],
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        if stream.is_null() {
            return Err("Teilen: Datei liess sich nicht öffnen.".into());
        }
        let array = env.byte_array_from_slice(bytes).map_err(jni_err)?;
        let written = env.call_method(&stream, "write", "([B)V", &[JValue::Object(&array)]);
        // Always close, even if writing failed.
        let closed = env.call_method(&stream, "close", "()V", &[]);
        written.map_err(jni_err)?;
        closed.map_err(jni_err)?;

        let action = env
            .new_string("android.intent.action.SEND")
            .map_err(jni_err)?;
        let intent = env
            .new_object(
                "android/content/Intent",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&action)],
            )
            .map_err(jni_err)?;
        let mime = env.new_string(mime).map_err(jni_err)?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&mime)],
        )
        .map_err(jni_err)?;
        let extra = env
            .new_string("android.intent.extra.STREAM")
            .map_err(jni_err)?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
            &[JValue::Object(&extra), JValue::Object(&uri)],
        )
        .map_err(jni_err)?;
        // Read permission for the app the user picks in the share sheet.
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(1)],
        )
        .map_err(jni_err)?;
        let title = env.new_string(title).map_err(jni_err)?;
        let chooser = env
            .call_static_method(
                "android/content/Intent",
                "createChooser",
                "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
                &[JValue::Object(&intent), JValue::Object(&title)],
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        env.call_method(
            &chooser,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(0x1000_0000)],
        )
        .map_err(jni_err)?;
        env.call_method(
            activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&chooser)],
        )
        .map_err(jni_err)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = env.exception_clear();
    }
    result.map_err(|e| format!("Teilen fehlgeschlagen: {e}"))
}

/// Android: build and start an intent for a file saved with [`save_file`]. `build` receives the target URI
/// (`content://`) and returns the finished intent. The caller sets read permission for the target app via flags.
#[cfg(target_os = "android")]
fn start_for_saved(
    path: &std::path::Path,
    build: impl for<'a> FnOnce(
        &mut jni::JNIEnv<'a>,
        &jni::objects::JObject<'a>,
    ) -> Result<jni::objects::JObject<'a>, jni::errors::Error>,
) -> Result<(), String> {
    let helper = JAVA_HELPER.get().ok_or("Java-Helfer fehlt.".to_string())?;
    let mut env = helper
        .vm
        .attach_current_thread()
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<(), String> {
        use jni::objects::JValue;
        let jni_err = |e: jni::errors::Error| e.to_string();
        let arg = env.new_string(path.to_string_lossy()).map_err(jni_err)?;
        let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
        let uri = env
            .call_static_method(
                &class,
                "savedUri",
                "(Ljava/lang/String;)Landroid/net/Uri;",
                &[JValue::Object(&arg)],
            )
            .and_then(|v| v.l())
            .map_err(jni_err)?;
        if uri.is_null() {
            return Err("Der gewählte Speicherort ist nicht mehr bekannt.".into());
        }
        let intent = build(&mut env, &uri).map_err(jni_err)?;
        env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            // FLAG_GRANT_READ_URI_PERMISSION | FLAG_ACTIVITY_NEW_TASK
            &[JValue::Int(0x1000_0001)],
        )
        .map_err(jni_err)?;
        env.call_method(
            helper.activity.as_obj(),
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        )
        .map_err(jni_err)?;
        Ok(())
    })();
    if result.is_err() {
        // E.g. ActivityNotFoundException: clear the exception, otherwise the next JNI call aborts.
        let _ = env.exception_clear();
    }
    result
}

/// Android: open a PDF saved with [`save_file`] in a PDF app (`ACTION_VIEW`), purely via JNI from Rust.
#[cfg(target_os = "android")]
pub fn view_saved(path: &std::path::Path) -> Result<(), String> {
    start_for_saved(path, |env, uri| {
        use jni::objects::JValue;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("pdf");
        let mime_str = mime_types(&[ext])
            .into_iter()
            .next()
            .unwrap_or("application/pdf");
        let mime = env.new_string(mime_str)?;
        env.call_method(
            &intent,
            "setDataAndType",
            "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(uri), JValue::Object(&mime)],
        )?;
        Ok(intent)
    })
    .map_err(|e| format!("PDF konnte nicht geöffnet werden ({e})"))
}

/// Android: hand a PDF saved with [`save_file`] to the share sheet (`ACTION_SEND`).
#[cfg(target_os = "android")]
pub fn share_saved(path: &std::path::Path) -> Result<(), String> {
    start_for_saved(path, |env, uri| {
        use jni::objects::JValue;
        let action = env.new_string("android.intent.action.SEND")?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&action)],
        )?;
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("pdf");
        let mime_str = mime_types(&[ext])
            .into_iter()
            .next()
            .unwrap_or("application/pdf");
        let mime = env.new_string(mime_str)?;
        env.call_method(
            &intent,
            "setType",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[JValue::Object(&mime)],
        )?;
        let extra = env.new_string("android.intent.extra.STREAM")?;
        env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
            &[JValue::Object(&extra), JValue::Object(uri)],
        )?;
        let title = env.new_string("PDF teilen")?;
        env.call_static_method(
            "android/content/Intent",
            "createChooser",
            "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
            &[JValue::Object(&intent), JValue::Object(&title)],
        )?
        .l()
    })
    .map_err(|e| format!("PDF konnte nicht geteilt werden ({e})"))
}

/// Android: copies a fully written cache file chosen with [`save_file`] to the location chosen by the
/// user. A no-op (`Ok`) for all other paths.
#[cfg(target_os = "android")]
pub fn commit_save(path: &std::path::Path) -> Result<(), String> {
    if !path.to_string_lossy().contains("/cache/export/") {
        return Ok(());
    }
    let helper = JAVA_HELPER
        .get()
        .ok_or("Speichern: Java-Helfer fehlt.".to_string())?;
    let mut env = helper
        .vm
        .attach_current_thread()
        .map_err(|e| e.to_string())?;
    let arg = env
        .new_string(path.to_string_lossy())
        .map_err(|e| e.to_string())?;
    let class = unsafe { jni::objects::JClass::from_raw(helper.class.as_obj().as_raw()) };
    let ok = env
        .call_static_method(
            &class,
            "commitSave",
            "(Ljava/lang/String;)Z",
            &[jni::objects::JValue::Object(&arg)],
        )
        .and_then(|v| v.z())
        .map_err(|e| e.to_string())?;
    if ok {
        Ok(())
    } else {
        Err("Speichern am gewählten Ort fehlgeschlagen.".into())
    }
}

#[cfg(target_arch = "wasm32")]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn save_file(
    _title: &str,
    _name: String,
    _filter: (&str, &[&str]),
    _directory: Option<PathBuf>,
) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::mime_types;
    #[cfg(unix)]
    use super::tree_path;
    #[cfg(unix)]
    use std::path::PathBuf;

    #[test]
    #[cfg(unix)] // Android paths use Unix semantics, even when tested on a host.
    fn a_folder_from_the_android_picker_becomes_a_path() {
        let docs = "com.android.externalstorage.documents";
        let downloads = "com.android.providers.downloads.documents";
        let at = |provider, id| tree_path(provider, id, "/storage/emulated/0");
        let path = |p: &str| Some(PathBuf::from(p));
        assert_eq!(at(docs, "primary:"), path("/storage/emulated/0"));
        assert_eq!(
            at(docs, "primary:Documents/Uni: Mathe"),
            path("/storage/emulated/0/Documents/Uni: Mathe")
        );
        assert_eq!(
            at(docs, "1A2B-3C4D:Notes"),
            path("/storage/1A2B-3C4D/Notes")
        );
        assert_eq!(
            at(docs, "home:Notes"),
            path("/storage/emulated/0/Documents/Notes")
        );
        assert_eq!(
            at(downloads, "raw:/storage/emulated/0/Download/Kritzl"),
            path("/storage/emulated/0/Download/Kritzl")
        );
        assert_eq!(
            at(downloads, "downloads"),
            path("/storage/emulated/0/Download")
        );
        // Cloud apps and media ids have no path; nothing leads out of the chosen storage.
        assert_eq!(at(super::GOOGLE_DRIVE_DOCUMENTS, "acc=1"), None);
        assert_eq!(at(downloads, "msd:42"), None);
        assert_eq!(at(docs, "primary:../../data"), None);
    }

    #[test]
    fn mime_types_for_known_and_unknown_extensions() {
        assert_eq!(mime_types(&["pdf"]), vec!["application/pdf"]);
        assert_eq!(mime_types(&["jpg", "jpeg"]), vec!["image/jpeg"]);
        // An unknown extension lifts the restriction.
        assert!(mime_types(&["pdf", "xyz"]).is_empty());
        assert!(mime_types(&[]).is_empty());
    }
}
