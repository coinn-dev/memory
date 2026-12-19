package app.memory.notes;

import android.app.Activity;
import android.app.PendingIntent;

import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.IntentSenderRequest;
import androidx.activity.result.contract.ActivityResultContracts;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import com.google.android.gms.auth.api.identity.AuthorizationRequest;
import com.google.android.gms.auth.api.identity.AuthorizationResult;
import com.google.android.gms.auth.api.identity.Identity;
import com.google.android.gms.common.api.ApiException;
import com.google.android.gms.common.api.Scope;

import java.util.Collections;

/**
 * "Sign in with Google" for sync: asks for access to Memory's own hidden folder in the person's Drive
 * (drive.appdata, nothing else) using Google's account sheet, and hands back short-lived access tokens.
 * Once allowed, later calls renew the token silently.
 */
@CapacitorPlugin(name = "GoogleAuth")
public class GoogleAuthPlugin extends Plugin {
    static final String SCOPE = "https://www.googleapis.com/auth/drive.appdata";

    private ActivityResultLauncher<IntentSenderRequest> launcher;
    private PluginCall pending;
    private boolean sheetOpen; // Google's account sheet is showing for `pending`

    @Override
    public void load() {
        try {
        launcher = getActivity().registerForActivityResult(new ActivityResultContracts.StartIntentSenderForResult(), res -> {
            PluginCall c = take();
            if (c == null) return;
            try {
                if (res.getResultCode() != Activity.RESULT_OK || res.getData() == null) {
                    c.reject("Sign-in was cancelled");
                    return;
                }
                AuthorizationResult r = Identity.getAuthorizationClient(getContext()).getAuthorizationResultFromIntent(res.getData());
                done(c, r);
            } catch (Throwable e) {
                c.reject(explain(e));
            }
        });
        } catch (Throwable e) {
            launcher = null; // too late to register here: fall back to the plain activity result + resume check
        }
    }

    @PluginMethod
    public void authorize(PluginCall call) {
        final boolean interactive = Boolean.TRUE.equals(call.getBoolean("interactive", false));
        CrashReport.mark(getContext(), interactive ? "google sign-in" : "google token");
        try {
            AuthorizationRequest req = AuthorizationRequest.builder().setRequestedScopes(Collections.singletonList(new Scope(SCOPE))).build();
            Identity.getAuthorizationClient(getActivity())
                .authorize(req)
                .addOnSuccessListener(r -> {
                    try {
                        if (r.hasResolution()) {
                            if (!interactive) {
                                call.reject("Needs sign-in");
                                return;
                            }
                            PendingIntent pi = r.getPendingIntent();
                            if (pi == null) {
                                call.reject("Google didn't offer a sign-in screen");
                                return;
                            }
                            PluginCall old = take();
                            if (old != null) old.reject("Sign-in was replaced");
                            pending = call;
                            sheetOpen = true;
                            CrashReport.mark(getContext(), "google sheet");
                            if (launcher != null) launcher.launch(new IntentSenderRequest.Builder(pi.getIntentSender()).build());
                            else getActivity().startIntentSenderForResult(pi.getIntentSender(), 7311, null, 0, 0, 0);
                        } else {
                            done(call, r);
                        }
                    } catch (Throwable e) {
                        call.reject(explain(e));
                    }
                })
                .addOnFailureListener(e -> call.reject(explain(e)));
        } catch (Throwable e) {
            call.reject(explain(e));
        }
    }

    private synchronized PluginCall take() {
        PluginCall c = pending;
        pending = null;
        sheetOpen = false;
        return c;
    }

    /**
     * Back from Google's sheet. The sheet's own answer doesn't always find its way back (Android can
     * rebuild the screen meanwhile), so ask Google again, quietly: if access was allowed it now comes
     * straight back; if not, the person closed the sheet. Either way "Signing in…" never hangs.
     */
    @Override
    protected void handleOnResume() {
        super.handleOnResume();
        if (pending == null || !sheetOpen) return;
        new android.os.Handler(android.os.Looper.getMainLooper()).postDelayed(() -> {
            if (pending == null) return; // the sheet's answer arrived first
            try {
                AuthorizationRequest req = AuthorizationRequest.builder().setRequestedScopes(Collections.singletonList(new Scope(SCOPE))).build();
                Identity.getAuthorizationClient(getActivity())
                    .authorize(req)
                    .addOnSuccessListener(r -> {
                        PluginCall c = take();
                        if (c == null) return;
                        if (r.hasResolution()) c.reject("Sign-in was cancelled");
                        else done(c, r);
                    })
                    .addOnFailureListener(e -> {
                        PluginCall c = take();
                        if (c != null) c.reject(explain(e));
                    });
            } catch (Throwable e) {
                PluginCall c = take();
                if (c != null) c.reject(explain(e));
            }
        }, 1500);
    }

    /** Nothing to clear on the device: the app revokes the token with Google and forgets it. */
    @PluginMethod
    public void signOut(PluginCall call) {
        call.resolve();
    }

    private static void done(PluginCall c, AuthorizationResult r) {
        String t = r.getAccessToken();
        if (t == null || t.isEmpty()) {
            c.reject("Google gave no access");
            return;
        }
        JSObject o = new JSObject();
        o.put("accessToken", t);
        c.resolve(o);
    }

    private static String explain(Throwable e) {
        if (e instanceof ApiException) {
            int code = ((ApiException) e).getStatusCode();
            if (code == 10) return "Google doesn't recognise this copy of Memory yet (its Android sign-in key isn't registered).";
            if (code == 7) return "No connection to Google right now.";
            if (code == 12501 || code == 16) return "Sign-in was cancelled";
            return "Google error " + code;
        }
        return String.valueOf(e.getMessage());
    }
}
