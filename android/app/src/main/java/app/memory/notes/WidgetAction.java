package app.memory.notes;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

/**
 * Invisible: a tap on a widget row. memory://toggle ticks an item off right there (the app applies
 * it when it next opens); any other memory:// link opens Memory at that note or day.
 */
public class WidgetAction extends Activity {
    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        try {
            handle();
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "tap failed", e);
        }
        finish();
        overridePendingTransition(0, 0);
    }

    private void handle() {
        Uri u = getIntent().getData();
        if (u != null && "toggle".equals(u.getHost())) {
            String n = u.getQueryParameter("n"), i = u.getQueryParameter("i"), k = u.getQueryParameter("k");
            if (n != null && i != null) {
                WidgetData.toggle(this, n, i, k == null ? "" : k);
                WidgetData.refresh(this);
            }
        } else if (u != null) {
            Intent open = new Intent(Intent.ACTION_VIEW, u, this, MainActivity.class);
            open.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            startActivity(open);
        }
    }
}
