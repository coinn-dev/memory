package app.memory.notes;

import android.icu.util.BuddhistCalendar;
import android.icu.util.HebrewCalendar;
import android.icu.util.IndianCalendar;
import android.icu.util.IslamicCalendar;
import android.icu.util.ULocale;

import java.util.Calendar;
import java.util.Locale;

/**
 * Calendar styles from different traditions. The page keeps the same information (today's date, the
 * month, what's on); the style changes the second calendar shown with it, its script and numerals,
 * its colours, its weekly holy day and its main holy days. Everything is computed on the phone.
 *
 * Styles: east (農曆, the original), simple, christian, islamic, hebrew, hindu, buddhist.
 */
final class Tradition {
    final String id;
    /** Band colour, a darker shade, and the text on it. */
    int band, bandDark, onBand;
    /** Colour for the weekly holy day (and Sundays/Saturdays where that's the custom). */
    int holy;
    /** Day of week (0 = Sunday) kept holy, or -1. */
    int holyDow = -1;
    /** What the band says: a big title, a line under it, and two lines on the right. */
    String title = "", sub = "", right = "", rightSub = "";
    /** The bottom of the page: this tradition's date, and the next holy day. */
    String line1 = "", line2 = "";
    /** Weekday names either side of the dot (b may be empty). */
    String dayA = "", dayB = "";
    /** Seal drawing: "east", "cross", "star8", "star6", "lotus", "wheel", or "" for none. */
    String seal = "";
    /** Small Islamic-style star pattern printed into the band. */
    boolean pattern;

    private Tradition(String id) {
        this.id = id;
    }

    static final String[] EN_MONTH = WidgetPage.EN_MONTH;
    static final String[] EN_MON3 = {"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"};
    static final String[] EN_DOW = WidgetPage.EN_DOW;

    static boolean known(String id) {
        return id != null && id.matches("east|simple|christian|islamic|hebrew|hindu|buddhist");
    }

    /** The style for `id` on the day `k`. Unknown ids fall back to the original (east). */
    static Tradition of(String id, Calendar k, int red, int redDark, int onRed, int indigo) {
        if (!known(id)) id = "east";
        Tradition t = new Tradition(id);
        int y = k.get(Calendar.YEAR), m = k.get(Calendar.MONTH), d = k.get(Calendar.DAY_OF_MONTH), dow = k.get(Calendar.DAY_OF_WEEK) - 1;
        t.onBand = 0xFFFBF3EA;
        switch (id) {
            case "simple":
                t.band = 0xFF2E2A26;
                t.bandDark = 0xFF1E1B18;
                t.holy = red;
                t.holyDow = 0;
                t.title = EN_MONTH[m];
                t.sub = String.valueOf(y);
                t.dayA = EN_DOW[dow];
                t.line1 = "Week " + k.get(Calendar.WEEK_OF_YEAR);
                t.line2 = "Day " + k.get(Calendar.DAY_OF_YEAR) + " of " + k.getActualMaximum(Calendar.DAY_OF_YEAR);
                break;
            case "christian": {
                String[] season = season(k);
                t.band = Integer.parseInt(season[1], 16) | 0xFF000000;
                t.bandDark = WidgetPageShade.shade(t.band, 0.78f);
                t.holy = t.band;
                t.holyDow = 0;
                t.title = EN_MONTH[m];
                t.sub = season[0];
                t.right = "AD " + y;
                t.rightSub = "Sunday cycle " + lectionary(k);
                t.dayA = EN_DOW[dow];
                t.dayB = feastOn(y, m, d) != null ? feastOn(y, m, d) : season[0];
                String today = feastOn(y, m, d);
                t.line1 = today != null ? today : season[2];
                t.line2 = nextFeast(k);
                t.seal = "cross";
                break;
            }
            case "islamic": {
                IslamicCalendar h = new IslamicCalendar(ULocale.ROOT);
                h.setCalculationType(IslamicCalendar.CalculationType.ISLAMIC_UMALQURA);
                h.setTimeInMillis(k.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH), hy = h.get(Calendar.YEAR);
                t.band = 0xFF1E5B46;
                t.bandDark = 0xFF143F31;
                t.holy = 0xFF1E5B46;
                t.holyDow = 5;
                t.title = HIJRI_AR[hm];
                t.sub = HIJRI_EN[hm] + " · " + EN_MONTH[m];
                t.right = arabicDigits(hy) + " هـ";
                t.rightSub = "AH " + hy;
                t.dayA = AR_DOW[dow];
                t.dayB = EN_DOW[dow];
                String f = hijriFeast(hm, hd);
                t.line1 = arabicDigits(hd) + " " + HIJRI_AR[hm] + " " + arabicDigits(hy);
                t.line2 = f != null ? f : nextHijriFeast(k);
                t.seal = "star8";
                t.pattern = true;
                break;
            }
            case "hebrew": {
                HebrewCalendar h = new HebrewCalendar();
                h.setTimeInMillis(k.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH), hy = h.get(Calendar.YEAR);
                boolean leap = isHebrewLeap(hy);
                t.band = 0xFF23406E;
                t.bandDark = 0xFF172C4E;
                t.holy = 0xFF23406E;
                t.holyDow = 6;
                t.title = hebrewMonth(hm, leap);
                t.sub = hebrewMonthEn(hm, leap) + " · " + EN_MONTH[m];
                t.right = gematria(hy % 1000, true);
                t.rightSub = String.valueOf(hy);
                t.dayA = HE_DOW[dow];
                t.dayB = dow == 6 ? "Shabbat" : EN_DOW[dow];
                String f = hebrewFeast(hm, hd);
                t.line1 = gematria(hd, false) + " " + hebrewMonth(hm, leap) + " " + hy;
                t.line2 = f != null ? f : nextHebrewFeast(k);
                t.seal = "star6";
                break;
            }
            case "hindu": {
                IndianCalendar h = new IndianCalendar();
                h.setTimeInMillis(k.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH), hy = h.get(Calendar.YEAR);
                t.band = 0xFFB8561D;
                t.bandDark = 0xFF8C3F14;
                t.holy = 0xFF8C3F14;
                t.holyDow = 0;
                t.title = SAKA_HI[hm];
                t.sub = SAKA_EN[hm] + " · " + EN_MONTH[m];
                t.right = "शक " + devaDigits(hy);
                t.rightSub = "Saka " + hy;
                t.dayA = HI_DOW[dow];
                t.dayB = EN_DOW[dow];
                t.line1 = devaDigits(hd) + " " + SAKA_HI[hm] + " " + devaDigits(hy);
                String f = hinduFeast(m, d, hm, hd);
                t.line2 = f != null ? f : "Festivals follow your local panchang";
                t.seal = "lotus";
                break;
            }
            case "buddhist": {
                BuddhistCalendar b = new BuddhistCalendar();
                b.setTimeInMillis(k.getTimeInMillis());
                int be = b.get(Calendar.YEAR);
                String phase = moonPhaseOn(k);
                t.band = 0xFF7B2D26;
                t.bandDark = 0xFF5A1F1A;
                t.holy = 0xFF7B2D26;
                t.title = EN_MONTH[m];
                t.sub = moonAge(k);
                t.right = "BE " + be;
                t.rightSub = "Buddhist Era";
                t.dayA = EN_DOW[dow];
                t.dayB = phase != null ? "Uposatha" : "";
                t.line1 = phase != null ? phase + " · Uposatha" : moonAge(k);
                t.line2 = nextUposatha(k);
                t.seal = "wheel";
                break;
            }
            default: // east: the original Japanese/Chinese desk calendar
                t.band = red;
                t.bandDark = redDark;
                t.onBand = onRed;
                t.holy = red;
                t.holyDow = 0;
                t.seal = "east";
        }
        return t;
    }

    /** Small label under a day number in the month view, and whether it's a holy day. Null = nothing. */
    static Object[] cell(String id, Calendar day) {
        int y = day.get(Calendar.YEAR), m = day.get(Calendar.MONTH), d = day.get(Calendar.DAY_OF_MONTH);
        switch (id == null ? "" : id) {
            case "simple":
                return null;
            case "christian": {
                String f = feastOn(y, m, d);
                return f != null ? new Object[] {shortFeast(f), true} : null;
            }
            case "islamic": {
                IslamicCalendar h = new IslamicCalendar(ULocale.ROOT);
                h.setCalculationType(IslamicCalendar.CalculationType.ISLAMIC_UMALQURA);
                h.setTimeInMillis(day.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH);
                String f = hijriFeast(hm, hd);
                if (f != null) return new Object[] {shortFeast(f), true};
                return new Object[] {hd == 1 ? HIJRI_AR[hm] : arabicDigits(hd), false};
            }
            case "hebrew": {
                HebrewCalendar h = new HebrewCalendar();
                h.setTimeInMillis(day.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH);
                String f = hebrewFeast(hm, hd);
                if (f != null) return new Object[] {shortFeast(f), true};
                return new Object[] {hd == 1 ? hebrewMonth(hm, isHebrewLeap(h.get(Calendar.YEAR))) : gematria(hd, false), false};
            }
            case "hindu": {
                IndianCalendar h = new IndianCalendar();
                h.setTimeInMillis(day.getTimeInMillis());
                int hm = h.get(Calendar.MONTH), hd = h.get(Calendar.DAY_OF_MONTH);
                String f = hinduFeast(m, d, hm, hd);
                if (f != null) return new Object[] {shortFeast(f), true};
                return new Object[] {hd == 1 ? SAKA_HI[hm] : devaDigits(hd), false};
            }
            case "buddhist": {
                String p = moonPhaseOn(day);
                if (p == null) return null;
                return new Object[] {p.startsWith("Full") ? "○" : p.startsWith("New") ? "●" : p.startsWith("First") ? "◐" : "◑", p.startsWith("Full") || p.startsWith("New")};
            }
            default:
                return null; // east draws its own lunar labels
        }
    }

    /** Weekday header letters for the month view. */
    static String dowShort(String id, int dow) {
        switch (id == null ? "" : id) {
            case "islamic":
            case "hebrew":
            case "hindu":
            case "christian":
            case "buddhist":
            case "simple":
                return new String[] {"S", "M", "T", "W", "T", "F", "S"}[dow];
            default:
                return WidgetPage.JP_DOW[dow];
        }
    }

    /* ---------- Islamic (Hijri, Umm al-Qura) ---------- */

    static final String[] HIJRI_AR = {"محرم", "صفر", "ربيع الأول", "ربيع الآخر", "جمادى الأولى", "جمادى الآخرة", "رجب", "شعبان", "رمضان", "شوال", "ذو القعدة", "ذو الحجة"};
    static final String[] HIJRI_EN = {"Muharram", "Safar", "Rabi al-Awwal", "Rabi al-Akhir", "Jumada al-Ula", "Jumada al-Akhirah", "Rajab", "Shaban", "Ramadan", "Shawwal", "Dhu al-Qadah", "Dhu al-Hijjah"};
    static final String[] AR_DOW = {"الأحد", "الإثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت"};

    static String hijriFeast(int hm, int hd) {
        if (hm == 0 && hd == 1) return "Islamic New Year";
        if (hm == 8 && hd == 1) return "Ramadan begins";
        if (hm == 9 && hd == 1) return "Eid al-Fitr";
        if (hm == 11 && hd == 9) return "Day of Arafah";
        if (hm == 11 && hd == 10) return "Eid al-Adha";
        return null;
    }

    static String nextHijriFeast(Calendar from) {
        IslamicCalendar h = new IslamicCalendar(ULocale.ROOT);
        h.setCalculationType(IslamicCalendar.CalculationType.ISLAMIC_UMALQURA);
        return nextBy(from, day -> {
            h.setTimeInMillis(day.getTimeInMillis());
            return hijriFeast(h.get(Calendar.MONTH), h.get(Calendar.DAY_OF_MONTH));
        });
    }

    static String arabicDigits(int n) {
        return digits(n, '٠');
    }

    /* ---------- Hebrew ---------- */

    static final String[] HE_DOW = {"יום ראשון", "יום שני", "יום שלישי", "יום רביעי", "יום חמישי", "יום שישי", "שבת"};

    static boolean isHebrewLeap(int y) {
        return ((7 * y + 1) % 19) < 7;
    }

    static String hebrewMonth(int hm, boolean leap) {
        String[] he = {"תשרי", "חשוון", "כסלו", "טבת", "שבט", "אדר א׳", "אדר", "ניסן", "אייר", "סיוון", "תמוז", "אב", "אלול"};
        if (hm == 6 && leap) return "אדר ב׳";
        return he[hm];
    }

    static String hebrewMonthEn(int hm, boolean leap) {
        String[] en = {"Tishrei", "Cheshvan", "Kislev", "Tevet", "Shevat", "Adar I", "Adar", "Nisan", "Iyar", "Sivan", "Tammuz", "Av", "Elul"};
        if (hm == 6 && leap) return "Adar II";
        return en[hm];
    }

    static String hebrewFeast(int hm, int hd) {
        if (hm == HebrewCalendar.TISHRI && (hd == 1 || hd == 2)) return "Rosh Hashanah";
        if (hm == HebrewCalendar.TISHRI && hd == 10) return "Yom Kippur";
        if (hm == HebrewCalendar.TISHRI && hd == 15) return "Sukkot";
        if (hm == HebrewCalendar.TISHRI && hd == 22) return "Shemini Atzeret";
        if (hm == HebrewCalendar.KISLEV && hd == 25) return "Hanukkah";
        if (hm == HebrewCalendar.SHEVAT && hd == 15) return "Tu BiShvat";
        if (hm == HebrewCalendar.ADAR && hd == 14) return "Purim";
        if (hm == HebrewCalendar.NISAN && hd == 15) return "Passover";
        if (hm == HebrewCalendar.SIVAN && hd == 6) return "Shavuot";
        return null;
    }

    static String nextHebrewFeast(Calendar from) {
        HebrewCalendar h = new HebrewCalendar();
        return nextBy(from, day -> {
            h.setTimeInMillis(day.getTimeInMillis());
            return hebrewFeast(h.get(Calendar.MONTH), h.get(Calendar.DAY_OF_MONTH));
        });
    }

    /** Hebrew numerals: 15 = ט״ו, 16 = ט״ז, 787 = תשפ״ז. */
    static String gematria(int n, boolean year) {
        String[] ones = {"", "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט"};
        String[] tens = {"", "י", "כ", "ל", "מ", "נ", "ס", "ע", "פ", "צ"};
        String[] hundreds = {"", "ק", "ר", "ש", "ת", "תק", "תר", "תש", "תת", "תתק"};
        StringBuilder s = new StringBuilder(hundreds[(n / 100) % 10]);
        int r = n % 100;
        if (r == 15) s.append("טו");
        else if (r == 16) s.append("טז");
        else s.append(tens[r / 10]).append(ones[r % 10]);
        String out = s.toString();
        if (out.length() == 1) return out + "׳";
        return out.substring(0, out.length() - 1) + "״" + out.substring(out.length() - 1);
    }

    /* ---------- Hindu (Indian national calendar, Saka era) ---------- */

    static final String[] SAKA_HI = {"चैत्र", "वैशाख", "ज्येष्ठ", "आषाढ़", "श्रावण", "भाद्रपद", "आश्विन", "कार्तिक", "अग्रहायण", "पौष", "माघ", "फाल्गुन"};
    static final String[] SAKA_EN = {"Chaitra", "Vaishakha", "Jyeshtha", "Ashadha", "Shravana", "Bhadrapada", "Ashvin", "Kartika", "Agrahayana", "Pausha", "Magha", "Phalguna"};
    static final String[] HI_DOW = {"रविवार", "सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार"};

    /** Only the festivals fixed to the sun; the moon-based ones depend on the local panchang. */
    static String hinduFeast(int m, int d, int hm, int hd) {
        if (hm == 0 && hd == 1) return "Saka New Year";
        if (m == Calendar.JANUARY && d == 14) return "Makar Sankranti";
        return null;
    }

    static String devaDigits(int n) {
        return digits(n, '०');
    }

    /* ---------- Christian (Western liturgical year) ---------- */

    /** Easter Sunday (Gregorian, Western) as [month 0-based, day]. */
    static int[] easter(int y) {
        int a = y % 19, b = y / 100, c = y % 100, d = b / 4, e = b % 4, f = (b + 8) / 25, g = (b - f + 1) / 3;
        int h = (19 * a + b - d - g + 15) % 30, i = c / 4, k = c % 4, l = (32 + 2 * e + 2 * i - h - k) % 7, m = (a + 11 * h + 22 * l) / 451;
        int month = (h + l - 7 * m + 114) / 31, day = ((h + l - 7 * m + 114) % 31) + 1;
        return new int[] {month - 1, day};
    }

    private static long dayNum(int y, int m, int d) {
        Calendar c = Calendar.getInstance();
        c.clear();
        c.set(y, m, d, 12, 0, 0);
        return Math.round(c.getTimeInMillis() / 86400000.0);
    }

    /** First Sunday of Advent: the fourth Sunday before Christmas. */
    static long adventStart(int y) {
        Calendar c = Calendar.getInstance();
        c.clear();
        c.set(y, Calendar.DECEMBER, 24, 12, 0, 0);
        while (c.get(Calendar.DAY_OF_WEEK) != Calendar.SUNDAY) c.add(Calendar.DAY_OF_MONTH, -1);
        c.add(Calendar.DAY_OF_MONTH, -21);
        return Math.round(c.getTimeInMillis() / 86400000.0);
    }

    /** [season name, band colour hex, longer description]. */
    static String[] season(Calendar k) {
        int y = k.get(Calendar.YEAR);
        long t = dayNum(y, k.get(Calendar.MONTH), k.get(Calendar.DAY_OF_MONTH));
        int[] e = easter(y);
        long easter = dayNum(y, e[0], e[1]);
        long ash = easter - 46, pentecost = easter + 49, advent = adventStart(y), christmas = dayNum(y, Calendar.DECEMBER, 25);
        long baptism = dayNum(y, Calendar.JANUARY, 7);
        Calendar bc = Calendar.getInstance();
        bc.setTimeInMillis(baptism * 86400000L);
        while (bc.get(Calendar.DAY_OF_WEEK) != Calendar.SUNDAY) bc.add(Calendar.DAY_OF_MONTH, 1);
        long bap = Math.round(bc.getTimeInMillis() / 86400000.0);
        if (t >= christmas || t <= bap) return new String[] {"Christmas", "8E6B22", "Christmastide"};
        if (t >= advent) return new String[] {"Advent", "5A3D78", "Week " + ((t - advent) / 7 + 1) + " of Advent"};
        if (t == pentecost) return new String[] {"Pentecost", "9E2A22", "Pentecost"};
        if (t >= easter && t < pentecost) return new String[] {"Easter", "8E6B22", "Week " + ((t - easter) / 7 + 1) + " of Easter"};
        if (t == easter - 2) return new String[] {"Good Friday", "9E2A22", "Good Friday"};
        if (t >= ash && t < easter) return new String[] {t >= easter - 7 ? "Holy Week" : "Lent", "5A3D78", t >= easter - 7 ? "Holy Week" : "Week " + Math.max(1, (t - (ash + 4)) / 7 + 1) + " of Lent"};
        return new String[] {"Ordinary Time", "3D6A4A", "Ordinary Time"};
    }

    /** Sunday lectionary cycle (A, B or C) of the liturgical year containing this day. */
    static String lectionary(Calendar k) {
        int y = k.get(Calendar.YEAR);
        long t = dayNum(y, k.get(Calendar.MONTH), k.get(Calendar.DAY_OF_MONTH));
        int end = t >= adventStart(y) ? y + 1 : y;
        return new String[] {"C", "A", "B"}[end % 3];
    }

    static String feastOn(int y, int m, int d) {
        long t = dayNum(y, m, d);
        int[] e = easter(y);
        long easter = dayNum(y, e[0], e[1]);
        if (m == Calendar.DECEMBER && d == 25) return "Christmas Day";
        if (m == Calendar.JANUARY && d == 6) return "Epiphany";
        if (m == Calendar.NOVEMBER && d == 1) return "All Saints";
        if (t == easter - 46) return "Ash Wednesday";
        if (t == easter - 7) return "Palm Sunday";
        if (t == easter - 2) return "Good Friday";
        if (t == easter) return "Easter Sunday";
        if (t == easter + 39) return "Ascension";
        if (t == easter + 49) return "Pentecost";
        if (t == adventStart(y)) return "Advent Sunday";
        return null;
    }

    static String nextFeast(Calendar from) {
        return nextBy(from, day -> feastOn(day.get(Calendar.YEAR), day.get(Calendar.MONTH), day.get(Calendar.DAY_OF_MONTH)));
    }

    /* ---------- Buddhist (moon days) ---------- */

    static final double SYNODIC = 29.530588853;

    /** Moon age in days at a moment (0 = new moon), from the mean new moon of 6 Jan 2000 18:14 UTC. */
    static double age(long ms) {
        double days = (ms - 947182440000L) / 86400000.0;
        double a = days % SYNODIC;
        return a < 0 ? a + SYNODIC : a;
    }

    /** The moon phase that falls on this local day, or null. */
    static String moonPhaseOn(Calendar day) {
        Calendar c = (Calendar) day.clone();
        c.set(Calendar.HOUR_OF_DAY, 0);
        c.set(Calendar.MINUTE, 0);
        c.set(Calendar.SECOND, 0);
        double a0 = age(c.getTimeInMillis()), a1 = a0 + 1;
        String[] names = {"New moon", "First quarter", "Full moon", "Last quarter"};
        for (int i = 0; i <= 4; i++) {
            double target = i * SYNODIC / 4;
            if (target >= a0 && target < a1) return names[i % 4];
        }
        return null;
    }

    static String moonAge(Calendar k) {
        double a = age(k.getTimeInMillis());
        int day = (int) Math.floor(a) + 1;
        return (a < SYNODIC / 2 ? "Waxing moon" : "Waning moon") + " · day " + day;
    }

    static String nextUposatha(Calendar from) {
        return nextBy(from, day -> {
            String p = moonPhaseOn(day);
            return p != null && (p.startsWith("Full") || p.startsWith("New")) ? p + " · Uposatha" : null;
        });
    }

    /* ---------- shared ---------- */

    interface DayRule {
        String on(Calendar day);
    }

    /** "Easter Sunday · 4 Apr": the next day within a year (after today) that has a label. */
    static String nextBy(Calendar from, DayRule rule) {
        Calendar c = (Calendar) from.clone();
        c.set(Calendar.HOUR_OF_DAY, 12);
        for (int i = 1; i <= 400; i++) {
            c.add(Calendar.DAY_OF_MONTH, 1);
            String s = rule.on(c);
            if (s != null) return s + " · " + c.get(Calendar.DAY_OF_MONTH) + " " + EN_MON3[c.get(Calendar.MONTH)];
        }
        return "";
    }

    static String shortFeast(String f) {
        switch (f) {
            case "Christmas Day":
                return "Christmas";
            case "Ash Wednesday":
                return "Ash Wed";
            case "Easter Sunday":
                return "Easter";
            case "Advent Sunday":
                return "Advent";
            case "Islamic New Year":
                return "New Year";
            case "Ramadan begins":
                return "Ramadan";
            case "Day of Arafah":
                return "Arafah";
            case "Rosh Hashanah":
                return "Rosh Hash.";
            case "Shemini Atzeret":
                return "Shemini";
            case "Saka New Year":
                return "New Year";
            case "Makar Sankranti":
                return "Sankranti";
            default:
                return f;
        }
    }

    static String digits(int n, char zero) {
        String s = String.valueOf(n);
        StringBuilder b = new StringBuilder();
        for (char ch : s.toCharArray()) b.append((char) (zero + (ch - '0')));
        return b.toString();
    }

    static String lower(String s) {
        return s.toLowerCase(Locale.ROOT);
    }
}

/** Colour helper shared with WidgetPage. */
final class WidgetPageShade {
    static int shade(int c, float f) {
        int r = Math.round(((c >> 16) & 0xFF) * f), g = Math.round(((c >> 8) & 0xFF) * f), b = Math.round((c & 0xFF) * f);
        return 0xFF000000 | (r << 16) | (g << 8) | b;
    }
}
