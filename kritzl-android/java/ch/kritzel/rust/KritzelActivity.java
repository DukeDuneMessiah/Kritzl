package ch.kritzel.rust;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.OpenableColumns;
import android.view.Display;
import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.WindowManager;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Map;

/**
 * Small helper without domain logic (see docs/ANDROID.md).
 * The UI runs in Rust; this only holds the part NativeActivity cannot do:
 * receiving the result of system dialogs (Storage Access Framework).
 *
 * {@link #pickFile} is called from a Rust background thread, blocks until the answer
 * and returns the path of a copy in the app cache (or null on cancel). Notebooks stay in
 * the app's own folder; this only imports.
 */
public class KritzelActivity extends NativeActivity {
    private static final int REQ_OPEN = 4711;
    private static final int REQ_SAVE = 4712;
    private static final Object LOCK = new Object();
    private static KritzelActivity instance;
    private static boolean done;
    private static String result;

    /** Request of the home screen widget: notebook ID or "NEW"; Rust takes it once ({@link #takeOpenRequest}). */
    private static String openRequest;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // Before super: the native thread may already ask while super.onCreate runs.
        rememberRequest(getIntent());
        super.onCreate(savedInstanceState);
        instance = this;
        configureLowLatencyWindow();
    }

    /**
     * Pen latency on the tablet: request the highest supported refresh rate for this resolution (the system
     * otherwise keeps a 90 Hz panel at 60 Hz for this app) and, where the framework supports it (Android 11+),
     * unbuffered pointer dispatch so batched stylus samples reach the native loop without waiting for the next
     * vsync callback. Posted so the decor view is attached when the unbuffered flag is set.
     */
    private void configureLowLatencyWindow() {
        getWindow().getDecorView().post(new Runnable() {
            @Override
            public void run() {
                requestHighRefreshRate();
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    try {
                        getWindow().setPreferMinimalPostProcessing(true);
                    } catch (RuntimeException ignored) {
                    }
                    try {
                        getWindow().getDecorView()
                                .requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_POINTER);
                    } catch (RuntimeException ignored) {
                    }
                }
            }
        });
    }

    private void requestHighRefreshRate() {
        try {
            Display display = getWindowManager().getDefaultDisplay();
            Display.Mode current = display.getMode();
            Display.Mode best = current;
            for (Display.Mode mode : display.getSupportedModes()) {
                if (mode.getPhysicalWidth() == current.getPhysicalWidth()
                        && mode.getPhysicalHeight() == current.getPhysicalHeight()
                        && mode.getRefreshRate() > best.getRefreshRate()) {
                    best = mode;
                }
            }
            if (best.getRefreshRate() > current.getRefreshRate()) {
                WindowManager.LayoutParams attrs = getWindow().getAttributes();
                attrs.preferredDisplayModeId = best.getModeId();
                getWindow().setAttributes(attrs);
            }
        } catch (RuntimeException ignored) {
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        super.surfaceCreated(holder);
        applyFrameRate(holder.getSurface());
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        super.surfaceChanged(holder, format, width, height);
        applyFrameRate(holder.getSurface());
    }

    /** Ask SurfaceFlinger directly for the panel's highest refresh rate; some vendors ignore the window hint. */
    private void applyFrameRate(Surface surface) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return;
        }
        try {
            float best = 0.0f;
            for (Display.Mode mode : getWindowManager().getDefaultDisplay().getSupportedModes()) {
                if (mode.getRefreshRate() > best) {
                    best = mode.getRefreshRate();
                }
            }
            if (best > 0.0f) {
                surface.setFrameRate(best, Surface.FRAME_RATE_COMPATIBILITY_DEFAULT);
            }
        } catch (RuntimeException ignored) {
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        rememberRequest(intent);
    }

    @Override
    protected void onPause() {
        super.onPause();
        // The widget shows the last opened notebooks; Rust has written the list in the background by now.
        try {
            RecentWidgetProvider.updateAll(this);
        } catch (RuntimeException ignored) {
        }
    }

    private static void rememberRequest(Intent intent) {
        if (intent == null) {
            return;
        }
        String id = intent.getStringExtra("notebook_id");
        String request = id != null ? id : (intent.getBooleanExtra("new_notebook", false)
                || "1".equals(intent.getStringExtra("new_notebook")) ? "NEW"
                : ("1".equals(intent.getStringExtra("quick_note")) ? "QUICK" : null));
        if (request != null && !request.isEmpty()) {
            synchronized (LOCK) {
                openRequest = request;
            }
            // Consumed: a later re-delivery of the same intent (rotation) must not open it again.
            intent.removeExtra("notebook_id");
            intent.removeExtra("new_notebook");
            intent.removeExtra("quick_note");
        }
    }

    /** Called from Rust (UI thread, a few times per second): pending widget request or null. */
    public static String takeOpenRequest() {
        synchronized (LOCK) {
            String request = openRequest;
            openRequest = null;
            return request;
        }
    }

    /** Called from a Rust background thread: put this image on the system clipboard. */
    public static boolean copyImage(byte[] image, String extension) {
        KritzelActivity activity = instance;
        return activity != null && ClipImageProvider.copy(activity, image, extension);
    }

    private static final int REQ_PHOTOS = 4713;
    private static final long MAX_SCREENSHOT_BYTES = 40L * 1024 * 1024;

    private static String photoPermission() {
        return android.os.Build.VERSION.SDK_INT >= 33 ? "android.permission.READ_MEDIA_IMAGES"
                : "android.permission.READ_EXTERNAL_STORAGE";
    }

    /** Called from Rust when the user switches on pasting screenshots: system dialog for access to pictures. */
    public static void askScreenshotAccess() {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                if (activity.checkSelfPermission(photoPermission())
                        != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                    activity.requestPermissions(new String[] {photoPermission()}, REQ_PHOTOS);
                }
            }
        });
    }

    /**
     * Called from Rust on paste: the newest screenshot saved at or after this time (Unix milliseconds), or null
     * without one or without the permission.
     */
    public static byte[] newestScreenshot(long afterMillis) {
        KritzelActivity activity = instance;
        if (activity == null || activity.checkSelfPermission(photoPermission())
                != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            return null;
        }
        Uri images = android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI;
        try {
            Uri uri = null;
            Cursor cursor = activity.getContentResolver().query(images, new String[] {"_id", "_size"},
                    "bucket_display_name LIKE '%creenshot%' AND date_added >= ?",
                    new String[] {String.valueOf(afterMillis / 1000)}, "date_added DESC, _id DESC");
            if (cursor != null) {
                try {
                    if (cursor.moveToFirst() && cursor.getLong(1) <= MAX_SCREENSHOT_BYTES) {
                        uri = android.content.ContentUris.withAppendedId(images, cursor.getLong(0));
                    }
                } finally {
                    cursor.close();
                }
            }
            InputStream in = uri == null ? null : activity.getContentResolver().openInputStream(uri);
            if (in == null) {
                return null;
            }
            try {
                java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
                byte[] buffer = new byte[64 * 1024];
                int n;
                while ((n = in.read(buffer)) > 0) {
                    out.write(buffer, 0, n);
                }
                return out.toByteArray();
            } finally {
                in.close();
            }
        } catch (java.io.IOException e) {
            return null;
        } catch (RuntimeException e) {
            return null;
        }
    }

    /** Text of the on-screen keyboard that has no key events, until Rust takes it ({@link #takeTypedText}). */
    private static final StringBuilder TYPED_TEXT = new StringBuilder();

    /**
     * Characters without a key of their own (umlauts, accents, emoji, whole words) arrive as one ACTION_MULTIPLE
     * event. The native layer cannot read its text, passes the event on unhandled, and it ends up here.
     */
    @Override
    @SuppressWarnings("deprecation")
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getAction() == KeyEvent.ACTION_MULTIPLE && event.getKeyCode() == KeyEvent.KEYCODE_UNKNOWN) {
            String characters = event.getCharacters();
            if (characters != null) {
                synchronized (TYPED_TEXT) {
                    TYPED_TEXT.append(characters);
                }
                return true;
            }
        }
        return super.dispatchKeyEvent(event);
    }

    /** Called from Rust (UI thread, shortly after such an event): the pending text or null. */
    public static String takeTypedText() {
        synchronized (TYPED_TEXT) {
            if (TYPED_TEXT.length() == 0) {
                return null;
            }
            String text = TYPED_TEXT.toString();
            TYPED_TEXT.setLength(0);
            return text;
        }
    }

    @Override
    protected void onDestroy() {
        if (instance == this) {
            instance = null;
        }
        finish(null);
        super.onDestroy();
    }

    private static void finish(String path) {
        synchronized (LOCK) {
            result = path;
            done = true;
            LOCK.notifyAll();
        }
    }

    /** Opens the system file picker; {@code mimes} may be empty (all files). */
    public static String pickFile(String[] mimes) {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return null;
        }
        synchronized (LOCK) {
            done = false;
            result = null;
        }
        final String[] types = mimes == null ? new String[0] : mimes;
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setType("*/*");
                    if (types.length > 0) {
                        intent.putExtra(Intent.EXTRA_MIME_TYPES, types);
                    }
                    activity.startActivityForResult(intent, REQ_OPEN);
                } catch (Exception e) {
                    finish(null);
                }
            }
        });
        synchronized (LOCK) {
            while (!done) {
                try {
                    LOCK.wait();
                } catch (InterruptedException e) {
                    return null;
                }
            }
            return result;
        }
    }

    /** Destinations the user chose via "Save as": cache path -> content:// URI. */
    private static final Map<String, Uri> SAVE_TARGETS = new HashMap<String, Uri>();
    private static String saveCachePath;

    private static String safeName(String name) {
        String clean = name == null ? "datei" : name.replace('/', '_').replace('\\', '_');
        if (clean.isEmpty() || clean.startsWith(".")) {
            clean = "datei" + clean;
        }
        return clean;
    }

    /**
     * "Save as": opens ACTION_CREATE_DOCUMENT and returns the path of a file in the app cache
     * that Rust writes to. After writing, {@link #commitSave} copies it to the chosen location.
     */
    public static String saveFile(final String name, final String mime) {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return null;
        }
        final String safe = safeName(name);
        File dir = new File(activity.getCacheDir(), "export");
        dir.mkdirs();
        final String cachePath = new File(dir, safe).getAbsolutePath();
        synchronized (LOCK) {
            done = false;
            result = null;
            saveCachePath = cachePath;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setType(mime == null || mime.isEmpty() ? "*/*" : mime);
                    intent.putExtra(Intent.EXTRA_TITLE, safe);
                    activity.startActivityForResult(intent, REQ_SAVE);
                } catch (Exception e) {
                    finish(null);
                }
            }
        });
        synchronized (LOCK) {
            while (!done) {
                try {
                    LOCK.wait();
                } catch (InterruptedException e) {
                    return null;
                }
            }
            return result;
        }
    }

    /** Destination the user chose for this cache file (for open/share from Rust via JNI), otherwise null. */
    public static Uri savedUri(String cachePath) {
        synchronized (LOCK) {
            return SAVE_TARGETS.get(cachePath);
        }
    }

    /** Copies the fully written cache file to the chosen location. True if something arrived there. */
    public static boolean commitSave(String cachePath) {
        final KritzelActivity activity = instance;
        Uri uri;
        synchronized (LOCK) {
            uri = SAVE_TARGETS.get(cachePath);
        }
        if (activity == null || uri == null) {
            return false;
        }
        try {
            InputStream in = new java.io.FileInputStream(cachePath);
            try {
                // "wt": replace an existing file, do not append.
                java.io.OutputStream os = activity.getContentResolver().openOutputStream(uri, "wt");
                if (os == null) {
                    return false;
                }
                try {
                    byte[] buffer = new byte[64 * 1024];
                    int n;
                    while ((n = in.read(buffer)) > 0) {
                        os.write(buffer, 0, n);
                    }
                } finally {
                    os.close();
                }
            } finally {
                in.close();
            }
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, final Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQ_SAVE) {
            synchronized (LOCK) {
                if (resultCode == RESULT_OK && data != null && data.getData() != null && saveCachePath != null) {
                    SAVE_TARGETS.put(saveCachePath, data.getData());
                    finish(saveCachePath);
                } else {
                    finish(null);
                }
            }
            return;
        }
        if (requestCode != REQ_OPEN) {
            return;
        }
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            finish(null);
            return;
        }
        final Uri uri = data.getData();
        // Copy outside the UI thread (large PDFs).
        new Thread(new Runnable() {
            @Override
            public void run() {
                finish(copyToCache(uri));
            }
        }).start();
    }

    private String copyToCache(Uri uri) {
        try {
            String name = "datei";
            Cursor cursor = getContentResolver().query(uri, null, null, null, null);
            if (cursor != null) {
                try {
                    int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                    if (column >= 0 && cursor.moveToFirst()) {
                        name = cursor.getString(column);
                    }
                } finally {
                    cursor.close();
                }
            }
            name = safeName(name);
            File dir = new File(getCacheDir(), "import");
            // A new import replaces old copies, so the cache does not grow.
            File[] old = dir.listFiles();
            if (old != null) {
                for (File f : old) {
                    f.delete();
                }
            }
            dir.mkdirs();
            File out = new File(dir, name);
            InputStream in = getContentResolver().openInputStream(uri);
            if (in == null) {
                return null;
            }
            try {
                FileOutputStream os = new FileOutputStream(out);
                try {
                    byte[] buffer = new byte[64 * 1024];
                    int n;
                    while ((n = in.read(buffer)) > 0) {
                        os.write(buffer, 0, n);
                    }
                } finally {
                    os.close();
                }
            } finally {
                in.close();
            }
            return out.getAbsolutePath();
        } catch (Exception e) {
            return null;
        }
    }
}
