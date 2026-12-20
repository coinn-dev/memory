package app.memory.notes;

import android.app.WallpaperManager;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.util.DisplayMetrics;
import android.view.WindowManager;

import androidx.core.content.ContextCompat;

import java.text.DateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;

/**
 * The desk card as the wallpaper, like Memory on the PC: today's page, the month and what's coming up,
 * on the right of the screen. Made for Chromebooks (ChromeOS shows an Android app's wallpaper on the
 * desktop) and works on tablets and phones too. Redrawn when notes or calendars change and at midnight,
 * and only set again when the picture would actually change.
 */
final class Wallpaper {
    private static final String ON = "wallpaper_on";
    private static final String LAST = "wallpaper_last";

    static boolean on(Context c) {
        return WidgetData.prefs(c).getBoolean(ON, false);
    }

    static void set(Context c, boolean on) {
        WidgetData.prefs(c).edit().putBoolean(ON, on).remove(LAST).apply();
        if (on) {
            MemoryWidget.scheduleMidnight(c);
            update(c);
        }
    }

    /** Redraws in the background if the wallpaper is on and something it shows changed. */
    static void update(Context c) {
        if (!on(c)) return;
        final Context app = c.getApplicationContext();
        new Thread(() -> {
            try {
                draw(app);
            } catch (Throwable e) {
                android.util.Log.e("MemoryWallpaper", "failed", e);
            }
        }, "memory-wallpaper").start();
    }

    private static synchronized void draw(Context c) throws Exception {
        DisplayMetrics dm = new DisplayMetrics();
        WindowManager wm = (WindowManager) c.getSystemService(Context.WINDOW_SERVICE);
        wm.getDefaultDisplay().getRealMetrics(dm);
        int W = dm.widthPixels, H = dm.heightPixels;
        WidgetData d = WidgetData.load(c);
        long now = System.currentTimeMillis();
        boolean night = (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;

        List<WidgetData.Entry> next = upcoming(d, now);
        // Only set when the picture changes (setting a wallpaper flashes the screen on some devices).
        StringBuilder sig = new StringBuilder().append(WidgetData.dayStart(now)).append(W).append('x').append(H).append(night).append(d.style).append(d.weekStart);
        for (WidgetData.Entry e : next) sig.append('|').append(e.title).append(e.start).append(e.color);
        for (WidgetData.Entry e : d.entries) sig.append(e.done ? 'x' : '.').append(e.start % 997);
        String key = Integer.toHexString(sig.toString().hashCode()) + d.marks.toString().hashCode();
        SharedPreferences p = WidgetData.prefs(c);
        if (key.equals(p.getString(LAST, ""))) return;

        Bitmap b = render(c, d, next, W, H, now, dm.density);
        WallpaperManager.getInstance(c).setBitmap(b, null, true, WallpaperManager.FLAG_SYSTEM);
        b.recycle();
        p.edit().putString(LAST, key).apply();
    }

    /** Timed things from now on, not done, soonest first. */
    static List<WidgetData.Entry> upcoming(WidgetData d, long now) {
        List<WidgetData.Entry> out = new ArrayList<>();
        long today = WidgetData.dayStart(now);
        for (WidgetData.Entry e : d.entries) {
            if (e.done) continue;
            if (e.allDay ? e.end <= today && e.start < today : Math.max(e.end, e.start) < now) continue;
            if (e.start > WidgetData.addDays(today, 14)) continue;
            out.add(e);
        }
        out.sort((a, x) -> Long.compare(a.start, x.start));
        return out.size() > 8 ? new ArrayList<>(out.subList(0, 8)) : out;
    }

    static Bitmap render(Context c, WidgetData d, List<WidgetData.Entry> next, int W, int H, long now, float density) {
        Bitmap b = Bitmap.createBitmap(W, H, Bitmap.Config.ARGB_8888);
        Canvas cv = new Canvas(b);
        int desk = col(c, R.color.w_paper), sheet = col(c, R.color.w_sheet), ink = col(c, R.color.w_ink), mute = col(c, R.color.w_mute), line = col(c, R.color.w_line);
        cv.drawColor(desk);

        // The card: a column on the right, sized to the screen (and its density).
        float dp = Math.max(1f, Math.min(density, H / 560f));
        float margin = 32 * dp;
        float cw = Math.min(340 * dp, W * (W > H ? 0.3f : 0.84f));
        float dayH = cw * 0.92f, monthH = cw * 0.86f;
        float listRow = 30 * dp, listH = 44 * dp + Math.max(1, next.size()) * listRow;
        float total = dayH + monthH + listH + 2 * 14 * dp;
        float avail = H - 2 * margin - 48 * dp; // ChromeOS shelf at the bottom
        if (total > avail) {
            float k = avail / total;
            cw *= k;
            dayH *= k;
            monthH *= k;
            listRow *= k;
            listH *= k;
            dp *= k;
        }
        float x = W > H ? W - margin - cw : (W - cw) / 2f;
        float y = margin;

        Paint shadow = new Paint(Paint.ANTI_ALIAS_FLAG);
        shadow.setColor(0x22000000);
        float r = 14 * dp;

        Bitmap day = WidgetPage.day(c, Math.round(cw), Math.round(dayH), now, dp, Tradition.known(d.style) ? d.style : "east");
        card(cv, shadow, x, y, cw, dayH, r, dp);
        cv.drawBitmap(day, x, y, null);
        day.recycle();
        y += dayH + 14 * dp;

        Bitmap month = WidgetPage.month(c, d, Math.round(cw), Math.round(monthH), now, dp);
        card(cv, shadow, x, y, cw, monthH, r, dp);
        cv.drawBitmap(month, x, y, null);
        month.recycle();
        y += monthH + 14 * dp;

        // What's coming up
        Paint bg = new Paint(Paint.ANTI_ALIAS_FLAG);
        bg.setColor(sheet);
        cv.drawRoundRect(new RectF(x + 1 * dp, y + 2 * dp, x + cw + 1 * dp, y + listH + 2 * dp), r, r, shadow);
        cv.drawRoundRect(new RectF(x, y, x + cw, y + listH), r, r, bg);
        Paint head = text(mute, 12.5f * dp, Typeface.DEFAULT_BOLD);
        cv.drawText("Coming up", x + 16 * dp, y + 26 * dp, head);
        Paint rule = new Paint();
        rule.setColor(line);
        rule.setStrokeWidth(Math.max(1, dp * 0.7f));
        float ry = y + 36 * dp;
        cv.drawLine(x + 16 * dp, ry, x + cw - 16 * dp, ry, rule);
        float ty = ry + listRow * 0.72f;
        Paint when = text(mute, 12 * dp, Typeface.DEFAULT);
        Paint what = text(ink, 13.5f * dp, Typeface.DEFAULT);
        Paint dot = new Paint(Paint.ANTI_ALIAS_FLAG);
        if (next.isEmpty()) cv.drawText("Nothing planned", x + 16 * dp, ty, when);
        long today = WidgetData.dayStart(now);
        float whenW = 86 * dp;
        for (WidgetData.Entry e : next) {
            dot.setColor(e.color != null ? WidgetData.noteColor(c, e.color) : mute);
            cv.drawCircle(x + 20 * dp, ty - 4.5f * dp, 3.5f * dp, dot);
            cv.drawText(label(e, today), x + 32 * dp, ty, when);
            String t = e.title == null ? "" : e.title;
            float room = cw - 32 * dp - whenW - 16 * dp;
            int n = what.breakText(t, true, room, null);
            if (n < t.length()) t = t.substring(0, Math.max(0, n - 1)) + "…";
            cv.drawText(t, x + 32 * dp + whenW, ty, what);
            ty += listRow;
        }
        return b;
    }

    private static void card(Canvas cv, Paint shadow, float x, float y, float w, float h, float r, float dp) {
        cv.drawRoundRect(new RectF(x + 1 * dp, y + 2 * dp, x + w + 1 * dp, y + h + 2 * dp), r, r, shadow);
    }

    private static String label(WidgetData.Entry e, long today) {
        long day = WidgetData.dayStart(e.start);
        String t = e.allDay ? "" : DateFormat.getTimeInstance(DateFormat.SHORT).format(new Date(e.start)).replace(":00", "");
        if (e.slot != null && !e.allDay) t = e.slot.substring(0, 1).toUpperCase() + e.slot.substring(1);
        if (day <= today) return t.isEmpty() ? "Today" : t;
        if (day == WidgetData.addDays(today, 1)) return t.isEmpty() ? "Tomorrow" : "Tmrw " + t;
        String date = new java.text.SimpleDateFormat("EEE d", java.util.Locale.getDefault()).format(new Date(e.start));
        return t.isEmpty() ? date : date + " " + t;
    }

    private static Paint text(int color, float size, Typeface tf) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        p.setColor(color);
        p.setTextSize(size);
        p.setTypeface(tf);
        return p;
    }

    private static int col(Context c, int id) {
        return ContextCompat.getColor(c, id);
    }
}
