package com.atullal.mycel.nativeapp;

import android.Manifest;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.SurfaceTexture;
import android.media.MediaCodec;
import android.media.MediaFormat;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.view.*;
import android.widget.*;

import org.json.JSONArray;
import org.json.JSONObject;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.*;

/**
 * The video panel owns camera capture and rendering while visible. Audio stays with the Rust call.
 */
public final class VideoCallActivity extends Activity {
    static android.content.Intent intent(android.content.Context context, String call) {
        return new android.content.Intent(context, VideoCallActivity.class).putExtra("call", call);
    }

    @Override protected void onNewIntent(android.content.Intent intent) {
        super.onNewIntent(intent);
        if (call != null && !call.equals(intent.getStringExtra("call"))) {
            setIntent(intent);
            recreate();
        }
    }

    private String call;
    private HandlerThread thread;
    private Handler worker;
    private CallCamera camera;
    private MediaCodec decoder;
    private byte[] decoderConfig;
    private int decoderWidth, decoderHeight;
    private long lastSeq = -1, lastKeyRequest, lastStatus;
    private boolean active, subscribed, muted;
    private volatile boolean cameraOn;
    private Surface screen;
    private SurfaceTexture preview;
    private String selectedPeer;
    private final Map<String, Long> peers = new LinkedHashMap<>();
    private TextView status;
    private Button cameraButton, micButton, peerButton;
    private final Handler ui = new Handler(android.os.Looper.getMainLooper());

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        call = getIntent().getStringExtra("call");
        if (call == null) {
            finish();
            return;
        }
        thread = new HandlerThread("Mycel call video");
        thread.start();
        worker = new Handler(thread.getLooper());
        camera = new CallCamera(this, worker, call, this::cameraFailed);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setBackgroundColor(Color.BLACK);
        layout.setFitsSystemWindows(true);
        status = new TextView(this);
        status.setTextColor(Color.WHITE);
        status.setGravity(Gravity.CENTER);
        status.setText("Connecting video…");
        layout.addView(status, -1, dp(42));
        FrameLayout picture = new FrameLayout(this);
        layout.addView(picture, new LinearLayout.LayoutParams(-1, 0, 1));
        SurfaceView remote = new SurfaceView(this);
        picture.addView(remote, new FrameLayout.LayoutParams(-1, -1));
        remote.getHolder()
                .addCallback(
                        new SurfaceHolder.Callback() {
                            public void surfaceCreated(SurfaceHolder h) {
                                Surface s = h.getSurface();
                                worker.post(() -> screen = s);
                            }

                            public void surfaceChanged(
                                    SurfaceHolder h, int format, int w, int height) {}

                            public void surfaceDestroyed(SurfaceHolder h) {
                                worker.post(
                                        () -> {
                                            screen = null;
                                            closeDecoder();
                                        });
                            }
                        });
        TextureView local = new TextureView(this);
        FrameLayout.LayoutParams thumb =
                new FrameLayout.LayoutParams(dp(128), dp(100), Gravity.END | Gravity.TOP);
        picture.addView(local, thumb);
        local.setSurfaceTextureListener(
                new TextureView.SurfaceTextureListener() {
                    public void onSurfaceTextureAvailable(SurfaceTexture t, int w, int h) {
                        worker.post(
                                () -> {
                                    preview = t;
                                    camera.stop();
                                    lastStatus = 0;
                                });
                    }

                    public boolean onSurfaceTextureDestroyed(SurfaceTexture t) {
                        worker.post(
                                () -> {
                                    preview = null;
                                    camera.stop();
                                    t.release();
                                });
                        return false;
                    }

                    public void onSurfaceTextureSizeChanged(SurfaceTexture t, int w, int h) {}

                    public void onSurfaceTextureUpdated(SurfaceTexture t) {}
                });
        LinearLayout controls = new LinearLayout(this);
        controls.setGravity(Gravity.CENTER);
        layout.addView(controls);
        cameraButton = button(controls, "Camera", this::cameraToggle);
        button(
                controls,
                "Flip",
                () ->
                        worker.post(
                                () -> {
                                    camera.flip();
                                    lastStatus = 0;
                                }));
        micButton =
                button(
                        controls,
                        "Mute",
                        () ->
                                worker.post(
                                        () -> action("set_muted", "call", call, "muted", !muted)));
        LinearLayout more = new LinearLayout(this);
        more.setGravity(Gravity.CENTER);
        layout.addView(more);
        peerButton = button(more, "Next person", () -> worker.post(this::nextPeer));
        peerButton.setVisibility(View.GONE);
        button(
                more,
                "End call",
                () ->
                        worker.post(
                                () -> {
                                    action("end_call", "call", call);
                                    ui.post(this::finish);
                                }));
        setContentView(layout);
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }

    private Button button(LinearLayout bar, String title, Runnable action) {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setText(title);
        b.setOnClickListener(v -> action.run());
        bar.addView(b);
        return b;
    }

    private void cameraToggle() {
        if (!cameraOn
                && checkSelfPermission(Manifest.permission.CAMERA)
                        != PackageManager.PERMISSION_GRANTED)
            requestPermissions(new String[] {Manifest.permission.CAMERA}, 20);
        else worker.post(() -> action("set_camera", "call", call, "on", !cameraOn));
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] p, int[] granted) {
        super.onRequestPermissionsResult(request, p, granted);
        if (request == 20 && granted.length > 0 && granted[0] == PackageManager.PERMISSION_GRANTED)
            worker.post(() -> action("set_camera", "call", call, "on", true));
        else if (request == 20)
            Toast.makeText(this, "Camera off. You can still talk.", Toast.LENGTH_SHORT).show();
    }

    private void action(String cmd, Object... args) {
        try {
            Core.run(cmd, Core.args(args));
            lastStatus = 0;
        } catch (Exception e) {
            showError("Call action unavailable");
        }
    }

    private void showError(String s) {
        ui.post(
                () -> {
                    if (!isDestroyed()) Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
                });
    }

    private void cameraFailed(String s) {
        camera.stop();
        if (cameraOn) {
            cameraOn = false;
            action("set_camera", "call", call, "on", false);
            showError(s);
        }
    }

    @Override
    protected void onStart() {
        super.onStart();
        NearbyRadios.foreground(this);
        if (worker != null)
            worker.post(
                    () -> {
                        active = true;
                        lastStatus = 0;
                        tick.run();
                    });
    }

    @Override
    protected void onStop() {
        if (worker != null)
            worker.post(
                    () -> {
                        active = false;
                        worker.removeCallbacks(tick);
                        if (cameraOn) {
                            action("set_camera", "call", call, "on", false);
                            cameraOn = false;
                        }
                        camera.stop();
                        closeDecoder();
                        if (subscribed) action("native_video_unsubscribe", "call", call);
                        subscribed = false;
                    });
        NearbyRadios.background(this);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        if (thread != null) thread.quitSafely();
        super.onDestroy();
    }

    private final Runnable tick =
            new Runnable() {
                public void run() {
                    if (!active) return;
                    long now = SystemClock.elapsedRealtime();
                    try {
                        if (now - lastStatus >= 450) {
                            lastStatus = now;
                            if (!refreshStatus()) return;
                        }
                        if (subscribed) {
                            for (int i = 0; i < 8; i++) {
                                byte[] packet = Core.videoNext(call);
                                if (packet == null) break;
                                receive(packet);
                            }
                            drain();
                        }
                    } catch (Exception e) {
                        closeDecoder();
                        requestKey();
                    }
                    try {
                        camera.pump();
                    } catch (Exception e) {
                        cameraFailed("Camera encoder unavailable");
                    }
                    if (active) worker.postDelayed(this, 24);
                }
            };

    private boolean refreshStatus() throws Exception {
        JSONArray cs = (JSONArray) Core.run("call_status", new JSONObject());
        JSONObject c = null;
        for (int i = 0; i < cs.length(); i++)
            if (call.equals(cs.getJSONObject(i).optString("id"))) c = cs.getJSONObject(i);
        if (c == null || c.optString("state").equals("ended")) {
            ui.post(this::finish);
            return false;
        }
        JSONObject video = c.getJSONObject("video");
        boolean on = "on".equals(video.optString("camera"));
        cameraOn = on;
        if (!subscribed) {
            Core.run("native_video_subscribe", Core.args("call", call));
            subscribed = true;
            requestKey();
        }
        if (on
                && checkSelfPermission(Manifest.permission.CAMERA)
                        == PackageManager.PERMISSION_GRANTED) {
            Object t = Core.run("video_targets", Core.args("call", call));
            try {
                camera.targets(t instanceof JSONObject ? (JSONObject) t : null, preview);
            } catch (Exception e) {
                cameraFailed("Camera unavailable");
            }
        } else {
            camera.stop();
            if (on) cameraFailed("Camera permission required");
        }
        muted = c.optBoolean("muted");
        String phase = c.optString("state");
        boolean m = muted;
        String label =
                phase.equals("active")
                        ? (video.optBoolean("remotePaused") ? "Video paused" : "Video call")
                        : phase;
        peers.entrySet().removeIf(entry -> SystemClock.elapsedRealtime() - entry.getValue() > 7000);
        if (selectedPeer != null && !peers.containsKey(selectedPeer)) {
            selectedPeer = null;
            closeDecoder();
        }
        int count = peers.size();
        ui.post(
                () -> {
                    cameraButton.setText(on ? "Camera off" : "Camera on");
                    micButton.setText(m ? "Unmute" : "Mute");
                    status.setText(label);
                    peerButton.setVisibility(count > 1 ? View.VISIBLE : View.GONE);
                });
        return true;
    }

    private void nextPeer() {
        List<String> ids = new ArrayList<>(peers.keySet());
        if (ids.isEmpty()) return;
        selectedPeer = ids.get((ids.indexOf(selectedPeer) + 1) % ids.size());
        closeDecoder();
        requestKey();
    }

    private void receive(byte[] frame) throws Exception {
        if (frame.length <= AvcFrames.HEADER
                || frame[0] != 1
                || frame[1] != 0
                || screen == null
                || !screen.isValid()) return;
        String peer =
                android.util.Base64.encodeToString(
                        Arrays.copyOfRange(frame, 4, 36), android.util.Base64.NO_WRAP);
        peers.put(peer, SystemClock.elapsedRealtime());
        if (selectedPeer == null) selectedPeer = peer;
        if (!peer.equals(selectedPeer)) return;
        ByteBuffer b = ByteBuffer.wrap(frame).order(ByteOrder.LITTLE_ENDIAN);
        boolean key = (frame[2] & 1) != 0;
        long seq = b.getInt(36) & 0xffffffffL;
        int w = b.getShort(48) & 65535, h = b.getShort(50) & 65535, config = b.getShort(52) & 65535;
        if (w < 1
                || h < 1
                || w > 4096
                || h > 4096
                || config > AvcFrames.MAX_CONFIG
                || frame.length <= AvcFrames.HEADER + config
                || frame.length > AvcFrames.MAX_DATA + AvcFrames.MAX_CONFIG + AvcFrames.HEADER)
            return;
        if (!key && lastSeq != -1 && seq != ((lastSeq + 1) & 0xffffffffL)) {
            closeDecoder();
            requestKey();
            return;
        }
        byte[] cfg = Arrays.copyOfRange(frame, AvcFrames.HEADER, AvcFrames.HEADER + config);
        if (key
                && config > 0
                && (decoder == null
                        || w != decoderWidth
                        || h != decoderHeight
                        || !Arrays.equals(cfg, decoderConfig))) {
            closeDecoder();
            byte[][] csd = AvcFrames.csd(cfg);
            MediaFormat f = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, w, h);
            f.setByteBuffer("csd-0", ByteBuffer.wrap(csd[0]));
            f.setByteBuffer("csd-1", ByteBuffer.wrap(csd[1]));
            decoder = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
            decoder.configure(f, screen, null, 0);
            decoder.start();
            decoderConfig = cfg;
            decoderWidth = w;
            decoderHeight = h;
        }
        if (decoder == null) {
            requestKey();
            return;
        }
        int index = decoder.dequeueInputBuffer(0);
        if (index < 0) {
            closeDecoder();
            requestKey();
            return;
        }
        ByteBuffer input = decoder.getInputBuffer(index);
        byte[] data =
                AvcFrames.payload(
                        Arrays.copyOfRange(frame, AvcFrames.HEADER + config, frame.length), true);
        if (input == null || input.capacity() < data.length) {
            closeDecoder();
            requestKey();
            return;
        }
        input.clear();
        input.put(data);
        decoder.queueInputBuffer(
                index, 0, data.length, b.getLong(40), key ? MediaCodec.BUFFER_FLAG_KEY_FRAME : 0);
        lastSeq = seq;
        drain();
    }

    private void drain() {
        if (decoder == null) return;
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        for (int i = 0; i < 8; i++) {
            int n = decoder.dequeueOutputBuffer(info, 0);
            if (n == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) continue;
            if (n < 0) break;
            decoder.releaseOutputBuffer(n, true);
        }
    }

    private void requestKey() {
        long now = SystemClock.elapsedRealtime();
        if (now - lastKeyRequest < 1000) return;
        lastKeyRequest = now;
        try {
            Core.run("video_keyframe", Core.args("call", call, "source", "remote"));
        } catch (Exception ignored) {
        }
    }

    private void closeDecoder() {
        if (decoder != null) {
            try {
                decoder.stop();
            } catch (RuntimeException ignored) {
            }
            decoder.release();
            decoder = null;
        }
        decoderConfig = null;
        lastSeq = -1;
    }
}
