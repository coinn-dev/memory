package app.memory.notes;

import android.app.Application;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Process;

import java.io.FileInputStream;
import java.nio.charset.StandardCharsets;

/** Catches a crash anywhere in Memory, keeps the details, and shows them instead of a bare "keeps stopping". */
public class MemoryApp extends Application {

    // As early as an app can: before Android sets up anything else in the process.
    @Override
    protected void attachBaseContext(Context base) {
        super.attachBaseContext(base);
        if (!processName().endsWith(":report")) catchCrashes();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        if (!processName().endsWith(":report")) CrashReport.checkExit(this);
    }

    private void catchCrashes() {
        final Thread.UncaughtExceptionHandler system = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            boolean shown = false;
            try {
                CrashReport.save(this, t, e);
                Intent i = new Intent(this, CrashActivity.class);
                i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                startActivity(i);
                CrashReport.markSeen(this);
                shown = true;
                Thread.sleep(400); // let the report screen's start go through before this process ends
            } catch (Throwable ignored) {
            }
            if (shown) {
                Process.killProcess(Process.myPid());
                System.exit(10);
            } else if (system != null) {
                system.uncaughtException(t, e);
            }
        });
    }

    private String processName() {
        if (Build.VERSION.SDK_INT >= 28) return Application.getProcessName();
        try (FileInputStream in = new FileInputStream("/proc/self/cmdline")) {
            byte[] b = new byte[256];
            int n = in.read(b);
            int end = 0;
            while (end < n && b[end] != 0) end++;
            return new String(b, 0, end, StandardCharsets.UTF_8);
        } catch (Throwable e) {
            return "";
        }
    }
}
