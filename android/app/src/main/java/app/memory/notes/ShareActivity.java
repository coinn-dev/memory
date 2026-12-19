package app.memory.notes;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

/** "Share → Memory" from any app: turns the shared text into a new note (memory://share?text=…). */
public class ShareActivity extends Activity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        try {
            Intent in = getIntent();
            String text = in == null ? null : in.getStringExtra(Intent.EXTRA_TEXT);
            String subject = in == null ? null : in.getStringExtra(Intent.EXTRA_SUBJECT);
            if (text == null) text = "";
            if (subject != null && !subject.isEmpty() && !text.startsWith(subject)) text = subject + "\n" + text;
            Uri u = Uri.parse("memory://share").buildUpon().appendQueryParameter("text", text.length() > 20000 ? text.substring(0, 20000) : text).build();
            startActivity(new Intent(Intent.ACTION_VIEW, u, this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP));
        } catch (Throwable ignored) {
        }
        finish();
    }
}
