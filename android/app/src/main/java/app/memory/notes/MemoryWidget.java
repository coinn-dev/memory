package app.memory.notes;

import android.app.AlarmManager;
import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.widget.RemoteViews;

import androidx.core.content.ContextCompat;

import org.json.JSONArray;

import java.text.SimpleDateFormat;
import java.util.Calendar;
import java.util.Locale;

/**
 * Home-screen to-do widget: today's date on a vermilion band, a small month with coloured dots, and a
 * scrolling list of today and the next days (tick items off in place) plus spare notes.
 * Every tap opens Memory itself, never another app.
 */
public class MemoryWidget extends AppWidgetProvider {

    static final String[] JP_MONTH = {"一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"};
    static final String[] JP_DOW = {"日", "月", "火", "水", "木", "金", "土"}; // Calendar.SUNDAY = 1

    @Override
    public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        renderAll(c, m, ids);
        try {
            m.notifyAppWidgetViewDataChanged(ids, R.id.list);
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "notify failed", e);
        }
        scheduleMidnight(c);
    }

    @Override
    public void onAppWidgetOptionsChanged(Context c, AppWidgetManager m, int id, Bundle opts) {
        renderAll(c, m, new int[] {id});
    }

    @Override
    public void onEnabled(Context c) {
        scheduleMidnight(c); // guarded
    }

    static void renderAll(Context c, AppWidgetManager m, int[] ids) {
        WidgetData d = WidgetData.load(c);
        for (int id : ids) {
            try {
                m.updateAppWidget(id, render(c, m, id, d));
            } catch (Throwable e) {
                android.util.Log.e("MemoryWidget", "render failed", e);
                try {
                    m.updateAppWidget(id, render(c, m, id, d, false)); // without the month picture
                } catch (Throwable ignored) {
                }
            }
        }
    }

    static final String ACTION_MODE = "app.memory.notes.WIDGET_MODE";

    /** Month view on for this widget? */
    static boolean month(Context c, int id) {
        return WidgetData.prefs(c).getBoolean("month_" + id, false);
    }

    static PendingIntent mode(Context c, int id, boolean month) {
        Intent i = new Intent(c, MemoryWidget.class).setAction(ACTION_MODE).putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id).putExtra("month", month);
        return PendingIntent.getBroadcast(c, 1000 + id * 2 + (month ? 1 : 0), i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    static CharSequence tab(String jp, String en, boolean on, int ink, int mute, int red) {
        android.text.SpannableString s = new android.text.SpannableString(jp + " " + en);
        s.setSpan(new android.text.style.ForegroundColorSpan(on ? red : mute), 0, jp.length(), 0);
        s.setSpan(new android.text.style.ForegroundColorSpan(on ? ink : mute), jp.length(), s.length(), 0);
        if (on) s.setSpan(new android.text.style.UnderlineSpan(), 0, s.length(), 0);
        return s;
    }

    @Override
    public void onReceive(Context c, Intent intent) {
        if (ACTION_MODE.equals(intent.getAction())) {
            try {
                int id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, -1);
                boolean month = intent.getBooleanExtra("month", false);
                WidgetData.prefs(c).edit().putBoolean("month_" + id, month).apply();
                // Only flip the page (the home screen animates it) and the tabs; the pages are already drawn.
                AppWidgetManager m = AppWidgetManager.getInstance(c);
                RemoteViews v = new RemoteViews(c.getPackageName(), layoutFor(m, id));
                int ink = ContextCompat.getColor(c, R.color.w_ink), mute = ContextCompat.getColor(c, R.color.w_mute), red = ContextCompat.getColor(c, R.color.w_red);
                v.setTextViewText(R.id.tab_day, tab("日", "Day", !month, ink, mute, red));
                v.setTextViewText(R.id.tab_month, tab("月", "Month", month, ink, mute, red));
                v.setDisplayedChild(R.id.flipper, month ? 1 : 0);
                m.partiallyUpdateAppWidget(id, v);
            } catch (Throwable e) {
                android.util.Log.e("MemoryWidget", "mode failed", e);
            }
            return;
        }
        if (ACTION_NEW_DAY.equals(intent.getAction())) {
            newDay(c);
            return;
        }
        super.onReceive(c, intent);
    }

    static final String ACTION_NEW_DAY = "app.memory.notes.WIDGET_NEW_DAY";

    static int layoutFor(AppWidgetManager m, int id) {
        Bundle o = m.getAppWidgetOptions(id);
        if (o == null) o = new Bundle();
        int w = Math.max(o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250), 110);
        int h = Math.max(o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 180), 110);
        boolean wide = w >= 300 && h < 260 && w > h * 1.25f;
        return wide ? R.layout.widget_wide : R.layout.widget_tall;
    }

    /** Just after midnight: yesterday's page sits on top, then tears away to show today. */
    private void newDay(Context c) {
        Wallpaper.update(c);
        final PendingResult done = goAsync();
        try {
            AppWidgetManager m = AppWidgetManager.getInstance(c);
            int[] ids = m.getAppWidgetIds(new ComponentName(c, MemoryWidget.class));
            WidgetData d = WidgetData.load(c);
            for (int id : ids) {
                try {
                    m.updateAppWidget(id, render(c, m, id, d, true, true));
                } catch (Throwable e) {
                    android.util.Log.e("MemoryWidget", "new day failed", e);
                }
            }
            m.notifyAppWidgetViewDataChanged(ids, R.id.list);
            new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(() -> {
                try {
                    for (int id : ids) {
                        if (month(c, id)) continue;
                        RemoteViews v = new RemoteViews(c.getPackageName(), layoutFor(m, id));
                        v.setDisplayedChild(R.id.flipper, 0); // yesterday lifts away
                        m.partiallyUpdateAppWidget(id, v);
                    }
                } catch (Throwable ignored) {
                }
                scheduleMidnight(c);
                done.finish();
            }, 900);
        } catch (Throwable e) {
            scheduleMidnight(c);
            done.finish();
        }
    }

    static int mutable() {
        return Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
    }

    /** Opens Memory at a memory:// link. */
    static PendingIntent open(Context c, String link, int req) {
        Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(link), c, MainActivity.class);
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(c, req, i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    static RemoteViews render(Context c, AppWidgetManager m, int id, WidgetData d) {
        return render(c, m, id, d, true);
    }

    static RemoteViews render(Context c, AppWidgetManager m, int id, WidgetData d, boolean allowMonth) {
        return render(c, m, id, d, allowMonth, false);
    }

    /** `newDay`: show yesterday's page on top, ready to tear away (see ACTION_NEW_DAY). */
    static RemoteViews render(Context c, AppWidgetManager m, int id, WidgetData d, boolean allowMonth, boolean newDay) {
        Bundle o = m.getAppWidgetOptions(id);
        if (o == null) o = new Bundle();
        int w = Math.max(o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH, 250), 110);
        int h = Math.max(o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT, 180), 110);
        boolean wide = w >= 300 && h < 260 && w > h * 1.25f;
        RemoteViews v = new RemoteViews(c.getPackageName(), wide ? R.layout.widget_wide : R.layout.widget_tall);
        long now = System.currentTimeMillis();
        boolean monthMode = month(c, id);

        // Day / Month tabs, like the desk card on the PC
        int ink = ContextCompat.getColor(c, R.color.w_ink), mute = ContextCompat.getColor(c, R.color.w_mute), red = ContextCompat.getColor(c, R.color.w_red);
        v.setTextViewText(R.id.tab_day, tab("日", "Day", !monthMode, ink, mute, red));
        v.setTextViewText(R.id.tab_month, tab("月", "Month", monthMode, ink, mute, red));
        v.setOnClickPendingIntent(R.id.tab_day, mode(c, id, false));
        v.setOnClickPendingIntent(R.id.tab_month, mode(c, id, true));
        v.setOnClickPendingIntent(R.id.btn_add, open(c, "memory://add?day=" + WidgetData.ymd(now), 2));
        v.setOnClickPendingIntent(R.id.btn_mic, open(c, "memory://ramble", 3));

        // the calendar page
        float dens = c.getResources().getDisplayMetrics().density;
        boolean listToo = wide || h >= 250;
        float pw = (wide ? w * 0.49f : w) - 16, ph;
        if (wide || !listToo) ph = h - 40 - 6;
        else ph = Math.min(h * 0.58f, pw * 1.0f); // Day and Month share one size so they can flip
        int W = Math.round(pw * dens), H = Math.round(ph * dens);
        float cap = (float) Math.sqrt(800_000.0 / Math.max(1, (long) W * H)); // three pages fit the widget memory limit
        float scale = Math.min(1f, cap);
        W = Math.round(W * scale);
        H = Math.round(H * scale);
        float dpx = dens * scale;
        boolean pages = allowMonth && W > 60 && H > 60;
        // Pages sit in a flipper: switching plays a soft "page lifts away" (res/anim/w_page_*.xml).
        if (newDay && !monthMode) v.setDisplayedChild(R.id.flipper, 2); // before today's page is drawn under it
        if (pages) {
            v.setImageViewBitmap(R.id.page, WidgetPage.day(c, W, H, now, dpx, d.style));
            v.setImageViewBitmap(R.id.page_month, WidgetPage.month(c, d, W, H, now, dpx));
            v.setImageViewBitmap(R.id.page_old, newDay && !monthMode ? WidgetPage.day(c, W, H, now - 86_400_000L, dpx, d.style) : Bitmap.createBitmap(1, 1, Bitmap.Config.ALPHA_8));
            v.setViewVisibility(R.id.flipper, android.view.View.VISIBLE);
        } else v.setViewVisibility(R.id.flipper, android.view.View.GONE);
        if (!newDay || monthMode) v.setDisplayedChild(R.id.flipper, monthMode ? 1 : 0);
        v.setOnClickPendingIntent(R.id.page, open(c, "memory://day/" + WidgetData.ymd(now), 1));
        v.setOnClickPendingIntent(R.id.page_month, open(c, "memory://calendar", 4));
        v.setOnClickPendingIntent(R.id.page_old, open(c, "memory://day/" + WidgetData.ymd(now), 1));
        v.setViewVisibility(R.id.listbox, listToo ? android.view.View.VISIBLE : android.view.View.GONE);

        // the list (rows come from MemoryWidgetService)
        Intent svc = new Intent(c, MemoryWidgetService.class);
        svc.putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id);
        svc.setData(Uri.parse("memory-widget://" + id + "/" + (wide ? "w" : "t")));
        v.setRemoteAdapter(R.id.list, svc);
        v.setEmptyView(R.id.list, R.id.empty);
        // Rows fill in a memory:// link; WidgetAction ticks it off or opens Memory there.
        Intent tap = new Intent(c, WidgetAction.class);
        tap.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        v.setPendingIntentTemplate(R.id.list, PendingIntent.getActivity(c, 10 + id, tap, PendingIntent.FLAG_UPDATE_CURRENT | mutable()));
        v.setOnClickPendingIntent(R.id.empty, open(c, "memory://home", 5));
        return v;
    }

    /** The month grid with coloured dots, drawn like the paper calendar on the PC. */
    static Bitmap month(Context c, WidgetData d, int W, int H, long now) {
        Bitmap b = Bitmap.createBitmap(W, H, Bitmap.Config.ARGB_8888);
        Canvas cv = new Canvas(b);
        int ink = ContextCompat.getColor(c, R.color.w_ink);
        int mute = ContextCompat.getColor(c, R.color.w_mute);
        int red = ContextCompat.getColor(c, R.color.w_red);
        int indigo = ContextCompat.getColor(c, R.color.w_indigo);
        int paper = ContextCompat.getColor(c, R.color.w_paper);

        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(now);
        int year = k.get(Calendar.YEAR), mon = k.get(Calendar.MONTH), today = k.get(Calendar.DAY_OF_MONTH);
        k.set(Calendar.DAY_OF_MONTH, 1);
        int firstDow = k.get(Calendar.DAY_OF_WEEK) - 1; // 0 = Sunday
        int ws = d.weekStart == 0 ? 0 : 1;
        int lead = (firstDow - ws + 7) % 7;
        int days = k.getActualMaximum(Calendar.DAY_OF_MONTH);
        int weeks = (lead + days + 6) / 7;

        float cw = W / 7f;
        float headH = Math.min(H * 0.13f, cw * 0.55f);
        float rh = (H - headH) / weeks;
        float fs = Math.min(cw, rh) * 0.40f;

        Paint t = new Paint(Paint.ANTI_ALIAS_FLAG);
        t.setTextAlign(Paint.Align.CENTER);
        t.setTypeface(Typeface.create(Typeface.SERIF, Typeface.NORMAL));

        // weekday heads
        t.setTextSize(Math.min(headH * 0.62f, fs * 0.8f));
        for (int i = 0; i < 7; i++) {
            int dow = (i + ws) % 7;
            t.setColor(dow == 0 ? red : dow == 6 ? indigo : mute);
            cv.drawText(JP_DOW[dow], cw * (i + 0.5f), headH * 0.72f, t);
        }

        Paint dot = new Paint(Paint.ANTI_ALIAS_FLAG);
        Paint ring = new Paint(Paint.ANTI_ALIAS_FLAG);
        ring.setColor(ink);
        t.setTextSize(fs);
        for (int day = 1; day <= days; day++) {
            int cell = lead + day - 1;
            int col = cell % 7, row = cell / 7;
            float cx = cw * (col + 0.5f);
            float top = headH + rh * row;
            float cy = top + rh * 0.44f;
            int dow = (col + ws) % 7;
            boolean isToday = day == today;
            if (isToday) {
                cv.drawCircle(cx, cy - fs * 0.33f, fs * 0.78f, ring);
                t.setColor(paper);
                t.setFakeBoldText(true);
            } else {
                t.setColor(dow == 0 ? red : dow == 6 ? indigo : ink);
                t.setFakeBoldText(false);
            }
            cv.drawText(String.valueOf(day), cx, cy, t);

            JSONArray ms = d.marks.optJSONArray(String.format(Locale.ROOT, "%04d-%02d-%02d", year, mon + 1, day));
            if (ms != null && ms.length() > 0) {
                int n = Math.min(3, ms.length());
                float r = Math.max(1.6f, fs * 0.12f);
                float gap = r * 2.8f;
                float x0 = cx - gap * (n - 1) / 2f;
                float dy = Math.min(top + rh * 0.84f, cy + fs * 0.62f);
                for (int i = 0; i < n; i++) {
                    dot.setColor(WidgetData.markColor(c, ms.optString(i)));
                    cv.drawCircle(x0 + gap * i, dy, r, dot);
                }
            }
        }
        return b;
    }

    /** Redraw just after midnight so the date and "today" move on. */
    static void scheduleMidnight(Context c) {
        try {
            midnight(c);
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "alarm failed", e);
        }
    }

    private static void midnight(Context c) {
        AlarmManager am = (AlarmManager) c.getSystemService(Context.ALARM_SERVICE);
        if (am == null) return;
        Intent i = new Intent(c, MemoryWidget.class).setAction(ACTION_NEW_DAY);
        PendingIntent pi = PendingIntent.getBroadcast(c, 99, i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        long next = WidgetData.addDays(WidgetData.dayStart(System.currentTimeMillis()), 1) + 60_000;
        am.set(AlarmManager.RTC, next, pi);
    }
}
