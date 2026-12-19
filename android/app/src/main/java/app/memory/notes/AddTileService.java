package app.memory.notes;

import android.app.PendingIntent;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.service.quicksettings.TileService;

/** Quick Settings tile: one tap from anywhere opens a new note. */
public class AddTileService extends TileService {
    @Override
    public void onClick() {
        super.onClick();
        Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse("memory://new"), this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            if (Build.VERSION.SDK_INT >= 34) {
                startActivityAndCollapse(PendingIntent.getActivity(this, 5, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
            } else {
                startActivityAndCollapse(i);
            }
        } catch (Throwable ignored) {
        }
    }
}
