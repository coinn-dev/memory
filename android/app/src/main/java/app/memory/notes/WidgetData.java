package app.memory.notes;

import android.appwidget.AppWidgetManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Color;

import androidx.core.content.ContextCompat;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Calendar;
import java.util.List;

/**
 * What the widget shows, written by the app (see src/widget.ts) as JSON, plus the tick-offs made on
 * the widget that the app applies the next time it opens.
 */
final class WidgetData {
    private static final String PREFS = "memory_widget";
    private static final String DATA = "data";
    private static final String ACTIONS = "actions";

    static final class Entry {
        String key, title, slot, color, hl, noteId, itemId, detail, where;
        long start, end;
        boolean allDay, check, done;
    }

    static final class Spare {
        String noteId, title, color, preview;
    }

    long at;
    int weekStart = 1;
    /** Calendar style (see Tradition). */
    String style = "east";
    final List<Entry> entries = new ArrayList<>();
    final List<Spare> spare = new ArrayList<>();
    /** "yyyy-mm-dd" → up to three marks: "c:red" (a note colour) or "h:sky" (a calendar highlight). */
    JSONObject marks = new JSONObject();
    boolean empty = true;

    static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
    }

    static WidgetData load(Context c) {
        WidgetData d = new WidgetData();
        String raw = prefs(c).getString(DATA, null);
        if (raw == null) return d;
        try {
            JSONObject j = new JSONObject(raw);
            d.empty = false;
            d.at = j.optLong("at");
            d.weekStart = j.optInt("weekStart", 1);
            d.style = j.optString("style", "east");
            JSONObject m = j.optJSONObject("marks");
            if (m != null) d.marks = m;
            JSONArray es = j.optJSONArray("entries");
            for (int i = 0; es != null && i < es.length(); i++) {
                JSONObject o = es.optJSONObject(i);
                if (o == null) continue;
                Entry e = new Entry();
                e.key = o.optString("k");
                e.title = o.isNull("t") ? "" : o.optString("t");
                e.start = o.optLong("s");
                e.end = o.optLong("e", e.start);
                e.allDay = o.optBoolean("ad");
                e.slot = str(o, "sl");
                e.color = str(o, "c");
                e.hl = str(o, "h");
                e.noteId = str(o, "n");
                e.itemId = str(o, "i");
                e.check = o.optBoolean("ck");
                e.done = o.optBoolean("x");
                e.detail = str(o, "d");
                e.where = str(o, "w");
                d.entries.add(e);
            }
            JSONArray sp = j.optJSONArray("spare");
            for (int i = 0; sp != null && i < sp.length(); i++) {
                JSONObject o = sp.optJSONObject(i);
                if (o == null) continue;
                Spare s = new Spare();
                s.noteId = o.optString("n");
                s.title = o.isNull("t") ? "" : o.optString("t");
                s.color = str(o, "c");
                s.preview = str(o, "p");
                d.spare.add(s);
            }
        } catch (Throwable ignored) {
            d.empty = true;
        }
        return d;
    }

    static void save(Context c, String json) {
        prefs(c).edit().putString(DATA, json).apply();
    }

    /** Tick an item off on the widget: show it done now, and queue it for the app. */
    static synchronized void toggle(Context c, String noteId, String itemId, String key) {
        SharedPreferences p = prefs(c);
        try {
            JSONArray a = new JSONArray(p.getString(ACTIONS, "[]"));
            JSONObject act = new JSONObject();
            act.put("n", noteId);
            act.put("i", itemId);
            act.put("at", System.currentTimeMillis());
            a.put(act);
            String raw = p.getString(DATA, null);
            if (raw != null) {
                JSONObject j = new JSONObject(raw);
                JSONArray es = j.optJSONArray("entries");
                for (int i = 0; es != null && i < es.length(); i++) {
                    JSONObject o = es.getJSONObject(i);
                    if (key.equals(o.optString("k"))) o.put("x", !o.optBoolean("x"));
                }
                raw = j.toString();
            }
            p.edit().putString(ACTIONS, a.toString()).putString(DATA, raw).apply();
        } catch (JSONException ignored) {
        }
    }

    /** The queued tick-offs, removed from the queue. */
    static synchronized JSONArray takeActions(Context c) {
        SharedPreferences p = prefs(c);
        String raw = p.getString(ACTIONS, "[]");
        p.edit().remove(ACTIONS).apply();
        try {
            return new JSONArray(raw);
        } catch (JSONException e) {
            return new JSONArray();
        }
    }

    /** Redraw every Memory widget. */
    static void refresh(Context c) {
        Wallpaper.update(c);
        NextWidget.refresh(c);
        try {
            AppWidgetManager m = AppWidgetManager.getInstance(c);
            if (m == null) return;
            int[] ids = m.getAppWidgetIds(new ComponentName(c, MemoryWidget.class));
            if (ids == null || ids.length == 0) return;
            MemoryWidget.renderAll(c, m, ids);
            m.notifyAppWidgetViewDataChanged(ids, R.id.list);
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "refresh failed", e);
        }
    }

    /** A text field, or null when it's missing or JSON null (org.json would give the word "null"). */
    static String str(JSONObject o, String k) {
        if (o.isNull(k)) return null;
        String s = o.optString(k, null);
        return s == null || s.isEmpty() ? null : s;
    }

    /* ---------- colours ---------- */

    static int noteColor(Context c, String key) {
        if (key == null) return ContextCompat.getColor(c, R.color.w_ink);
        switch (key) {
            case "red": return ContextCompat.getColor(c, R.color.w_red);
            case "indigo": return ContextCompat.getColor(c, R.color.w_indigo);
            case "gold": return ContextCompat.getColor(c, R.color.w_gold);
            case "green": return ContextCompat.getColor(c, R.color.w_green);
            case "teal": return ContextCompat.getColor(c, R.color.w_teal);
            case "plum": return ContextCompat.getColor(c, R.color.w_plum);
            default: return ContextCompat.getColor(c, R.color.w_ink);
        }
    }

    /** A calendar's stronger highlight colour (for its bar and dots). */
    static int hlBar(Context c, String key) {
        if (key == null) return ContextCompat.getColor(c, R.color.w_mute);
        switch (key) {
            case "sage": return ContextCompat.getColor(c, R.color.w_hb_sage);
            case "rose": return ContextCompat.getColor(c, R.color.w_hb_rose);
            case "sand": return ContextCompat.getColor(c, R.color.w_hb_sand);
            case "lilac": return ContextCompat.getColor(c, R.color.w_hb_lilac);
            case "mint": return ContextCompat.getColor(c, R.color.w_hb_mint);
            case "peach": return ContextCompat.getColor(c, R.color.w_hb_peach);
            default: return ContextCompat.getColor(c, R.color.w_hb_sky);
        }
    }

    /** A calendar's soft row background. */
    static int hlRow(String key) {
        if (key == null) return R.drawable.w_row_none;
        switch (key) {
            case "sage": return R.drawable.w_row_sage;
            case "rose": return R.drawable.w_row_rose;
            case "sand": return R.drawable.w_row_sand;
            case "lilac": return R.drawable.w_row_lilac;
            case "mint": return R.drawable.w_row_mint;
            case "peach": return R.drawable.w_row_peach;
            default: return R.drawable.w_row_sky;
        }
    }

    /** A coloured note's row wash (ink notes stay plain). */
    static int noteRow(String key) {
        if (key == null) return R.drawable.w_row_none;
        switch (key) {
            case "red": return R.drawable.w_row_c_red;
            case "indigo": return R.drawable.w_row_c_indigo;
            case "gold": return R.drawable.w_row_c_gold;
            case "green": return R.drawable.w_row_c_green;
            case "teal": return R.drawable.w_row_c_teal;
            case "plum": return R.drawable.w_row_c_plum;
            default: return R.drawable.w_row_none;
        }
    }

    /** Colour for a month-grid mark ("c:red" / "h:sky"). */
    static int markColor(Context c, String mark) {
        if (mark == null || mark.length() < 3) return Color.GRAY;
        String k = mark.substring(2);
        return mark.startsWith("h:") ? hlBar(c, k) : noteColor(c, k);
    }

    /* ---------- dates ---------- */

    static long dayStart(long t) {
        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(t);
        k.set(Calendar.HOUR_OF_DAY, 0);
        k.set(Calendar.MINUTE, 0);
        k.set(Calendar.SECOND, 0);
        k.set(Calendar.MILLISECOND, 0);
        return k.getTimeInMillis();
    }

    static long addDays(long t, int n) {
        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(t);
        k.add(Calendar.DAY_OF_MONTH, n);
        return k.getTimeInMillis();
    }

    static String ymd(long t) {
        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(t);
        return String.format(java.util.Locale.ROOT, "%04d-%02d-%02d", k.get(Calendar.YEAR), k.get(Calendar.MONTH) + 1, k.get(Calendar.DAY_OF_MONTH));
    }
}
