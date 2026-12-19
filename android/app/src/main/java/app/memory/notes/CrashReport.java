package app.memory.notes;

import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.os.SystemClock;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.io.FileOutputStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * The last crash, kept in the app's private files so Memory can show it on the next start.
 * Only what went wrong in the code: no notes, no settings, no account details.
 */
final class CrashReport {
    private static final String FILE = "last-crash.txt";
    private static final String SEEN = "last-crash.seen";

    static File file(Context c) {
        return new File(c.getFilesDir(), FILE);
    }

    static void save(Context c, Thread t, Throwable e) {
        StringWriter sw = new StringWriter();
        PrintWriter pw = new PrintWriter(sw);
        pw.println("Thread: " + (t == null ? "?" : t.getName()));
        pw.println();
        e.printStackTrace(pw);
        pw.flush();
        write(c, "Memory crash report", sw.toString(), crumbs(c, "crumbs"));
    }

    /** A report without a Java exception (the page engine stopped, or Android ended the app). */
    static void saveNote(Context c, String title, String body, String steps) {
        write(c, title, body, steps);
    }

    private static void write(Context c, String title, String body, String steps) {
        StringBuilder b = new StringBuilder();
        b.append(title).append('\n');
        b.append("When: ").append(new SimpleDateFormat("yyyy-MM-dd HH:mm:ss Z", Locale.ROOT).format(new Date())).append('\n');
        try {
            PackageInfo p = c.getPackageManager().getPackageInfo(c.getPackageName(), 0);
            b.append("App: ").append(p.versionName).append(" (").append(Build.VERSION.SDK_INT >= 28 ? p.getLongVersionCode() : p.versionCode).append(")\n");
        } catch (Throwable ignored) {
        }
        b.append("Android: ").append(Build.VERSION.RELEASE).append(" (API ").append(Build.VERSION.SDK_INT).append(")\n");
        b.append("Device: ").append(Build.MANUFACTURER).append(' ').append(Build.MODEL).append('\n');
        try {
            b.append("WebView: ").append(android.webkit.WebView.getCurrentWebViewPackage() == null ? "?" : android.webkit.WebView.getCurrentWebViewPackage().versionName).append('\n');
        } catch (Throwable ignored) {
        }
        b.append('\n').append(body).append('\n');
        if (steps != null && !steps.isEmpty()) b.append("\nLast steps:\n").append(steps);
        try (FileOutputStream out = new FileOutputStream(file(c))) {
            out.write(b.toString().getBytes(StandardCharsets.UTF_8));
            out.getFD().sync();
        } catch (Throwable ignored) {
        }
        new File(c.getFilesDir(), SEEN).delete();
    }

    /* ---------- steps: what the app was doing, kept even if it dies ---------- */

    private static SharedPreferences diag(Context c) {
        return c.getSharedPreferences("memory_diag", Context.MODE_PRIVATE);
    }

    private static String crumbs(Context c, String key) {
        try {
            return diag(c).getString(key, "");
        } catch (Throwable e) {
            return "";
        }
    }

    static String crumbsNow(Context c) {
        return crumbs(c, "crumbs");
    }

    /** A step in starting up (or a JS error). Written straight to disk. */
    static synchronized void mark(Context c, String step) {
        try {
            SharedPreferences p = diag(c);
            String all = p.getString("crumbs", "") + "+" + (SystemClock.elapsedRealtime() - p.getLong("bootAt", 0)) + "ms " + step + "\n";
            String[] lines = all.split("\n");
            if (lines.length > 40) {
                StringBuilder b = new StringBuilder();
                for (int i = lines.length - 40; i < lines.length; i++) b.append(lines[i]).append('\n');
                all = b.toString();
            }
            p.edit().putString("crumbs", all).commit();
        } catch (Throwable ignored) {
        }
    }

    /** The app's screen is starting: keep the last run's steps, count starts that never got going. */
    static synchronized void boot(Context c) {
        try {
            SharedPreferences p = diag(c);
            p.edit()
                .putString("lastCrumbs", p.getString("crumbs", ""))
                .putString("crumbs", "")
                .putLong("bootAt", SystemClock.elapsedRealtime())
                .putInt("boots", p.getInt("boots", 0) + 1)
                .commit();
        } catch (Throwable ignored) {
        }
    }

    /** The app has been running fine for a while. */
    static void ready(Context c) {
        try {
            diag(c).edit().putInt("boots", 0).commit();
        } catch (Throwable ignored) {
        }
    }

    /** The last two starts died before getting going: start without sync, calendars and the widget. */
    static boolean safeMode(Context c) {
        try {
            return diag(c).getInt("boots", 0) >= 3;
        } catch (Throwable e) {
            return false;
        }
    }

    /* ---------- how the last run ended, from Android itself (Android 11+) ---------- */

    static void checkExit(Context c) {
        if (Build.VERSION.SDK_INT < 30) return;
        try {
            ActivityManager am = (ActivityManager) c.getSystemService(Context.ACTIVITY_SERVICE);
            List<ApplicationExitInfo> list = am.getHistoricalProcessExitReasons(c.getPackageName(), 0, 5);
            if (list == null || list.isEmpty()) return;
            SharedPreferences p = diag(c);
            long seen = p.getLong("exitSeen", 0);
            ApplicationExitInfo hit = null;
            long newest = seen;
            for (ApplicationExitInfo x : list) {
                newest = Math.max(newest, x.getTimestamp());
                int r = x.getReason();
                boolean bad = r == ApplicationExitInfo.REASON_CRASH || r == ApplicationExitInfo.REASON_CRASH_NATIVE || r == ApplicationExitInfo.REASON_ANR
                    || r == ApplicationExitInfo.REASON_LOW_MEMORY || r == ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE || r == ApplicationExitInfo.REASON_INITIALIZATION_FAILURE;
                if (bad && x.getTimestamp() > seen && (hit == null || x.getTimestamp() > hit.getTimestamp())) hit = x;
            }
            p.edit().putLong("exitSeen", newest).commit();
            if (hit == null) return;
            // Our own handler already wrote this one (a Java crash): keep that, it has the stack.
            if (file(c).exists() && file(c).lastModified() > hit.getTimestamp() - 5000) return;
            StringBuilder b = new StringBuilder();
            b.append("How Android says the last run ended: ").append(reason(hit.getReason())).append('\n');
            b.append("Process: ").append(hit.getProcessName()).append("  status=").append(hit.getStatus()).append("  importance=").append(hit.getImportance()).append('\n');
            b.append("Memory used: ").append(hit.getPss() / 1024).append(" MB (pss), ").append(hit.getRss() / 1024).append(" MB (rss)\n");
            if (hit.getDescription() != null) b.append("Description: ").append(hit.getDescription()).append('\n');
            String trace = trace(hit);
            if (!trace.isEmpty()) b.append("\nDetails:\n").append(trace);
            write(c, "Memory stopped (reported by Android)", b.toString(), crumbs(c, "lastCrumbs"));
        } catch (Throwable ignored) {
        }
    }

    private static String reason(int r) {
        switch (r) {
            case ApplicationExitInfo.REASON_CRASH: return "app crash (Java)";
            case ApplicationExitInfo.REASON_CRASH_NATIVE: return "native crash";
            case ApplicationExitInfo.REASON_ANR: return "not responding (ANR)";
            case ApplicationExitInfo.REASON_LOW_MEMORY: return "phone ran out of memory";
            case ApplicationExitInfo.REASON_EXCESSIVE_RESOURCE_USAGE: return "used too many resources";
            case ApplicationExitInfo.REASON_INITIALIZATION_FAILURE: return "failed to start";
            default: return "reason " + r;
        }
    }

    /** The readable lines from Android's crash record (native crashes and ANRs only). */
    private static String trace(ApplicationExitInfo x) {
        try (InputStream in = x.getTraceInputStream()) {
            if (in == null) return "";
            ByteArrayOutputStream bo = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            int n;
            while ((n = in.read(buf)) > 0 && bo.size() < 4_000_000) bo.write(buf, 0, n);
            byte[] all = bo.toByteArray();
            List<String> out = new ArrayList<>();
            StringBuilder cur = new StringBuilder();
            for (byte by : all) {
                if (by >= 0x20 && by < 0x7f) cur.append((char) by);
                else {
                    if (cur.length() >= 6) out.add(cur.toString());
                    cur.setLength(0);
                }
                if (out.size() >= 160) break;
            }
            StringBuilder b = new StringBuilder();
            for (String line : out) b.append(line).append('\n');
            return b.toString();
        } catch (Throwable e) {
            return "";
        }
    }

    static String read(Context c) {
        try {
            return new String(Files.readAllBytes(file(c).toPath()), StandardCharsets.UTF_8);
        } catch (Throwable e) {
            return null;
        }
    }

    /** A report the person hasn't been shown yet. */
    static boolean unseen(Context c) {
        return file(c).exists() && !new File(c.getFilesDir(), SEEN).exists();
    }

    static void markSeen(Context c) {
        try {
            new File(c.getFilesDir(), SEEN).createNewFile();
        } catch (Throwable ignored) {
        }
    }
}
