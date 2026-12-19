package app.memory.notes;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.BitmapShader;
import android.graphics.Canvas;
import android.graphics.Shader;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.icu.util.ChineseCalendar;

import androidx.core.content.ContextCompat;

import org.json.JSONArray;

import java.util.Calendar;
import java.util.Locale;
import java.util.Random;

/**
 * The widget's calendar page, drawn like the desk card on the PC: a tear-off day page (binding, red
 * month band, the big date, weekday, lunar date and the next solar term) or the month with lunar days.
 */
final class WidgetPage {
    static final String[] JP_MONTH = {"一月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "十一月", "十二月"};
    static final String[] WAFU = {"睦月", "如月", "弥生", "卯月", "皐月", "水無月", "文月", "葉月", "長月", "神無月", "霜月", "師走"};
    static final String[] EN_MONTH = {"January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"};
    static final String[] JP_DOW = {"日", "月", "火", "水", "木", "金", "土"};
    static final String[] ZH_DOW = {"日", "一", "二", "三", "四", "五", "六"};
    static final String[] EN_DOW = {"Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"};
    static final String[] STEM = {"甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"};
    static final String[] BRANCH = {"子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"};
    static final String[] ANIMAL = {"鼠", "牛", "虎", "兔", "龍", "蛇", "馬", "羊", "猴", "雞", "狗", "豬"};
    static final String[] LUNAR_MONTH = {"正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "臘月"};
    static final String[] NUM = {"", "一", "二", "三", "四", "五", "六", "七", "八", "九", "十"};

    /* ---------- lunar date and solar terms ---------- */

    /** 農曆 month and day, e.g. "冬月初十" (or "閏…"). Empty if the phone can't tell. */
    static String[] lunar(long t) {
        try {
            ChineseCalendar cc = new ChineseCalendar();
            cc.setTimeInMillis(t);
            int m = cc.get(ChineseCalendar.MONTH);
            int d = cc.get(ChineseCalendar.DAY_OF_MONTH);
            boolean leap = cc.get(ChineseCalendar.IS_LEAP_MONTH) == 1;
            return new String[] {(leap ? "閏" : "") + LUNAR_MONTH[m], lunarDay(d), String.valueOf(d)};
        } catch (Throwable e) {
            return new String[] {"", "", "0"};
        }
    }

    static String lunarDay(int d) {
        if (d <= 10) return "初" + NUM[d];
        if (d < 20) return "十" + NUM[d - 10];
        if (d == 20) return "二十";
        if (d < 30) return "廿" + NUM[d - 20];
        return "三十";
    }

    // The 24 solar terms from 小寒 (early January), with the 21st-century day constants (壽星 formula).
    static final String[] TERM = {"小寒", "大寒", "立春", "雨水", "驚蟄", "春分", "清明", "穀雨", "立夏", "小滿", "芒種", "夏至", "小暑", "大暑", "立秋", "處暑", "白露", "秋分", "寒露", "霜降", "立冬", "小雪", "大雪", "冬至"};
    static final double[] TERM_C = {5.4055, 20.12, 3.87, 18.73, 5.63, 20.646, 4.81, 20.1, 5.52, 21.04, 5.678, 21.37, 7.108, 22.83, 7.5, 23.13, 7.646, 23.042, 8.318, 23.438, 7.438, 22.36, 7.18, 21.94};

    /** Day of month of term i (0..23) in `year`; term i falls in month i / 2 (0-based). */
    static int termDay(int year, int i) {
        int y = year % 100;
        int leaps = i < 4 ? (y - 1) / 4 : y / 4; // January–February terms count leap years up to last year
        return (int) Math.floor(y * 0.2422 + TERM_C[i]) - leaps;
    }

    /** The solar term on this date, or null. */
    static String termOn(int year, int month, int day) {
        for (int i = month * 2; i <= month * 2 + 1; i++) if (termDay(year, i) == day) return TERM[i];
        return null;
    }

    /** The next solar term from today: name, month (1-based), day. */
    static String[] nextTerm(Calendar k) {
        int y = k.get(Calendar.YEAR), m = k.get(Calendar.MONTH), d = k.get(Calendar.DAY_OF_MONTH);
        for (int step = 0; step < 4; step++) {
            int yy = y + (m * 2 + step * 2 >= 24 ? 1 : 0);
            for (int i = 0; i < 24; i++) {
                int tm = i / 2, td = termDay(yy, i);
                if (yy > y || tm > m || (tm == m && td >= d)) return new String[] {TERM[i], String.valueOf(tm + 1), String.valueOf(td)};
            }
            y = yy + 1;
            m = 0;
            d = 1;
        }
        return null;
    }

    /* ---------- drawing ---------- */

    private static int col(Context c, int id) {
        return ContextCompat.getColor(c, id);
    }

    private static Paint text(float size, int color, boolean serif, boolean bold, Paint.Align align) {
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.SUBPIXEL_TEXT_FLAG);
        p.setTextSize(size);
        p.setColor(color);
        p.setTextAlign(align);
        p.setTypeface(Typeface.create(serif ? Typeface.SERIF : Typeface.SANS_SERIF, bold ? Typeface.BOLD : Typeface.NORMAL));
        return p;
    }

    /** Shrinks a paint's text until `s` fits in `w`. */
    private static void fit(Paint p, String s, float w) {
        float m = p.measureText(s);
        if (m > w && m > 0) p.setTextSize(p.getTextSize() * w / m);
    }

    /* ---------- paper ---------- */

    private static int shade(int c, float f) {
        int r = (int) (((c >> 16) & 255) * f), g = (int) (((c >> 8) & 255) * f), b = (int) ((c & 255) * f);
        return 0xFF000000 | (Math.min(255, r) << 16) | (Math.min(255, g) << 8) | Math.min(255, b);
    }

    /**
     * A sheet of paper on a small pad: two sheets peeking out underneath, the sheet itself, fine grain
     * and a hairline edge. Returns the sheet's own rectangle (drawn above the stack).
     */
    static RectF paper(Context c, Canvas cv, float left, float top, float right, float bottom, float dp) {
        int sheet = col(c, R.color.w_sheet), line = col(c, R.color.w_line);
        float r = 6 * dp, under = 2.2f * dp;
        RectF me = new RectF(left, top, right, bottom - under * 2);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        // the pad: sheets below, a touch darker and inset, like a real tear-off block
        p.setColor(shade(sheet, 0.9f));
        cv.drawRoundRect(new RectF(left + 5 * dp, top + under * 2, right - 5 * dp, bottom), r, r, p);
        p.setColor(shade(sheet, 0.95f));
        cv.drawRoundRect(new RectF(left + 2.5f * dp, top + under, right - 2.5f * dp, bottom - under), r, r, p);
        // soft shadow under the top sheet
        p.setColor(0x14000000);
        cv.drawRoundRect(new RectF(me.left, me.top + 1.2f * dp, me.right, me.bottom + 1.2f * dp), r, r, p);
        p.setColor(sheet);
        cv.drawRoundRect(me, r, r, p);
        // grain, very faint
        try {
            Bitmap g = BitmapFactory.decodeResource(c.getResources(), R.drawable.w_grain);
            Paint gp = new Paint(Paint.ANTI_ALIAS_FLAG);
            gp.setShader(new BitmapShader(g, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT));
            gp.setAlpha(150);
            cv.drawRoundRect(me, r, r, gp);
        } catch (Throwable ignored) {
        }
        // a few long paper fibres
        Random rnd = new Random(7);
        Paint f = new Paint(Paint.ANTI_ALIAS_FLAG);
        f.setStyle(Paint.Style.STROKE);
        f.setStrokeWidth(0.6f * dp);
        f.setColor(line);
        f.setAlpha(55);
        for (int i = 0; i < 14; i++) {
            float x = me.left + rnd.nextFloat() * me.width(), y = me.top + rnd.nextFloat() * me.height(), len = (6 + rnd.nextFloat() * 14) * dp, a = rnd.nextFloat() * 6.28f;
            cv.drawLine(x, y, x + (float) Math.cos(a) * len, y + (float) Math.sin(a) * len, f);
        }
        // hairline edge
        Paint e = new Paint(Paint.ANTI_ALIAS_FLAG);
        e.setStyle(Paint.Style.STROKE);
        e.setStrokeWidth(0.8f * dp);
        e.setColor(line);
        cv.drawRoundRect(me, r, r, e);
        return me;
    }

    /** A torn edge across the sheet at y: ragged, a little irregular, with the stub's shadow. */
    static void torn(Canvas cv, float left, float right, float y, float dp, int above, int line) {
        Random rnd = new Random(11);
        Path p = new Path();
        p.moveTo(left, y - 3 * dp);
        p.lineTo(left, y);
        for (float x = left; x <= right; x += 2.4f * dp + rnd.nextFloat() * 2.6f * dp) p.lineTo(x, y + rnd.nextFloat() * 2.6f * dp);
        p.lineTo(right, y);
        p.lineTo(right, y - 3 * dp);
        p.close();
        Paint f = new Paint(Paint.ANTI_ALIAS_FLAG);
        f.setColor(above);
        cv.drawPath(p, f);
        Paint s = new Paint(Paint.ANTI_ALIAS_FLAG);
        s.setStyle(Paint.Style.STROKE);
        s.setStrokeWidth(0.7f * dp);
        s.setColor(line);
        cv.drawPath(p, s);
    }

    /** The day page. */
    static Bitmap day(Context c, int W, int H, long now, float dp) {
        Bitmap b = Bitmap.createBitmap(W, H, Bitmap.Config.ARGB_8888);
        Canvas cv = new Canvas(b);
        int sheet = col(c, R.color.w_sheet), ink = col(c, R.color.w_ink), mute = col(c, R.color.w_mute), line = col(c, R.color.w_line);
        int red = col(c, R.color.w_red), redDark = col(c, R.color.w_red_dark), onRed = col(c, R.color.w_on_red), indigo = col(c, R.color.w_indigo);
        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(now);
        int year = k.get(Calendar.YEAR), mon = k.get(Calendar.MONTH), dom = k.get(Calendar.DAY_OF_MONTH), dow = k.get(Calendar.DAY_OF_WEEK) - 1;
        boolean compact = H < 190 * dp;
        Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);

        // the pad of paper, the binding with two rivets, and the torn stub of yesterday's page
        float r = 6 * dp;
        float bind = compact ? 0 : Math.max(9 * dp, Math.min(16 * dp, H * 0.045f));
        paper(c, cv, 0, bind * 0.55f, W, H, dp);
        if (bind > 0) {
            fill.setColor(redDark);
            cv.drawRoundRect(new RectF(0, 0, W, bind), r, r, fill);
            cv.drawRect(0, bind * 0.5f, W, bind, fill);
            fill.setColor(0x22000000);
            cv.drawRect(0, bind, W, bind + 1.2f * dp, fill); // its shadow on the paper
            for (float x : new float[] {W * 0.36f, W * 0.64f}) {
                fill.setColor(0xFFD9D2C6);
                cv.drawCircle(x, bind * 0.5f, bind * 0.26f, fill);
                fill.setColor(0xFF8A8174);
                cv.drawCircle(x, bind * 0.5f, bind * 0.12f, fill);
            }
            torn(cv, 0, W, bind + 3.2f * dp, dp, shade(sheet, 0.97f), line);
        }

        // red month band
        float pad = Math.max(12 * dp, W * 0.06f);
        float y0 = bind + (bind > 0 ? 8 * dp : 0);
        float band = compact ? Math.max(30 * dp, H * 0.22f) : Math.max(38 * dp, Math.min(H * 0.17f, W * 0.2f));
        fill.setColor(red);
        if (bind > 0) cv.drawRect(pad * 0.35f, y0, W - pad * 0.35f, y0 + band, fill);
        else cv.drawRoundRect(new RectF(0, 0, W, band), r, r, fill);
        // printed, not painted: let the paper's grain show through the red a little
        try {
            Bitmap g = BitmapFactory.decodeResource(c.getResources(), R.drawable.w_grain);
            Paint gp = new Paint(Paint.ANTI_ALIAS_FLAG);
            gp.setShader(new BitmapShader(g, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT));
            gp.setAlpha(120);
            if (bind > 0) cv.drawRect(pad * 0.35f, y0, W - pad * 0.35f, y0 + band, gp);
            else cv.drawRoundRect(new RectF(0, 0, W, band), r, r, gp);
        } catch (Throwable ignored) {
        }
        Paint mon1 = text(band * 0.44f, onRed, true, true, Paint.Align.LEFT);
        cv.drawText(JP_MONTH[mon], pad, y0 + band * 0.52f, mon1);
        Paint small = text(band * 0.15f, onRed, true, false, Paint.Align.LEFT);
        small.setAlpha(215);
        cv.drawText(WAFU[mon] + " · " + EN_MONTH[mon], pad, y0 + band * 0.82f, small);
        Paint right = text(band * 0.17f, onRed, true, false, Paint.Align.RIGHT);
        int ey = year - 2018;
        cv.drawText("令和" + (ey == 1 ? "元" : kanji(ey)) + "年", W - pad, y0 + band * 0.42f, right);
        right.setTextSize(band * 0.14f);
        right.setAlpha(215);
        cv.drawText(STEM[(year - 4) % 10] + BRANCH[(year - 4) % 12] + " · " + ANIMAL[(year - 4) % 12] + "年", W - pad, y0 + band * 0.78f, right);

        // bottom: 農曆 line and the seal
        String[] lu = lunar(now);
        String[] term = nextTerm(k);
        float bottom = compact ? 0 : Math.max(34 * dp, Math.min(54 * dp, H * 0.17f));
        if (bottom > 0) {
            float by = H - bottom;
            Paint lp = new Paint(Paint.ANTI_ALIAS_FLAG);
            lp.setColor(line);
            lp.setStrokeWidth(1 * dp);
            cv.drawLine(pad, by, W - pad, by, lp);
            cv.drawLine(pad, by + 3 * dp, W - pad, by + 3 * dp, lp);
            float seal = bottom * 0.62f;
            float sx = W - pad - seal, sy = by + (bottom - seal) / 2 + 1.5f * dp;
            fill.setColor(red);
            cv.drawRoundRect(new RectF(sx, sy, sx + seal, sy + seal), seal * 0.12f, seal * 0.12f, fill);
            Paint sp = text(seal * 0.34f, onRed, true, true, Paint.Align.CENTER);
            cv.drawText("記", sx + seal / 2, sy + seal * 0.45f, sp);
            cv.drawText("憶", sx + seal / 2, sy + seal * 0.85f, sp);
            if (!lu[0].isEmpty()) {
                Paint l1 = text(bottom * 0.27f, ink, true, false, Paint.Align.LEFT);
                cv.drawText("農曆  " + lu[0] + lu[1], pad, by + bottom * 0.48f, l1);
            }
            if (term != null) {
                Paint l2 = text(bottom * 0.2f, mute, true, false, Paint.Align.LEFT);
                cv.drawText(term[0] + "  " + term[1] + "月" + term[2] + "日", pad, by + bottom * 0.8f, l2);
            }
        }

        // the big date, weekday and the date in English
        float top = y0 + band, bot = H - bottom;
        float mid = bot - top;
        float num = Math.min(mid * (compact ? 0.62f : 0.56f), W * 0.42f);
        float wk = num * 0.16f, en = num * 0.105f;
        boolean showEn = !compact && mid > 120 * dp;
        float block = num * 0.74f + wk * 1.9f + (showEn ? en * 1.9f : 0);
        float yy = top + (mid - block) / 2 + num * 0.74f;
        Paint np = text(num, dow == 0 ? red : dow == 6 ? indigo : ink, true, true, Paint.Align.CENTER);
        cv.drawText(String.valueOf(dom), W / 2f, yy, np);
        yy += wk * 1.75f;
        Paint wp = text(wk, ink, true, false, Paint.Align.LEFT);
        String a = JP_DOW[dow] + "曜日", z = "星期" + ZH_DOW[dow];
        float gap = wk * 1.1f, wa = wp.measureText(a), wz = wp.measureText(z);
        float x0 = W / 2f - (wa + gap * 2 + wz) / 2;
        cv.drawText(a, x0, yy, wp);
        fill.setColor(red);
        cv.drawCircle(x0 + wa + gap, yy - wk * 0.34f, wk * 0.13f, fill);
        cv.drawText(z, x0 + wa + gap * 2, yy, wp);
        if (showEn) {
            yy += en * 1.9f;
            Paint ep = text(en, mute, false, false, Paint.Align.CENTER);
            cv.drawText(String.format(Locale.ENGLISH, "%s, %d %s %d", EN_DOW[dow], dom, EN_MONTH[mon], year), W / 2f, yy, ep);
        }
        return b;
    }

    /** The month, with lunar days, solar terms and coloured dots. */
    static Bitmap month(Context c, WidgetData d, int W, int H, long now, float dp) {
        Bitmap b = Bitmap.createBitmap(W, H, Bitmap.Config.ARGB_8888);
        Canvas cv = new Canvas(b);
        int sheet = col(c, R.color.w_sheet), ink = col(c, R.color.w_ink), mute = col(c, R.color.w_mute), line = col(c, R.color.w_line);
        int red = col(c, R.color.w_red), onRed = col(c, R.color.w_on_red), indigo = col(c, R.color.w_indigo);
        Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        paper(c, cv, 0, 0, W, H, dp);

        Calendar k = Calendar.getInstance();
        k.setTimeInMillis(now);
        int year = k.get(Calendar.YEAR), mon = k.get(Calendar.MONTH), today = k.get(Calendar.DAY_OF_MONTH);
        float pad = Math.max(10 * dp, W * 0.045f);

        // title: 十二月  師走  December 2026
        float th = Math.max(24 * dp, Math.min(H * 0.12f, 40 * dp));
        Paint t1 = text(th * 0.62f, ink, true, true, Paint.Align.LEFT);
        float ty = pad * 0.6f + th * 0.72f;
        cv.drawText(JP_MONTH[mon], pad, ty, t1);
        float x = pad + t1.measureText(JP_MONTH[mon]) + th * 0.3f;
        Paint t2 = text(th * 0.3f, red, true, false, Paint.Align.LEFT);
        cv.drawText(WAFU[mon], x, ty, t2);
        x += t2.measureText(WAFU[mon]) + th * 0.3f;
        Paint t3 = text(th * 0.28f, mute, false, false, Paint.Align.LEFT);
        cv.drawText(EN_MONTH[mon] + " " + year, x, ty, t3);

        int ws = d.weekStart == 0 ? 0 : 1;
        k.set(Calendar.DAY_OF_MONTH, 1);
        int lead = (k.get(Calendar.DAY_OF_WEEK) - 1 - ws + 7) % 7;
        int days = k.getActualMaximum(Calendar.DAY_OF_MONTH);
        int weeks = (lead + days + 6) / 7;
        float gx = pad, gw = W - pad * 2, cw = gw / 7f;
        float headY = pad * 0.6f + th + 6 * dp;
        float headH = Math.max(14 * dp, Math.min(cw * 0.45f, H * 0.07f));
        Paint hp = text(headH * 0.62f, mute, true, false, Paint.Align.CENTER);
        for (int i = 0; i < 7; i++) {
            int dw = (i + ws) % 7;
            hp.setColor(dw == 0 ? red : dw == 6 ? indigo : mute);
            cv.drawText(JP_DOW[dw], gx + cw * (i + 0.5f), headY + headH * 0.68f, hp);
        }
        Paint lp = new Paint(Paint.ANTI_ALIAS_FLAG);
        lp.setColor(line);
        lp.setStrokeWidth(1 * dp);
        cv.drawLine(gx, headY + headH, gx + gw, headY + headH, lp);

        float gy = headY + headH + 2 * dp, rh = (H - gy - pad * 0.4f) / weeks;
        float ns = Math.min(rh * 0.38f, cw * 0.42f);
        boolean lunarRow = rh > ns * 2.05f;
        Paint np = text(ns, ink, true, true, Paint.Align.CENTER);
        Paint lu = text(ns * 0.46f, mute, true, false, Paint.Align.CENTER);
        Paint dot = new Paint(Paint.ANTI_ALIAS_FLAG);
        Calendar day = Calendar.getInstance();
        for (int dd = 1; dd <= days; dd++) {
            int cell = lead + dd - 1, cc = cell % 7, rr = cell / 7;
            float cx = gx + cw * (cc + 0.5f), top = gy + rh * rr;
            int dw = (cc + ws) % 7;
            float ny = top + rh * (lunarRow ? 0.42f : 0.58f);
            if (dd == today) {
                float s = Math.min(cw, rh) * 0.78f;
                fill.setColor(red);
                cv.drawRoundRect(new RectF(cx - s / 2, top + (rh - s) / 2 - (lunarRow ? rh * 0.08f : 0), cx + s / 2, top + (rh + s) / 2 - (lunarRow ? rh * 0.08f : 0)), s * 0.14f, s * 0.14f, fill);
                np.setColor(onRed);
            } else np.setColor(dw == 0 ? red : dw == 6 ? indigo : ink);
            cv.drawText(String.valueOf(dd), cx, ny, np);
            if (lunarRow) {
                day.set(year, mon, dd, 12, 0, 0);
                String term = termOn(year, mon, dd);
                String[] l = lunar(day.getTimeInMillis());
                String s = term != null ? term : "1".equals(l[2]) ? l[0] : l[1];
                lu.setColor(dd == today ? onRed : term != null ? red : mute);
                if (!s.isEmpty()) cv.drawText(s, cx, ny + ns * 0.72f, lu);
            }
            JSONArray ms = d.marks.optJSONArray(String.format(Locale.ROOT, "%04d-%02d-%02d", year, mon + 1, dd));
            if (ms != null && ms.length() > 0 && dd != today) {
                int n = Math.min(3, ms.length());
                float rr2 = Math.max(1.6f * dp * 0.6f, ns * 0.09f), g = rr2 * 2.8f, x0 = cx - g * (n - 1) / 2f;
                float dy = top + rh * 0.92f;
                for (int i = 0; i < n; i++) {
                    dot.setColor(WidgetData.markColor(c, ms.optString(i)));
                    cv.drawCircle(x0 + g * i, dy, rr2, dot);
                }
            }
        }
        return b;
    }

    static String kanji(int n) {
        if (n <= 10) return NUM[n];
        if (n < 20) return "十" + NUM[n - 10];
        return NUM[n / 10] + "十" + NUM[n % 10];
    }
}
