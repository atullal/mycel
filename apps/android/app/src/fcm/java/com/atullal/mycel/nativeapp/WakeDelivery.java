package com.atullal.mycel.nativeapp;

import android.app.job.JobInfo;
import android.app.job.JobScheduler;
import android.content.ComponentName;
import android.content.Context;
import android.content.SharedPreferences;

import com.google.android.gms.tasks.Tasks;
import com.google.firebase.FirebaseApp;
import com.google.firebase.FirebaseOptions;
import com.google.firebase.messaging.FirebaseMessaging;

import org.json.JSONObject;

import java.util.concurrent.TimeUnit;
import java.util.function.Consumer;

final class WakeDelivery {
    static final int JOB = 42733;

    static boolean receives() {
        return true;
    }

    /** The wake service's host name, from the HTTPS address set when the app was built. */
    static String host() {
        String host = android.net.Uri.parse(BuildConfig.WAKE_ENDPOINT).getHost();
        return host == null ? BuildConfig.WAKE_ENDPOINT : host;
    }

    static boolean available() {
        return true;
    }

    private static SharedPreferences prefs(Context c) {
        return c.getSharedPreferences("wake-delivery", Context.MODE_PRIVATE);
    }

    static boolean enabled(Context c) {
        return prefs(c).getBoolean("enabled", false);
    }

    static synchronized void init(Context context) {
        if (!FirebaseApp.getApps(context).isEmpty()) return;
        FirebaseOptions options =
                new FirebaseOptions.Builder()
                        .setApplicationId(BuildConfig.FIREBASE_APP_ID)
                        .setApiKey(BuildConfig.FIREBASE_API_KEY)
                        .setProjectId(BuildConfig.FIREBASE_PROJECT_ID)
                        .setGcmSenderId(BuildConfig.FIREBASE_SENDER_ID)
                        .build();
        FirebaseApp.initializeApp(context, options);
    }

    static void set(Context ctx, boolean on, Consumer<String> result) {
        Context app = ctx.getApplicationContext();
        SharedPreferences state = prefs(app);
        if (on) {
            state.edit()
                    .putBoolean("enabled", true)
                    .putString("owner", Core.profileId())
                    .remove("disablePending")
                    .commit();
            init(app);
            enqueue(app);
            result.accept("Wake registration requested");
        } else {
            state.edit()
                    .putBoolean("enabled", false)
                    .putBoolean("disablePending", true)
                    .remove("challenge")
                    .commit();
            enqueue(app);
            result.accept("Background wakeups disabled");
        }
    }

    static void received(Context c, String challenge) {
        if (!enabled(c)) return;
        if (challenge != null) {
            if (!challenge.matches("[0-9a-fA-F]{64}")) return;
            prefs(c).edit()
                    .putString("challenge", challenge)
                    .putLong("challengeTime", System.currentTimeMillis())
                    .commit();
        } else prefs(c).edit().putLong("sync", System.currentTimeMillis()).commit();
        enqueue(c);
    }

    static void enqueue(Context c) {
        JobScheduler jobs = c.getSystemService(JobScheduler.class);
        JobInfo.Builder b =
                new JobInfo.Builder(JOB, new ComponentName(c, WakeJob.class))
                        .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                        .setPersisted(true)
                        .setBackoffCriteria(30000, JobInfo.BACKOFF_POLICY_EXPONENTIAL);
        jobs.schedule(b.build());
    }

    static void work(Context c) throws Exception {
        SharedPreferences state = prefs(c);
        Core.ensureOpen(c);
        JSONObject network = (JSONObject) Core.run("network_status", Core.args());
        if (!"internet".equals(network.optString("mode"))
                || !"internet".equals(network.optString("nextMode"))) return;
        if (enabled(c) && !Core.profileId().equals(state.getString("owner", ""))) {
            state.edit()
                    .putBoolean("enabled", false)
                    .putBoolean("disablePending", true)
                    .remove("challenge")
                    .commit();
        }
        if (!enabled(c)) {
            if (state.getBoolean("disablePending", false)) {
                Core.run("wake_disable", Core.args());
                init(c);
                FirebaseMessaging.getInstance().setAutoInitEnabled(false);
                Tasks.await(FirebaseMessaging.getInstance().deleteToken(), 20, TimeUnit.SECONDS);
                state.edit().remove("disablePending").remove("tokenDigest").apply();
            }
            return;
        }
        init(c);
        String token =
                Tasks.await(FirebaseMessaging.getInstance().getToken(), 20, TimeUnit.SECONDS);
        if (!enabled(c)) return;
        String digest =
                android.util.Base64.encodeToString(
                        java.security.MessageDigest.getInstance("SHA-256")
                                .digest(token.getBytes(java.nio.charset.StandardCharsets.UTF_8)),
                        android.util.Base64.NO_WRAP);
        JSONObject registration = (JSONObject) Core.run("wake_status", Core.args());
        if (!digest.equals(state.getString("tokenDigest", null))
                || !registration.optBoolean("enabled")) {
            Core.run(
                    "wake_register",
                    Core.args(
                            "endpoint",
                            BuildConfig.WAKE_ENDPOINT,
                            "platform",
                            "fcm",
                            "token",
                            token));
            state.edit().putString("tokenDigest", digest).commit();
        }
        if (!enabled(c)) return;
        String challenge = state.getString("challenge", null);
        if (challenge != null) {
            if (System.currentTimeMillis() - state.getLong("challengeTime", 0) < 600_000L)
                Core.run("wake_confirm", Core.args("challenge", challenge));
            if (challenge.equals(state.getString("challenge", null)))
                state.edit().remove("challenge").commit();
        }
        NativeEvents.get(c);
        long when = state.getLong("sync", 0);
        if (when != 0) {
            Core.run("sync_now", Core.args());
            if (state.getLong("sync", 0) == when) state.edit().remove("sync").commit();
        }
    }
}
