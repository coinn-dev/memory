package app.memory.notes;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/** The page's side of crash reports (startup steps, JS errors, safe mode), plus the share sheet. */
@CapacitorPlugin(name = "Diag")
public class DiagPlugin extends Plugin {

    @PluginMethod
    public void start(PluginCall call) {
        try {
            CrashReport.mark(getContext(), "page started");
            JSObject o = new JSObject();
            o.put("safe", CrashReport.safeMode(getContext()));
            call.resolve(o);
        } catch (Throwable e) {
            call.reject(String.valueOf(e));
        }
    }

    /** Android's share sheet with some text (e.g. all notes exported as text). */
    @PluginMethod
    public void share(PluginCall call) {
        try {
            android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_SEND)
                .setType("text/plain")
                .putExtra(android.content.Intent.EXTRA_TEXT, call.getString("text", ""))
                .putExtra(android.content.Intent.EXTRA_SUBJECT, call.getString("title", "Memory notes"));
            android.content.Intent chooser = android.content.Intent.createChooser(i, "Save or send your notes");
            chooser.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK);
            getContext().startActivity(chooser);
            call.resolve();
        } catch (Throwable e) {
            call.reject(String.valueOf(e));
        }
    }

    /** Share sheet with a file (base64): a zip of Markdown notes, a backup… Saved to Files, Drive, email. */
    @PluginMethod
    public void shareFile(PluginCall call) {
        try {
            String name = call.getString("name", "memory.bin").replaceAll("[^A-Za-z0-9._-]", "_");
            byte[] data = android.util.Base64.decode(call.getString("data", ""), android.util.Base64.DEFAULT);
            java.io.File dir = new java.io.File(getContext().getCacheDir(), "exports");
            dir.mkdirs();
            java.io.File[] old = dir.listFiles();
            if (old != null) for (java.io.File f : old) f.delete();
            java.io.File f = new java.io.File(dir, name);
            try (java.io.FileOutputStream o = new java.io.FileOutputStream(f)) {
                o.write(data);
            }
            android.net.Uri u = androidx.core.content.FileProvider.getUriForFile(getContext(), getContext().getPackageName() + ".exports", f);
            android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_SEND)
                .setType(call.getString("mime", "application/octet-stream"))
                .putExtra(android.content.Intent.EXTRA_STREAM, u)
                .addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION);
            android.content.Intent chooser = android.content.Intent.createChooser(i, "Save or send");
            chooser.addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK | android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION);
            getContext().startActivity(chooser);
            call.resolve();
        } catch (Throwable e) {
            call.reject(String.valueOf(e));
        }
    }

    @PluginMethod
    public void mark(PluginCall call) {
        try {
            String s = call.getString("s", "?");
            CrashReport.mark(getContext(), s);
            if ("ready".equals(s)) CrashReport.ready(getContext());
            call.resolve();
        } catch (Throwable e) {
            call.reject(String.valueOf(e));
        }
    }
}
