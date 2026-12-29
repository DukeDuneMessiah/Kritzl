package ch.kritzel.rust;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;

/**
 * The system clipboard holds images only as a content:// address. This serves the last copied image from the app
 * cache to the app that pastes it (read only; access is granted by the clipboard itself, not exported).
 */
public class ClipImageProvider extends ContentProvider {
    private static final String DIR = "clipboard";

    /** Called from a Rust background thread: {@code extension} is png, jpg, gif or webp. */
    static boolean copy(Context context, byte[] image, String extension) {
        try {
            File dir = new File(context.getCacheDir(), DIR);
            dir.mkdirs();
            // Only the latest copy is kept, so the cache does not grow.
            File[] old = dir.listFiles();
            if (old != null) {
                for (File file : old) {
                    file.delete();
                }
            }
            // A new name per copy, so that the pasting app does not show a cached earlier image.
            String name = "kritzel-" + System.currentTimeMillis() + "." + extension;
            FileOutputStream out = new FileOutputStream(new File(dir, name));
            try {
                out.write(image);
            } finally {
                out.close();
            }
            Uri uri = new Uri.Builder().scheme("content").authority(context.getPackageName() + ".clip")
                    .appendPath(name).build();
            ClipboardManager manager = (ClipboardManager) context.getSystemService(Context.CLIPBOARD_SERVICE);
            manager.setPrimaryClip(ClipData.newUri(context.getContentResolver(), "Kritzl", uri));
            return true;
        } catch (IOException e) {
            return false;
        } catch (RuntimeException e) {
            return false;
        }
    }

    private File file(Uri uri) {
        String name = uri.getLastPathSegment();
        if (name == null || name.startsWith(".") || name.indexOf('/') >= 0) {
            return null;
        }
        File file = new File(new File(getContext().getCacheDir(), DIR), name);
        return file.isFile() ? file : null;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        String name = String.valueOf(uri.getLastPathSegment());
        if (name.endsWith(".jpg")) {
            return "image/jpeg";
        }
        if (name.endsWith(".gif")) {
            return "image/gif";
        }
        return name.endsWith(".webp") ? "image/webp" : "image/png";
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File file = file(uri);
        if (file == null || !"r".equals(mode)) {
            throw new FileNotFoundException(uri.toString());
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        File file = file(uri);
        String[] columns = projection != null ? projection
                : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor cursor = new MatrixCursor(columns);
        if (file != null) {
            Object[] row = new Object[columns.length];
            for (int i = 0; i < columns.length; i++) {
                if (OpenableColumns.DISPLAY_NAME.equals(columns[i])) {
                    row[i] = file.getName();
                } else if (OpenableColumns.SIZE.equals(columns[i])) {
                    row[i] = file.length();
                }
            }
            cursor.addRow(row);
        }
        return cursor;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        return 0;
    }
}
