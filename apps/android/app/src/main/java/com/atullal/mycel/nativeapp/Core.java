package com.atullal.mycel.nativeapp;

import org.json.*;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

@androidx.annotation.Keep
final class Core {
    static {
        System.loadLibrary("mycel_native");
    }

    static final ExecutorService worker = Executors.newSingleThreadExecutor();

    static native String open(String directory, android.content.Context applicationContext);

    static native String openWithMode(String directory, android.content.Context applicationContext, String mode);

    static native String call(String command, String args);

    static native long revision();

    /** Stops the node and releases it, so {@link #restart} can open it in the saved network mode. */
    static native String close();

    static native byte[] bleInfo(int psm);

    static native boolean bleEvent(String type, String pid, long channel, byte[] info);

    static native String blePoll();

    static native boolean bleRx(long channel, byte[] bytes);

    static native byte[] bleTx(long channel);

    static native byte[] videoNext(String call);

    static native boolean videoPush(String call, byte[] frame, long number);

    private static volatile String profileId;

    private static java.io.File profileRoot(android.content.Context context) {
        return new java.io.File(context.getNoBackupFilesDir(), "mycel");
    }

    static synchronized boolean needsNetworkChoice(android.content.Context context) {
        return profileId == null && FirstConnection.needsChoice(profileRoot(context));
    }

    static void ensureOpen(android.content.Context context) throws Exception {
        ensureOpen(context, null);
    }

    // Every entry point, including shares, background jobs and notification actions, must
    // respect the first-launch choice. Never start a fresh profile with an implicit default.
    static synchronized void ensureOpen(android.content.Context context, String choice) throws Exception {
        if (profileId != null) return;
        String path = profileRoot(context).getPath();
        if (needsNetworkChoice(context)) {
            if (!FirstConnection.validMode(choice))
                throw new IllegalStateException(context.getString(R.string.connection_required));
            result(openWithMode(path, context.getApplicationContext(), choice));
        } else {
            result(open(path, context.getApplicationContext()));
        }
        profileId = ((JSONObject) run("get_profile", new JSONObject())).getString("id");
    }

    /**
     * Restarts Mycel inside the running app (SCREENS.md 6, Restart Mycel): stops every connection,
     * then opens the same profile again, which reads the network mode chosen in Settings. Phone
     * apps must not quit themselves, so the process stays.
     */
    static synchronized void restart(android.content.Context context) throws Exception {
        result(close());
        result(
                open(
                        new java.io.File(context.getNoBackupFilesDir(), "mycel").getPath(),
                        context.getApplicationContext()));
    }

    static String profileId() {
        return profileId;
    }

    static android.content.SharedPreferences profileSettings(android.content.Context context) {
        if (profileId == null) throw new IllegalStateException("Mycel is still opening");
        return context.getSharedPreferences(
                "chats-" + profileId, android.content.Context.MODE_PRIVATE);
    }

    static Object result(String json) throws Exception {
        JSONObject reply = new JSONObject(json);
        if (reply.has("error")) throw new Exception(reply.getString("error"));
        return reply.get("value");
    }

    static Object run(String command, JSONObject args) throws Exception {
        return result(call(command, args.toString()));
    }

    static JSONObject args(Object... fields) throws JSONException {
        JSONObject args = new JSONObject();
        for (int i = 0; i < fields.length; i += 2) args.put((String) fields[i], fields[i + 1]);
        return args;
    }

    private Core() {}
}
