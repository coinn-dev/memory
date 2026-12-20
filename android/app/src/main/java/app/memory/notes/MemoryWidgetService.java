package app.memory.notes;

import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.text.SpannableString;
import android.text.Spanned;
import android.text.style.StrikethroughSpan;
import android.view.View;
import android.widget.RemoteViews;
import android.widget.RemoteViewsService;

import androidx.core.content.ContextCompat;

import java.text.DateFormat;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/** The widget's list: overdue, today and the next two weeks, then spare notes. */
public class MemoryWidgetService extends RemoteViewsService {
    @Override
    public RemoteViewsFactory onGetViewFactory(Intent intent) {
        return new Rows(getApplicationContext());
    }

    /** One line of the list: a day heading or an item. */
    static final class Row {
        String label; // heading text (heading rows only)
        int labelColor;
        WidgetData.Entry e; // item rows
        WidgetData.Spare s; // spare rows
        String note; // plain text row ("Nothing planned")
        long day = -1; // the day an item row is listed under
    }

    static final class Rows implements RemoteViewsFactory {
        private final Context c;
        private final List<Row> rows = new ArrayList<>();

        Rows(Context c) {
            this.c = c;
        }

        @Override
        public void onCreate() {}

        @Override
        public void onDestroy() {}

        @Override
        public void onDataSetChanged() {
            rows.clear();
            try {
                build();
            } catch (Throwable e) {
                android.util.Log.e("MemoryWidget", "list failed", e);
                rows.clear();
            }
        }

        private void build() {
            WidgetData d = WidgetData.load(c);
            if (d.empty) return;
            int ink = ContextCompat.getColor(c, R.color.w_ink);
            int red = ContextCompat.getColor(c, R.color.w_red);
            int indigo = ContextCompat.getColor(c, R.color.w_indigo);
            long today = WidgetData.dayStart(System.currentTimeMillis());

            // Overdue: unticked checklist items from earlier days
            List<WidgetData.Entry> late = new ArrayList<>();
            for (WidgetData.Entry e : d.entries) if (e.check && !e.done && e.start < today && !e.allDay) late.add(e);
            if (!late.isEmpty()) {
                heading("期限切れ  Overdue", red);
                Collections.sort(late, (a, b) -> Long.compare(a.start, b.start));
                for (WidgetData.Entry e : late) item(e);
            }

            SimpleDateFormat dow = new SimpleDateFormat("EEEE", Locale.getDefault());
            for (int n = 0; n < 14 && rows.size() < 80; n++) {
                long day = WidgetData.addDays(today, n), next = WidgetData.addDays(today, n + 1);
                List<WidgetData.Entry> list = new ArrayList<>();
                for (WidgetData.Entry e : d.entries) {
                    long end = e.end > e.start ? e.end : e.start + 1;
                    if (e.start < next && end > day) list.add(e);
                }
                if (list.isEmpty() && n > 0) continue;
                Calendar k = Calendar.getInstance();
                k.setTimeInMillis(day);
                int wd = k.get(Calendar.DAY_OF_WEEK) - 1;
                String jp = n == 0 ? "今日" : n == 1 ? "明日" : k.get(Calendar.DAY_OF_MONTH) + "日 (" + MemoryWidget.JP_DOW[wd] + ")";
                String en = n == 0 ? "Today" : n == 1 ? "Tomorrow" : dow.format(k.getTime());
                heading(jp + "  " + en, n == 0 || wd == 0 ? red : wd == 6 ? indigo : ink);
                Collections.sort(list, (a, b) -> a.allDay != b.allDay ? (a.allDay ? -1 : 1) : Long.compare(a.start, b.start));
                if (list.isEmpty()) {
                    Row r = new Row();
                    r.note = "Nothing planned";
                    rows.add(r);
                }
                for (WidgetData.Entry e : list) item(e).day = day; // continuing events show "…"

            }

            if (!d.spare.isEmpty()) {
                heading("余白  Spare", ink);
                for (WidgetData.Spare s : d.spare) {
                    Row r = new Row();
                    r.s = s;
                    rows.add(r);
                }
            }
        }

        private void heading(String label, int color) {
            Row r = new Row();
            r.label = label;
            r.labelColor = color;
            rows.add(r);
        }

        private Row item(WidgetData.Entry e) {
            Row r = new Row();
            r.e = e;
            rows.add(r);
            return r;
        }

        @Override
        public int getCount() {
            return rows.size();
        }

        @Override
        public RemoteViews getViewAt(int pos) {
            try {
                return view(pos);
            } catch (Throwable e) {
                android.util.Log.e("MemoryWidget", "row failed", e);
                return new RemoteViews(c.getPackageName(), R.layout.widget_head_row);
            }
        }

        private RemoteViews view(int pos) {
            if (pos < 0 || pos >= rows.size()) return getLoadingView();
            Row r = rows.get(pos);
            if (r.e == null && r.s == null && r.note == null) {
                RemoteViews h = new RemoteViews(c.getPackageName(), R.layout.widget_head_row);
                h.setTextViewText(R.id.label, r.label);
                h.setTextColor(R.id.label, r.labelColor);
                return h;
            }
            RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget_row);
            int mute = ContextCompat.getColor(c, R.color.w_mute);
            v.setViewVisibility(R.id.box, View.GONE);
            v.setViewVisibility(R.id.mark, View.VISIBLE);
            v.setInt(R.id.row, "setBackgroundResource", R.drawable.w_row_none);
            v.setTextColor(R.id.sub, mute);

            if (r.note != null) {
                v.setTextViewText(R.id.time, "");
                v.setViewVisibility(R.id.mark, View.INVISIBLE);
                v.setTextViewText(R.id.title, r.note);
                v.setTextColor(R.id.title, mute);
                v.setViewVisibility(R.id.sub, View.GONE);
                return v;
            }
            v.setTextColor(R.id.title, ContextCompat.getColor(c, R.color.w_ink));

            if (r.s != null) {
                WidgetData.Spare s = r.s;
                v.setTextViewText(R.id.time, "");
                v.setImageViewResource(R.id.mark, R.drawable.w_dot);
                v.setInt(R.id.mark, "setColorFilter", WidgetData.noteColor(c, s.color));
                v.setTextViewText(R.id.title, s.title.isEmpty() ? "Untitled" : s.title);
                sub(v, s.preview);
                v.setOnClickFillInIntent(R.id.row, link("memory://note/" + s.noteId));
                return v;
            }

            WidgetData.Entry e = r.e;
            long day = r.day >= 0 ? r.day : WidgetData.dayStart(e.start);
            v.setTextViewText(R.id.time, time(e, day));
            CharSequence title = e.title.isEmpty() ? "…" : e.title;
            if (e.done) {
                SpannableString sp = new SpannableString(title);
                sp.setSpan(new StrikethroughSpan(), 0, sp.length(), Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                title = sp;
                v.setTextColor(R.id.title, mute);
            }
            v.setTextViewText(R.id.title, title);

            if (e.noteId != null && e.hl == null) {
                // your note / item: coloured dot, or a box to tick off
                int col = WidgetData.noteColor(c, e.color);
                if (e.check && e.itemId != null) {
                    v.setViewVisibility(R.id.mark, View.GONE);
                    v.setViewVisibility(R.id.box, View.VISIBLE);
                    v.setImageViewResource(R.id.box, e.done ? R.drawable.w_box_done : R.drawable.w_box);
                    v.setInt(R.id.box, "setColorFilter", e.done ? mute : col);
                    v.setOnClickFillInIntent(R.id.box, link("memory://toggle?n=" + Uri.encode(e.noteId) + "&i=" + Uri.encode(e.itemId) + "&k=" + Uri.encode(e.key)));
                } else {
                    v.setImageViewResource(R.id.mark, R.drawable.w_dot);
                    v.setInt(R.id.mark, "setColorFilter", col);
                }
                sub(v, e.where);
                // coloured notes stand out: a soft wash of the colour, and the note's name in it
                if (e.color != null && !"ink".equals(e.color) && !e.done) {
                    v.setInt(R.id.row, "setBackgroundResource", WidgetData.noteRow(e.color));
                    v.setTextColor(R.id.sub, col);
                }
                v.setOnClickFillInIntent(R.id.row, link("memory://note/" + e.noteId));
            } else {
                // a calendar event: soft highlight + bar, your notes on it underneath
                v.setInt(R.id.row, "setBackgroundResource", WidgetData.hlRow(e.hl));
                v.setImageViewResource(R.id.mark, R.drawable.w_bar);
                v.setInt(R.id.mark, "setColorFilter", WidgetData.hlBar(c, e.hl));
                sub(v, e.detail != null ? "✎ " + e.detail : e.where);
                v.setOnClickFillInIntent(R.id.row, link(e.detail != null && e.noteId != null ? "memory://note/" + e.noteId : "memory://day/" + WidgetData.ymd(day)));
            }
            return v;
        }

        private void sub(RemoteViews v, String text) {
            if (text == null || text.isEmpty()) v.setViewVisibility(R.id.sub, View.GONE);
            else {
                v.setViewVisibility(R.id.sub, View.VISIBLE);
                v.setTextViewText(R.id.sub, text);
            }
        }

        private String time(WidgetData.Entry e, long day) {
            if (e.allDay) return "All day";
            if (e.start < day) return "…";
            if (e.slot != null) {
                switch (e.slot) {
                    case "morning": return "Morning";
                    case "afternoon": return "Afternoon";
                    case "evening": return "Evening";
                }
            }
            return DateFormat.getTimeInstance(DateFormat.SHORT).format(new java.util.Date(e.start));
        }

        private static Intent link(String uri) {
            return new Intent().setData(Uri.parse(uri));
        }

        @Override
        public RemoteViews getLoadingView() {
            return null;
        }

        @Override
        public int getViewTypeCount() {
            return 2;
        }

        @Override
        public long getItemId(int pos) {
            return pos;
        }

        @Override
        public boolean hasStableIds() {
            return false;
        }
    }
}
