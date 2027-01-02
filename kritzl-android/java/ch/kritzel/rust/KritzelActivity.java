package ch.kritzel.rust;

import android.app.NativeActivity;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.view.Choreographer;
import android.view.Display;
import android.view.InputDevice;
import android.view.KeyEvent;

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
    private static volatile KritzelActivity instance;
    private static boolean done;
    private static String result;

    /** Request of the home screen widget: notebook ID or "NEW"; Rust takes it once ({@link #takeOpenRequest}). */
    private static String openRequest;

    /**
     * Display-vsync pacing: at most one frame per display frame, drawn late in the interval so it
     * carries the newest pen samples while still reaching the next vsync. The Choreographer chain
     * runs only while a frame is requested and stops after two idle vsyncs, so a resting tablet does
     * not wake the Java main thread every refresh; requestFrame() restarts it immediately.
     */
    private static final Object FRAME_LOCK = new Object();
    private static final Handler MAIN_HANDLER = new Handler(Looper.getMainLooper());
    /** Deadline margin before a vsync for SurfaceFlinger composition plus scheduling jitter. */
    private static final long PACE_DEADLINE_NANOS = 5_500_000L;
    /** Render budget (wake + UI + submit + present) before the first measured frame. */
    private static final long PACE_DEFAULT_RENDER_NANOS = 3_500_000L;
    /** Consecutive Choreographer callbacks without a request before the chain goes quiet. */
    private static final int IDLE_CALLBACK_LIMIT = 2;
    /** Handler wake-up lateness added to the lead is capped against one-off stalls. */
    private static final long MAX_GRANT_LATENESS_NANOS = 5_000_000L;
    private static long lastVsyncNanos;
    private static long lastCallbackNanos;
    private static long intervalNanos = 16_666_667L;
    private static long candidateIntervalNanos;
    private static int candidateIntervalCount;
    private static long lastSlotNanos;
    private static long grantTargetNanos;
    private static long grantLatenessNanos;
    private static boolean frameRequested;
    private static boolean grantPosted;
    private static boolean frameLoopRunning;
    private static boolean callbackPosted;
    private static int idleCallbacks;

    private static final Runnable GRANT_FRAME = new Runnable() {
        @Override
        public void run() {
            final long grantNanos;
            synchronized (FRAME_LOCK) {
                if (!grantPosted) {
                    return;
                }
                grantPosted = false;
                frameRequested = false;
                grantNanos = System.nanoTime();
                final long target = grantTargetNanos;
                grantTargetNanos = 0;
                if (target != 0) {
                    // Measure how late Handler actually released us relative to the target; adding this
                    // observed lateness to the lead aligns the effective grant without busy waiting.
                    long lateness = grantNanos - target;
                    if (lateness < 0) {
                        lateness = 0;
                    }
                    if (lateness > MAX_GRANT_LATENESS_NANOS) {
                        lateness = MAX_GRANT_LATENESS_NANOS;
                    }
                    grantLatenessNanos = (grantLatenessNanos * 3 + lateness) / 4;
                }
            }
            nativeOnFrameGranted(grantNanos);
        }
    };

    /** Posts the next Choreographer callback from the Java main thread. */
    private static final Runnable POST_FRAME_CALLBACK = new Runnable() {
        @Override
        public void run() {
            final boolean post;
            synchronized (FRAME_LOCK) {
                post = frameLoopRunning && callbackPosted;
            }
            if (post) {
                Choreographer.getInstance().postFrameCallback(FRAME_CALLBACK);
            }
        }
    };

    private static final Choreographer.FrameCallback FRAME_CALLBACK = new Choreographer.FrameCallback() {
        @Override
        public void doFrame(long frameTimeNanos) {
            final boolean keepRunning;
            synchronized (FRAME_LOCK) {
                if (!frameLoopRunning) {
                    callbackPosted = false;
                    return;
                }
                long now = System.nanoTime();
                if (lastVsyncNanos != 0) {
                    updateIntervalLocked(frameTimeNanos - lastVsyncNanos);
                }
                lastVsyncNanos = frameTimeNanos;
                lastCallbackNanos = now;
                if (frameRequested || grantPosted) {
                    idleCallbacks = 0;
                    scheduleGrantLocked(now);
                    keepRunning = true;
                } else {
                    idleCallbacks++;
                    keepRunning = idleCallbacks < IDLE_CALLBACK_LIMIT;
                    if (!keepRunning) {
                        callbackPosted = false;
                    }
                }
            }
            if (keepRunning) {
                POST_FRAME_CALLBACK.run();
            }
        }
    };

    private static void startFrameLoop() {
        synchronized (FRAME_LOCK) {
            if (frameLoopRunning) {
                return;
            }
            frameLoopRunning = true;
            callbackPosted = true;
            idleCallbacks = 0;
            lastVsyncNanos = 0;
            lastCallbackNanos = 0;
            lastSlotNanos = 0;
            grantTargetNanos = 0;
            candidateIntervalNanos = 0;
            candidateIntervalCount = 0;
            grantPosted = false;
            frameRequested = false;
        }
        updateRefreshInterval();
        POST_FRAME_CALLBACK.run();
    }

    /** Keeps the vsync interval stable when a single callback is skipped, but follows a new refresh rate. */
    private static void updateIntervalLocked(long delta) {
        if (delta <= 4_000_000L || delta >= 50_000_000L) {
            return;
        }
        if (delta >= intervalNanos * 3 / 4 && delta <= intervalNanos * 5 / 4) {
            intervalNanos = (intervalNanos * 3 + delta) / 4;
            candidateIntervalNanos = 0;
            candidateIntervalCount = 0;
        } else if (candidateIntervalCount > 0
                && delta >= candidateIntervalNanos * 3 / 4
                && delta <= candidateIntervalNanos * 5 / 4) {
            candidateIntervalCount++;
            if (candidateIntervalCount >= 3) {
                intervalNanos = delta;
                candidateIntervalNanos = 0;
                candidateIntervalCount = 0;
            }
        } else {
            candidateIntervalNanos = delta;
            candidateIntervalCount = 1;
        }
    }

    private static void updateRefreshInterval() {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return;
        }
        try {
            Display.Mode mode = activity.getWindowManager().getDefaultDisplay().getMode();
            float rate = mode.getRefreshRate();
            if (rate >= 30.0f && rate <= 240.0f) {
                intervalNanos = (long) (1_000_000_000.0 / rate);
            }
        } catch (RuntimeException ignored) {
        }
    }

    private static void stopFrameLoop() {
        synchronized (FRAME_LOCK) {
            frameLoopRunning = false;
            callbackPosted = false;
            idleCallbacks = 0;
            grantPosted = false;
            frameRequested = false;
            lastVsyncNanos = 0;
            lastCallbackNanos = 0;
            lastSlotNanos = 0;
            grantTargetNanos = 0;
            grantLatenessNanos = 0;
        }
        MAIN_HANDLER.removeCallbacks(GRANT_FRAME);
        MAIN_HANDLER.removeCallbacks(POST_FRAME_CALLBACK);
        Choreographer.getInstance().removeFrameCallback(FRAME_CALLBACK);
    }

    /** A redraw request is pending: arrange one frame at the latest safe point before a vsync. */
    private static void scheduleGrantLocked(long now) {
        if (grantPosted || !frameRequested || lastVsyncNanos == 0) {
            return;
        }
        long render = nativeRenderCostNanos();
        if (render <= 0 || render > 40_000_000L) {
            render = PACE_DEFAULT_RENDER_NANOS;
        }
        long lead = render + PACE_DEADLINE_NANOS + grantLatenessNanos;
        // On high refresh rates the interval can be shorter than lead; allow the next slot anyway
        // (target then lies in the past and the frame is granted immediately).
        long minLead = Math.min(lead, intervalNanos * 3 / 4);
        long slot = Math.max(lastVsyncNanos + intervalNanos, lastSlotNanos + intervalNanos);
        if (slot - now < minLead) {
            long missing = now + minLead - slot;
            slot += ((missing + intervalNanos - 1) / intervalNanos) * intervalNanos;
        }
        long target = slot - lead;
        long delay = target - now;
        grantPosted = true;
        lastSlotNanos = slot;
        if (delay <= 0) {
            grantTargetNanos = 0;
            MAIN_HANDLER.post(GRANT_FRAME);
        } else {
            // Handler has millisecond resolution: rounding down avoids firing after the target.
            long delayMs = delay / 1_000_000L;
            if (delayMs <= 0) {
                grantTargetNanos = 0;
                MAIN_HANDLER.post(GRANT_FRAME);
            } else {
                grantTargetNanos = target;
                MAIN_HANDLER.postDelayed(GRANT_FRAME, delayMs);
            }
        }
    }

    /** Opt-in benchmark log (adb shell settings put global kritzl_frame_log 1 before app start). */
    public static boolean frameLogEnabled() {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return false;
        }
        try {
            return Settings.Global.getInt(
                    activity.getContentResolver(), "kritzl_frame_log", 0) != 0;
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    /** Called from Rust: draw one frame at the next available display vsync. */
    public static void requestFrame() {
        if (instance == null) {
            return;
        }
        boolean startCallback = false;
        boolean grantNow = false;
        synchronized (FRAME_LOCK) {
            if (frameRequested || !frameLoopRunning) {
                return;
            }
            frameRequested = true;
            idleCallbacks = 0;
            long now = System.nanoTime();
            if (!callbackPosted) {
                // The idle chain stopped after two callbacks without a request. Restart it, and use the
                // still-fresh vsync phase if we have one; otherwise wake the frame immediately instead
                // of waiting for the next callback and an additional pacing lead.
                callbackPosted = true;
                startCallback = true;
                if (lastVsyncNanos != 0
                        && lastCallbackNanos != 0
                        && now - lastCallbackNanos <= intervalNanos * 2) {
                    scheduleGrantLocked(now);
                } else {
                    lastVsyncNanos = 0;
                    lastSlotNanos = 0;
                    grantPosted = true;
                    grantTargetNanos = 0;
                    grantNow = true;
                }
            } else {
                scheduleGrantLocked(now);
            }
        }
        if (grantNow) {
            MAIN_HANDLER.post(GRANT_FRAME);
        }
        if (startCallback) {
            MAIN_HANDLER.post(POST_FRAME_CALLBACK);
        }
    }

    private static native void nativeOnFrameGranted(long grantNanos);

    private static native long nativeRenderCostNanos();

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        // Before super: the native thread may already read the opt-in log flag or request frames.
        instance = this;
        rememberRequest(getIntent());
        super.onCreate(savedInstanceState);
        updateRefreshInterval();
        configureLowLatencyWindow();
        watchKeyboard();
    }

    /** Height in pixels that the on-screen keyboard covers at the bottom of the window; read by Rust. */
    private static volatile int keyboardHeight;

    /** Called from Rust (UI thread) while a text field has the focus. */
    public static int keyboardHeight() {
        return keyboardHeight;
    }

    private void watchKeyboard() {
        final android.view.View decor = getWindow().getDecorView();
        keyboardHeight = 0;
        if (Build.VERSION.SDK_INT >= 30) {
            decor.setOnApplyWindowInsetsListener(new android.view.View.OnApplyWindowInsetsListener() {
                @Override
                public android.view.WindowInsets onApplyWindowInsets(android.view.View view,
                        android.view.WindowInsets insets) {
                    int ime = android.view.WindowInsets.Type.ime();
                    keyboardHeight = insets.isVisible(ime) ? insets.getInsets(ime).bottom : 0;
                    return view.onApplyWindowInsets(insets);
                }
            });
            return;
        }
        // Before Android 11 there are no keyboard insets: compare the window with its visible part.
        decor.getViewTreeObserver().addOnGlobalLayoutListener(
                new android.view.ViewTreeObserver.OnGlobalLayoutListener() {
            @Override
            public void onGlobalLayout() {
                android.graphics.Rect visible = new android.graphics.Rect();
                decor.getWindowVisibleDisplayFrame(visible);
                int[] at = new int[2];
                decor.getLocationOnScreen(at);
                int hidden = at[1] + decor.getHeight() - visible.bottom;
                // Less than that is the navigation bar.
                keyboardHeight = hidden > decor.getHeight() / 6 ? hidden : 0;
            }
        });
    }

    /**
     * Pen latency on the tablet: on Android 11+ ask for unbuffered pointer dispatch so stylus samples
     * reach the native loop without waiting for a frame callback. Posted so the decor view is attached
     * when the flag is set.
     */
    private void configureLowLatencyWindow() {
        getWindow().getDecorView().post(new Runnable() {
            @Override
            public void run() {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    try {
                        getWindow().getDecorView()
                                .requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_POINTER);
                    } catch (RuntimeException ignored) {
                    }
                }
            }
        });
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        rememberRequest(intent);
    }

    @Override
    protected void onResume() {
        super.onResume();
        startFrameLoop();
    }

    @Override
    protected void onPause() {
        stopFrameLoop();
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

    private static final int REQ_FOLDER = 4714;
    private static final int REQ_ACCESS = 4715;

    /**
     * Kritzl reads and writes its folder as ordinary files, so a folder outside the app's own needs access to the
     * device storage: "All files access" from Android 11, the storage permission before.
     */
    private static boolean folderAccess(KritzelActivity activity) {
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            return android.os.Environment.isExternalStorageManager();
        }
        return activity.checkSelfPermission("android.permission.WRITE_EXTERNAL_STORAGE")
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }

    private static void askFolderAccess(KritzelActivity activity) {
        if (android.os.Build.VERSION.SDK_INT < 30) {
            activity.requestPermissions(new String[] {"android.permission.READ_EXTERNAL_STORAGE",
                    "android.permission.WRITE_EXTERNAL_STORAGE"}, REQ_ACCESS);
            return;
        }
        try {
            activity.startActivityForResult(
                    new Intent("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION",
                            Uri.parse("package:" + activity.getPackageName())), REQ_ACCESS);
        } catch (android.content.ActivityNotFoundException e) {
            // Some devices only have the list of all apps.
            activity.startActivityForResult(
                    new Intent("android.settings.MANAGE_ALL_FILES_ACCESS_PERMISSION"), REQ_ACCESS);
        }
    }

    private static void openFolderPicker(KritzelActivity activity) {
        try {
            activity.startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), REQ_FOLDER);
        } catch (Exception e) {
            finish(null);
        }
    }

    /** After the question for access: on to the picker, or "!" for "not allowed". */
    private static void afterAccess(KritzelActivity activity) {
        if (folderAccess(activity)) {
            openFolderPicker(activity);
        } else {
            finish("!");
        }
    }

    /** A short system message; also visible above the system's own pages. */
    private static void note(KritzelActivity activity, String text) {
        android.widget.Toast.makeText(activity, text, android.widget.Toast.LENGTH_LONG).show();
    }

    /** Called from a Rust background thread. */
    public static void showNote(final String text) {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                note(activity, text);
            }
        });
    }

    /**
     * Opens the system folder picker, before it (once) the system page for file access with {@code hint} as the
     * explanation. Returns three lines (provider, folder id, path of the shared storage; Rust turns them into a
     * path, see dialoge.rs), "!" when access was refused, or null on cancel.
     */
    public static String pickFolder(final String hint) {
        final KritzelActivity activity = instance;
        if (activity == null) {
            return null;
        }
        synchronized (LOCK) {
            done = false;
            result = null;
        }
        activity.runOnUiThread(new Runnable() {
            @Override
            public void run() {
                try {
                    if (folderAccess(activity)) {
                        openFolderPicker(activity);
                    } else {
                        note(activity, hint);
                        askFolderAccess(activity);
                    }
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

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(requestCode, permissions, results);
        if (requestCode == REQ_ACCESS) {
            afterAccess(this);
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
        if (requestCode == REQ_ACCESS) {
            // The settings page reports no result of its own; what counts is the access now.
            afterAccess(this);
            return;
        }
        if (requestCode == REQ_FOLDER) {
            Uri tree = resultCode == RESULT_OK && data != null ? data.getData() : null;
            String folder = null;
            if (tree != null) {
                try {
                    folder = tree.getAuthority() + "\n"
                            + android.provider.DocumentsContract.getTreeDocumentId(tree) + "\n"
                            + android.os.Environment.getExternalStorageDirectory().getAbsolutePath();
                } catch (RuntimeException ignored) {
                }
            }
            finish(folder);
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
