package app.memory.notes;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.widget.RemoteViews;

import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/** Small 2×2 widget: just the next thing coming up, on paper. Tap to open it. */
public class NextWidget extends AppWidgetProvider {
    @Override
    public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
        renderAll(c, m, ids);
    }

    static void refresh(Context c) {
        try {
            AppWidgetManager m = AppWidgetManager.getInstance(c);
            int[] ids = m.getAppWidgetIds(new ComponentName(c, NextWidget.class));
            if (ids != null && ids.length > 0) renderAll(c, m, ids);
        } catch (Throwable ignored) {
        }
    }

    static void renderAll(Context c, AppWidgetManager m, int[] ids) {
        for (int id : ids) {
            try {
                m.updateAppWidget(id, render(c));
            } catch (Throwable e) {
                android.util.Log.e("NextWidget", "render failed", e);
            }
        }
    }

    static RemoteViews render(Context c) {
        RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget_next);
        WidgetData d = WidgetData.load(c);
        long now = System.currentTimeMillis();
        WidgetData.Entry next = null;
        int more = 0;
        for (WidgetData.Entry e : d.entries) {
            if (e.done) continue;
            boolean current = e.allDay ? WidgetData.dayStart(e.start) == WidgetData.dayStart(now) : Math.max(e.end, e.start) >= now;
            if (!current) continue;
            if (next == null) next = e;
            else if (WidgetData.dayStart(e.start) == WidgetData.dayStart(now)) more++;
        }
        String uri;
        if (next == null) {
            v.setTextViewText(R.id.next_when, new SimpleDateFormat("EEE d MMM", Locale.getDefault()).format(new Date(now)));
            v.setTextViewText(R.id.next_title, "Nothing coming up");
            v.setTextViewText(R.id.next_more, "Tap to add");
            uri = "memory://new";
        } else {
            String when;
            boolean today = WidgetData.dayStart(next.start) == WidgetData.dayStart(now);
            String day = today ? "Today" : WidgetData.dayStart(next.start) == WidgetData.addDays(WidgetData.dayStart(now), 1) ? "Tomorrow" : new SimpleDateFormat("EEE d MMM", Locale.getDefault()).format(new Date(next.start));
            if (next.allDay) when = day;
            else if (next.slot != null) when = day + " · " + next.slot;
            else when = day + " · " + android.text.format.DateFormat.getTimeFormat(c).format(new Date(next.start));
            v.setTextViewText(R.id.next_when, when);
            v.setTextViewText(R.id.next_title, next.title == null || next.title.isEmpty() ? "…" : next.title);
            v.setTextViewText(R.id.next_more, more > 0 ? "+" + more + " more today" : "");
            v.setInt(R.id.next_dot, "setColorFilter", WidgetData.noteColor(c, next.color));
            uri = next.noteId != null ? "memory://note/" + next.noteId : "memory://day/" + WidgetData.ymd(next.start);
        }
        v.setContentDescription(R.id.next_root, "Next up in Memory");
        Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(uri), c, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        v.setOnClickPendingIntent(R.id.next_root, PendingIntent.getActivity(c, 900, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
        return v;
    }
}
