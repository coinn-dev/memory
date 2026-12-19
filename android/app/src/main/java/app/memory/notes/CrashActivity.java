package app.memory.notes;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.os.Bundle;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

/** Runs in its own process, so it still opens when the main app can't. Shows the last crash, ready to copy. */
public class CrashActivity extends Activity {

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        final String report = CrashReport.read(this);
        CrashReport.markSeen(this);

        int ink = Color.parseColor("#26211C"), paper = Color.parseColor("#FBF3EA"), red = Color.parseColor("#C0342A");
        float dp = getResources().getDisplayMetrics().density;
        int pad = Math.round(20 * dp);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(paper);
        root.setPadding(pad, Math.round(48 * dp), pad, pad);
        root.setFitsSystemWindows(true);

        TextView title = new TextView(this);
        title.setText("Memory stopped");
        title.setTextColor(red);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 24);
        title.setTypeface(Typeface.SERIF, Typeface.BOLD);
        root.addView(title);

        TextView body = new TextView(this);
        body.setText("Something went wrong in the app's code. Tap Copy and paste this into your chat with Claude to get it fixed. It doesn't contain any of your notes.");
        body.setTextColor(ink);
        body.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        body.setPadding(0, Math.round(10 * dp), 0, Math.round(14 * dp));
        root.addView(body);

        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.START);
        Button copy = new Button(this);
        copy.setText("Copy");
        copy.setOnClickListener(v -> {
            ClipboardManager cm = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
            if (cm != null) cm.setPrimaryClip(ClipData.newPlainText("Memory crash report", report == null ? "" : report));
            Toast.makeText(this, "Copied", Toast.LENGTH_SHORT).show();
        });
        Button share = new Button(this);
        share.setText("Share");
        share.setOnClickListener(v -> {
            Intent s = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, report == null ? "" : report);
            startActivity(Intent.createChooser(s, "Send crash report"));
        });
        Button open = new Button(this);
        open.setText("Open Memory");
        open.setOnClickListener(v -> {
            startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            finish();
        });
        row.addView(copy);
        row.addView(share);
        row.addView(open);
        root.addView(row);

        ScrollView sv = new ScrollView(this);
        TextView text = new TextView(this);
        text.setText(report == null ? "(No details were saved.)" : report);
        text.setTextColor(ink);
        text.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        text.setTypeface(Typeface.MONOSPACE);
        text.setTextIsSelectable(true);
        text.setPadding(0, Math.round(14 * dp), 0, 0);
        sv.addView(text);
        root.addView(sv, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        setContentView(root);
    }
}
