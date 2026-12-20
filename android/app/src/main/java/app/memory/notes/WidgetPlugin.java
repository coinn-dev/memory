package app.memory.notes;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/** The app's side of the widget: hand it fresh data, collect tick-offs made on it. */
@CapacitorPlugin(name = "MemoryWidget")
public class WidgetPlugin extends Plugin {

    @PluginMethod
    public void update(PluginCall call) {
        String data = call.getString("data");
        if (data == null) {
            call.reject("no data");
            return;
        }
        try {
            WidgetData.save(getContext(), data);
            WidgetData.refresh(getContext());
            call.resolve();
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "update failed", e);
            call.reject("widget: " + e);
        }
    }

    /** The desk card as the wallpaper (Chromebooks, tablets): on or off. */
    @PluginMethod
    public void setWallpaper(PluginCall call) {
        try {
            Wallpaper.set(getContext(), Boolean.TRUE.equals(call.getBoolean("on", false)));
            call.resolve();
        } catch (Throwable e) {
            call.reject("wallpaper: " + e);
        }
    }

    @PluginMethod
    public void takeActions(PluginCall call) {
        try {
            JSObject r = new JSObject();
            r.put("actions", WidgetData.takeActions(getContext()));
            call.resolve(r);
        } catch (Throwable e) {
            android.util.Log.e("MemoryWidget", "takeActions failed", e);
            call.reject("widget: " + e);
        }
    }
}
