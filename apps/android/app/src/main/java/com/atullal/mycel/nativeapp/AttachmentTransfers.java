package com.atullal.mycel.nativeapp;

import android.content.SharedPreferences;
import android.os.Handler;
import android.os.Looper;

import java.lang.ref.WeakReference;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** File transfers outlive their screen and never occupy the chat command queue. */
final class AttachmentTransfers {
    private static final Handler main = new Handler(Looper.getMainLooper());
    private static final ExecutorService downloads = Executors.newFixedThreadPool(2);
    private static final ExecutorService control = Executors.newSingleThreadExecutor();
    private static final Map<String, Transfer> active = new HashMap<>();
    private static WeakReference<ChatsActivity> screen = new WeakReference<>(null);

    private static class Transfer {
        volatile boolean paused;
    }

    static void observe(ChatsActivity activity) {
        screen = new WeakReference<>(activity);
    }

    static String label(String blob, String name, SharedPreferences prefs) {
        Transfer transfer = active.get(blob);
        if (transfer != null) return (transfer.paused ? "Pausing · " : "Pause · ") + name;
        return (prefs.getBoolean("paused/" + blob, false) ? "Resume · " : "Download · ") + name;
    }

    static void toggle(String blob, SharedPreferences prefs) {
        Transfer ongoing = active.get(blob);
        if (ongoing != null) {
            if (!ongoing.paused) {
                ongoing.paused = true;
                prefs.edit().putBoolean("paused/" + blob, true).apply();
                requestPause(blob, ongoing);
                changed(null);
            }
            return;
        }
        Transfer next = new Transfer();
        active.put(blob, next);
        prefs.edit().remove("paused/" + blob).apply();
        changed(null);
        downloads.execute(
                () -> {
                    String error = null;
                    boolean complete = false;
                    try {
                        if (!next.paused) {
                            Core.run("fetch_attachment", Core.args("blob", blob));
                            complete = true;
                        }
                    } catch (Exception e) {
                        error = e.getMessage();
                    }
                    String message = error;
                    boolean succeeded = complete;
                    main.post(
                            () -> {
                                active.remove(blob, next);
                                if (succeeded) prefs.edit().remove("paused/" + blob).apply();
                                changed(next.paused ? null : message);
                            });
                });
    }

    private static void requestPause(String blob, Transfer transfer) {
        control.execute(
                () -> {
                    try {
                        Core.run("pause_attachment", Core.args("blob", blob));
                    } catch (Exception e) {
                        main.post(
                                () -> {
                                    if (active.get(blob) == transfer) {
                                        transfer.paused = false;
                                        changed(e.getMessage());
                                    }
                                });
                        return;
                    }
                    // A pause can race the native fetch registration. Stop retrying when this fetch
                    // returns.
                    main.postDelayed(
                            () -> {
                                if (active.get(blob) == transfer && transfer.paused)
                                    requestPause(blob, transfer);
                            },
                            200);
                });
    }

    private static void changed(String error) {
        ChatsActivity app = screen.get();
        if (app != null && !app.isDestroyed()) app.transferChanged(error);
    }
}
