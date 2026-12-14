package com.atullal.mycel.nativeapp;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.widget.Toast;
import org.json.JSONArray;
import org.json.JSONObject;

/** Private notification destination. Only the call controls are visible over the lock screen. */
public final class CallActivity extends Activity implements CallScreen.Actions {
    static final String EXTRA_CALL = "call", EXTRA_CONVERSATION = "conversation", EXTRA_TITLE = "title";
    static final String ACTION_ANSWER = "answer", ACTION_SHOW = "show", ACTION_CALL_BACK = "callBack";
    private final Handler main = new Handler(Looper.getMainLooper());
    private String id, target, displayed;
    private CallScreen screen;
    private int generation;
    private boolean autoAnswer, pending;
    private Runnable afterPermission;
    private JSONObject call;

    static JSONObject find(String id) throws Exception {
        JSONArray calls = (JSONArray) Core.run("call_status", new JSONObject());
        for (int i = 0; i < calls.length(); i++) {
            JSONObject value = calls.getJSONObject(i);
            if (id.equals(value.optString("id")) && !"ended".equals(value.optString("state"))) return value;
        }
        return null;
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().getDecorView().setBackgroundColor(Color.BLACK);
        open(getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        open(intent);
    }

    private void open(Intent intent) {
        generation++;
        main.removeCallbacksAndMessages(null);
        if (screen != null) screen.dismiss();
        displayed = null;
        pending = false;
        afterPermission = null;
        call = null;
        id = intent.getStringExtra(EXTRA_CALL);
        target = intent.getStringExtra(EXTRA_CONVERSATION);
        autoAnswer = ACTION_ANSWER.equals(intent.getAction());
        if (ACTION_CALL_BACK.equals(intent.getAction()) && target != null) {
            CallNotifications.cancelMissed(this, target);
            requireMedia(false, () -> perform("start_call", false));
        } else if (id != null) poll();
        else finish();
    }

    private void poll() {
        if (isFinishing() || isDestroyed()) return;
        if (!pending) perform(null, false);
    }

    private void perform(String action, boolean value) {
        if (action == null && pending) return;
        int version = ++generation;
        pending = true;
        main.removeCallbacksAndMessages(null);
        String key = id, route = target;
        Core.worker.execute(() -> {
            try {
                Core.ensureOpen(this);
                NativeEvents.get(this);
                JSONObject result;
                if ("start_call".equals(action)) {
                    Object chat = Core.run("alert_route", Core.args("target", route));
                    if (!(chat instanceof String)) throw new IllegalStateException();
                    result = (JSONObject) Core.run(action, Core.args("conversation", chat, "video", false));
                } else {
                    result = find(key);
                    if (action != null && result != null) {
                        boolean ringing = CallCenter.incoming(result);
                        if ("accept_call".equals(action) && ringing)
                            result = (JSONObject) Core.run(action, Core.args("call", key, "video", value));
                        else if ("set_muted".equals(action) && !ringing)
                            result = (JSONObject) Core.run(action, Core.args("call", key, "muted", value));
                        else if (("decline_call".equals(action) && ringing) || ("end_call".equals(action) && !ringing)) {
                            Core.run(action, Core.args("call", key));
                            result = null;
                        }
                    }
                }
                JSONObject next = result;
                main.post(() -> {
                    if (version != generation || isFinishing() || isDestroyed()) return;
                    pending = false;
                    if (next == null) { finish(); return; }
                    id = next.optString("id");
                    call = next;
                    CallCenter.update(this, call);
                    render();
                    if (autoAnswer && CallCenter.incoming(call)) { autoAnswer = false; accept(); }
                    else if ("accept_call".equals(action) && value && CallCenter.videoScreen(call)) video();
                    else main.postDelayed(this::poll, 900);
                });
            } catch (Exception failed) {
                main.post(() -> {
                    if (version != generation) return;
                    Toast.makeText(this, "Call unavailable", Toast.LENGTH_SHORT).show();
                    finish();
                });
            }
        });
    }

    private void render() {
        boolean incoming = CallCenter.incoming(call);
        boolean muted = call.optBoolean("muted");
        boolean video = CallCenter.isVideo(call);
        String state = call.optString("state");
        String line = incoming ? (video ? "Video call" : "Audio call") :
                "active".equals(state) ? android.text.format.DateUtils.formatElapsedTime(call.optLong("durationMs") / 1000) :
                "ringing".equals(state) ? "Ringing…" : "Connecting…";
        String key = id + state + muted + video;
        if (key.equals(displayed)) { screen.setLine(line); return; }
        displayed = key;
        if (screen != null) screen.dismiss();
        String name = AlertSettings.show(this) == AlertSettings.Show.NOTHING ? "Mycel" : CallCenter.caller(call).name;
        screen = new CallScreen(this, id, call.optString("peer"), name, line, incoming,
                incoming && video, muted, !incoming, this);
        screen.show();
    }

    private void requireMedia(boolean camera, Runnable action) {
        if (checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED &&
                (!camera || checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)) {
            action.run();
            return;
        }
        afterPermission = action;
        requestPermissions(camera ? new String[]{Manifest.permission.RECORD_AUDIO, Manifest.permission.CAMERA}
                : new String[]{Manifest.permission.RECORD_AUDIO}, 9);
    }

    @Override public void onRequestPermissionsResult(int code, String[] names, int[] grants) {
        super.onRequestPermissionsResult(code, names, grants);
        Runnable action = afterPermission;
        afterPermission = null;
        if (code != 9 || action == null) return;
        if (grants.length > 0 && java.util.Arrays.stream(grants).allMatch(g -> g == PackageManager.PERMISSION_GRANTED))
            action.run();
        else if (id == null) finish();
        else poll();
    }

    public void accept() { requireMedia(false, () -> perform("accept_call", false)); }
    public void acceptVideo() { requireMedia(true, () -> perform("accept_call", true)); }
    public void decline() { perform("decline_call", false); }
    public void end() { perform("end_call", false); }
    public void mute(boolean muted) { perform("set_muted", muted); }
    public void video() { startActivity(VideoCallActivity.intent(this, id)); finish(); }
    public void minimise() { finish(); }
    public void message() {
        String conversation = call.optString("conversation");
        String key = id;
        Core.worker.execute(() -> {
            try {
                if (find(key) != null) Core.run("decline_call", Core.args("call", key));
                String route = conversation;
                Intent intent = new Intent(this, ChatsActivity.class).setAction(NativeEvents.OPEN_CHAT)
                        .setData(new android.net.Uri.Builder().scheme("mycel-inbox").authority("chat").appendPath(route).build());
                main.post(() -> { startActivity(intent); finish(); });
            } catch (Exception e) { main.post(this::finish); }
        });
    }

    @Override protected void onDestroy() {
        generation++;
        main.removeCallbacksAndMessages(null);
        if (screen != null) screen.dismiss();
        super.onDestroy();
    }
}
