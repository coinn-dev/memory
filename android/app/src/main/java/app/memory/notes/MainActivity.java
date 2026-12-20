package app.memory.notes;

import android.content.Intent;
import android.os.Bundle;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebView;
import androidx.activity.EdgeToEdge;
import com.getcapacitor.BridgeActivity;
import com.getcapacitor.WebViewListener;

public class MainActivity extends BridgeActivity {

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        CrashReport.boot(this);
        boolean report = CrashReport.unseen(this);
        if (report) showReport(); // before anything that might fail again
        registerPlugin(WidgetPlugin.class); // home-screen widget bridge
        registerPlugin(GoogleAuthPlugin.class); // "Sign in with Google" for sync
        registerPlugin(DiagPlugin.class); // startup steps for crash reports
        super.onCreate(savedInstanceState);
        CrashReport.mark(this, "screen created" + (CrashReport.safeMode(this) ? " (safe mode)" : ""));
        EdgeToEdge.enable(this);
        followFontSize();
        DiagPlugin.cleanUpdates(this);
        if (report) showReport(); // and in front of the app
        try {
            getBridge().addWebViewListener(new WebViewListener() {
                @Override
                public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail d) {
                    boolean crashed = d != null && d.didCrash();
                    CrashReport.saveNote(
                        MainActivity.this,
                        "Memory stopped: the page engine closed",
                        "Android System WebView, which draws Memory's screens, " + (crashed ? "crashed." : "was closed by Android to free memory.") + (d == null ? "" : " (priority at exit: " + d.rendererPriorityAtExit() + ")"),
                        CrashReport.crumbsNow(MainActivity.this));
                    showReport();
                    finish();
                    return true; // handled: don't take the whole app down
                }
            });
        } catch (Throwable ignored) {
        }
    }

    /** Text follows the phone's font size setting (Settings → Display → Font size). */
    private void followFontSize() {
        try {
            float scale = getResources().getConfiguration().fontScale;
            getBridge().getWebView().getSettings().setTextZoom(Math.round(Math.max(0.85f, Math.min(scale, 2f)) * 100));
        } catch (Throwable ignored) {
        }
    }

    @Override
    public void onResume() {
        super.onResume();
        followFontSize(); // changed while Memory was in the background
    }

    private void showReport() {
        try {
            getApplicationContext().startActivity(new Intent(getApplicationContext(), CrashActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } catch (Throwable ignored) {
        }
    }
}
