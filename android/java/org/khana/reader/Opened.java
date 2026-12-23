package org.khana.reader;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.OpenableColumns;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * A file from another app: «باز کردن با» (ACTION_VIEW) and «هم‌رسانی» (ACTION_SEND).
 * <p>
 * Off as installed: the manifest's entry for it ({@link #ENTRY}) is switched off there, so the phone does not tell other apps that
 * this one opens files. The reader switches it on in Settings › امنیت; the phone keeps that switch, and «پاک کردن همه» puts it back.
 * <p>
 * Everything another app sends is untrusted. Only a content:// address is taken (the other app lends this one file with it, so
 * no storage permission is needed), never file:// or a web address. Only that address is kept, one at a time and in memory; the
 * file itself, its name too, is read when the page asks for it (Server, /api/opened), and the app lock refuses that until the
 * reader has unlocked. The Mac and Windows apps do the same in src/opened.rs, with the same reply.
 */
final class Opened {
    /** the manifest's entry (an activity-alias of the window) */
    private static final String ENTRY = "org.khana.reader.OpenWith";
    /** as the page's own limit for a document (web/app.js, MAX_UPLOAD_BYTES) */
    private static final long MAX_BYTES = 300L * 1024 * 1024;
    /** the entry's types, each with the ending of its files: for a file whose name does not say what it is */
    private static final String[][] TYPES = {
            {"application/pdf", ".pdf"}, {"application/epub+zip", ".epub"},
            {"application/x-fictionbook+xml", ".fb2"}, {"application/x-fictionbook", ".fb2"}, {"application/fb2", ".fb2"}, {"text/fb2+xml", ".fb2"},
            {"application/vnd.openxmlformats-officedocument.wordprocessingml.document", ".docx"},
            {"application/vnd.openxmlformats-officedocument.presentationml.presentation", ".pptx"},
            {"text/plain", ".txt"}, {"text/markdown", ".md"},
            {"image/png", ".png"}, {"image/jpeg", ".jpg"}, {"image/webp", ".webp"}, {"image/gif", ".gif"}, {"image/bmp", ".bmp"}, {"image/x-ms-bmp", ".bmp"},
    };
    private static final List<String> ENDINGS = Arrays.asList(".pdf", ".epub", ".fb2", ".docx", ".pptx", ".txt", ".text", ".md", ".odt", ".html", ".htm",
            ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp");

    /** something waits for the page: the file at this address, or (null) a thing that is not a file */
    private static boolean waiting;
    private static Uri file;
    private static String type;

    private Opened() {}

    private static ComponentName entry(Context c) {
        return new ComponentName(c.getPackageName(), ENTRY);
    }

    /** Whether the reader has switched the entry on. */
    static boolean on(Context c) {
        return c.getPackageManager().getComponentEnabledSetting(entry(c)) == PackageManager.COMPONENT_ENABLED_STATE_ENABLED;
    }

    static void set(Context c, boolean on) {
        // (off is «as installed», which leaves no trace of the switch having been on)
        c.getPackageManager().setComponentEnabledSetting(entry(c),
                on ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED : PackageManager.COMPONENT_ENABLED_STATE_DEFAULT, PackageManager.DONT_KILL_APP);
        if (!on) clear();
    }

    /** The window was opened with this intent: true when it brought something for the page. A later file takes the place of one that still waits. */
    static synchronized boolean receive(Context c, Intent i) {
        // (from the list of recent apps the same intent comes again: its file was read, or refused, long ago)
        if (i == null || (i.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return false;
        // (the window is open to the launcher, so any app can send it an intent past the entry: that is not taken)
        ComponentName to = i.getComponent();
        if (to == null || !ENTRY.equals(to.getClassName()) || !on(c)) return false;
        boolean view = Intent.ACTION_VIEW.equals(i.getAction());
        if (!view && !Intent.ACTION_SEND.equals(i.getAction())) return false;
        Uri u = null;
        try {
            u = view ? i.getData() : stream(i);
        } catch (RuntimeException e) {
            // (another app's intent can hold anything, also what cannot be unpacked)
        }
        waiting = true;
        file = u != null && "content".equals(u.getScheme()) && u.getAuthority() != null ? u : null;
        type = i.getType();
        return true;
    }

    @SuppressWarnings("deprecation")
    private static Uri stream(Intent i) {
        if (Build.VERSION.SDK_INT >= 34) return i.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        Object o = i.getParcelableExtra(Intent.EXTRA_STREAM);
        return o instanceof Uri ? (Uri) o : null;
    }

    static synchronized void clear() {
        waiting = false;
        file = null;
        type = null;
    }

    /** What waits, for the page and once; null: nothing. */
    static synchronized InputStream take(Context c) {
        if (!waiting) return null;
        InputStream reply = new Reply(c.getApplicationContext(), file, type);
        clear();
        return reply;
    }

    /**
     * One line of JSON, then the file: {"files":[{"name":…}]}, or {"problem":…} and no file («nofile», «read», «size»: the page says
     * it in words). The other app is asked only as the WebView reads this, on a thread of the WebView's own: an app that answers slowly, or never,
     * holds up nothing but this one file.
     */
    private static final class Reply extends InputStream {
        private final Context ctx;
        private final Uri uri;
        private final String type;
        private InputStream line, data;
        private long left = MAX_BYTES;

        Reply(Context ctx, Uri uri, String type) {
            this.ctx = ctx;
            this.uri = uri;
            this.type = type;
        }

        @Override
        public int read() throws IOException {
            byte[] one = new byte[1];
            return read(one, 0, 1) < 1 ? -1 : one[0] & 0xFF;
        }

        @Override
        public int read(byte[] b, int off, int len) throws IOException {
            if (len == 0) return 0;
            try {
                if (line == null) line = new ByteArrayInputStream(Native.utf8(open().toString() + "\n"));
                int n = line.read(b, off, len);
                if (n > 0 || data == null) return n;
                n = data.read(b, off, len);
                left -= Math.max(0, n);
                if (left < 0) throw new IOException();
                return n;
            } catch (IOException | RuntimeException | JSONException e) {
                // (the WebView writes this to the phone's log: nothing in it about the file, its name or where it came from)
                throw new IOException("the file could not be read");
            }
        }

        @Override
        public void close() throws IOException {
            if (data != null) data.close();
        }

        private JSONObject open() throws JSONException {
            if (uri == null) return new JSONObject().put("problem", "nofile");
            String name = null, kind = type;
            long size = -1;
            try (Cursor c = ctx.getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    int n = c.getColumnIndex(OpenableColumns.DISPLAY_NAME), s = c.getColumnIndex(OpenableColumns.SIZE);
                    if (n >= 0 && !c.isNull(n)) name = c.getString(n);
                    if (s >= 0 && !c.isNull(s)) size = c.getLong(s);
                }
            } catch (RuntimeException e) {
                // (an app that does not tell the name: the file may still open)
            }
            if (size > MAX_BYTES) return new JSONObject().put("problem", "size");
            try {
                if (ending(kind) == null) kind = ctx.getContentResolver().getType(uri);
                data = ctx.getContentResolver().openInputStream(uri);
            } catch (IOException | RuntimeException e) {
                // (gone, or no longer lent to this app)
            }
            if (data == null) return new JSONObject().put("problem", "read");
            return new JSONObject().put("files", new JSONArray().put(new JSONObject().put("name", clean(name, ending(kind)))));
        }
    }

    private static String ending(String type) {
        for (String[] t : TYPES) if (t[0].equalsIgnoreCase(type)) return t[1];
        return null;
    }

    /** A name to show and to tell the kind of file by: no folder, no control or direction-changing characters, not endless; with the
     *  ending of its type when it has none that says what it is. */
    private static String clean(String name, String ending) {
        String n = name == null ? "" : name;
        n = n.substring(Math.max(n.lastIndexOf('/'), n.lastIndexOf('\\')) + 1)
                .replaceAll("[\\u0000-\\u001F\\u007F-\\u009F\\u2028-\\u202E\\u2066-\\u2069]", "").trim();
        if (n.length() > 200) n = n.substring(n.length() - 200);
        if (n.isEmpty()) n = "فایل";
        int dot = n.lastIndexOf('.');
        boolean told = dot > 0 && ENDINGS.contains(n.substring(dot).toLowerCase(Locale.ROOT));
        return told || ending == null ? n : n + ending;
    }
}
