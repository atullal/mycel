package com.atullal.mycel.nativeapp;

import android.content.Context;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.*;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.*;
import android.os.Bundle;
import android.os.Handler;
import android.util.Range;
import android.util.Size;
import android.view.Surface;

import org.json.JSONObject;

import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.List;
import java.util.function.Consumer;

/** Camera and encoder are owned by the video worker looper. */
final class CallCamera {
    private final Context context;
    private final CameraManager manager;
    private final Handler worker;
    private final String call;
    private final Consumer<String> failure;
    private CameraDevice camera;
    private CameraCaptureSession session;
    private MediaCodec encoder;
    private Surface input, preview;
    private Size size;
    private byte[] sps, pps;
    private int bitrate, generation;
    private long sequence;
    private boolean front = true;

    CallCamera(Context context, Handler worker, String call, Consumer<String> failure) {
        this.context = context.getApplicationContext();
        manager = context.getSystemService(CameraManager.class);
        this.worker = worker;
        this.call = call;
        this.failure = failure;
    }

    void flip() {
        front = !front;
        stop();
    }

    void targets(JSONObject targets, SurfaceTexture texture) throws Exception {
        if (targets == null) {
            stop();
            return;
        }
        if (context.checkSelfPermission(android.Manifest.permission.CAMERA)
                != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            stop();
            throw new SecurityException("Camera permission required");
        }
        int width = Math.max(64, Math.min(1280, targets.getInt("width"))),
                height = Math.max(64, Math.min(720, targets.getInt("height")));
        int desired = Math.max(40_000, targets.getInt("bitrate")),
                fps = Math.max(1, Math.min(30, targets.getInt("fps")));
        String id = null;
        for (String c : manager.getCameraIdList()) {
            if (id == null) id = c;
            Integer facing =
                    manager.getCameraCharacteristics(c).get(CameraCharacteristics.LENS_FACING);
            if (facing != null
                    && facing
                            == (front
                                    ? CameraCharacteristics.LENS_FACING_FRONT
                                    : CameraCharacteristics.LENS_FACING_BACK)) {
                id = c;
                break;
            }
        }
        if (id == null) throw new IllegalStateException("No camera available");
        CameraCharacteristics characteristics = manager.getCameraCharacteristics(id);
        StreamConfigurationMap map =
                characteristics.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
        Size[] sizes = map == null ? null : map.getOutputSizes(MediaCodec.class);
        if (sizes == null || sizes.length == 0)
            throw new IllegalStateException("Camera has no video output");
        Size next =
                Arrays.stream(sizes)
                        .filter(s -> s.getWidth() <= 1280 && s.getHeight() <= 720)
                        .min(
                                java.util.Comparator.comparingDouble(
                                        s ->
                                                Math.abs(Math.log((double) s.getWidth() / width))
                                                        + Math.abs(
                                                                Math.log(
                                                                        (double) s.getHeight()
                                                                                / height))))
                        .orElse(null);
        if (next == null) throw new IllegalStateException("No supported camera resolution");
        if (encoder == null || !next.equals(size)) {
            stop();
            size = next;
            bitrate = desired;
            int current = generation;
            MediaFormat format =
                    MediaFormat.createVideoFormat(
                            MediaFormat.MIMETYPE_VIDEO_AVC, size.getWidth(), size.getHeight());
            format.setInteger(
                    MediaFormat.KEY_COLOR_FORMAT,
                    MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
            format.setInteger(MediaFormat.KEY_BIT_RATE, bitrate);
            format.setInteger(MediaFormat.KEY_FRAME_RATE, fps);
            format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1);
            if (android.os.Build.VERSION.SDK_INT >= 29)
                format.setFloat(MediaFormat.KEY_MAX_FPS_TO_ENCODER, fps);
            encoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC);
            encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
            input = encoder.createInputSurface();
            encoder.start();
            if (texture != null) {
                texture.setDefaultBufferSize(size.getWidth(), size.getHeight());
                preview = new Surface(texture);
            }
            manager.openCamera(
                    id,
                    new CameraDevice.StateCallback() {
                        public void onOpened(CameraDevice d) {
                            if (current != generation) {
                                d.close();
                                return;
                            }
                            camera = d;
                            configure(current, characteristics, fps);
                        }

                        public void onDisconnected(CameraDevice d) {
                            d.close();
                            if (current == generation) failure.accept("Camera disconnected");
                        }

                        public void onError(CameraDevice d, int error) {
                            d.close();
                            if (current == generation) failure.accept("Camera unavailable");
                        }
                    },
                    worker);
        } else if (desired != bitrate) {
            Bundle b = new Bundle();
            b.putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, desired);
            encoder.setParameters(b);
            bitrate = desired;
        }
        if (targets.optBoolean("keyframe")) {
            Bundle b = new Bundle();
            b.putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0);
            encoder.setParameters(b);
        }
    }

    private void configure(int current, CameraCharacteristics characteristics, int fps) {
        try {
            List<Surface> outputs =
                    preview == null ? Arrays.asList(input) : Arrays.asList(input, preview);
            camera.createCaptureSession(
                    outputs,
                    new CameraCaptureSession.StateCallback() {
                        public void onConfigured(CameraCaptureSession s) {
                            if (current != generation) {
                                s.close();
                                return;
                            }
                            session = s;
                            try {
                                CaptureRequest.Builder r =
                                        camera.createCaptureRequest(CameraDevice.TEMPLATE_RECORD);
                                for (Surface surface : outputs) r.addTarget(surface);
                                Range<Integer>[] ranges =
                                        characteristics.get(
                                                CameraCharacteristics
                                                        .CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES);
                                if (ranges != null)
                                    Arrays.stream(ranges)
                                            .min(
                                                    java.util.Comparator.comparingInt(
                                                            x ->
                                                                    Math.abs(x.getUpper() - fps)
                                                                            + Math.abs(
                                                                                    x.getLower()
                                                                                            - fps)))
                                            .ifPresent(
                                                    x ->
                                                            r.set(
                                                                    CaptureRequest
                                                                            .CONTROL_AE_TARGET_FPS_RANGE,
                                                                    x));
                                s.setRepeatingRequest(r.build(), null, worker);
                            } catch (Exception e) {
                                failure.accept("Couldn’t capture video");
                            }
                        }

                        public void onConfigureFailed(CameraCaptureSession s) {
                            s.close();
                            if (current == generation)
                                failure.accept("Couldn’t configure the camera");
                        }
                    },
                    worker);
        } catch (Exception e) {
            failure.accept("Couldn’t start the camera");
        }
    }

    private void config(byte[] data) {
        for (byte[] n : AvcFrames.units(data)) {
            int type = n[0] & 31;
            if (type == 7) sps = n;
            else if (type == 8) pps = n;
        }
    }

    void pump() throws Exception {
        if (encoder == null) return;
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        for (int n = 0; n < 5; n++) {
            int index = encoder.dequeueOutputBuffer(info, 0);
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                MediaFormat f = encoder.getOutputFormat();
                for (String key : new String[] {"csd-0", "csd-1"}) {
                    ByteBuffer b = f.getByteBuffer(key);
                    if (b != null) config(AvcFrames.bytes(b));
                }
                continue;
            }
            if (index < 0) return;
            try {
                ByteBuffer b = encoder.getOutputBuffer(index);
                if (b == null || info.size <= 0) continue;
                b.position(info.offset);
                b.limit(info.offset + info.size);
                byte[] raw = AvcFrames.bytes(b);
                if ((info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0) {
                    config(raw);
                    continue;
                }
                boolean key = (info.flags & MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0;
                byte[] cfg = null;
                if (key) {
                    config(raw);
                    cfg = AvcFrames.avcConfig(sps, pps);
                    if (cfg == null) continue;
                }
                byte[] frame =
                        AvcFrames.pack(
                                AvcFrames.payload(raw, false),
                                cfg,
                                size.getWidth(),
                                size.getHeight(),
                                ++sequence);
                Core.videoPush(call, frame, sequence);
            } finally {
                encoder.releaseOutputBuffer(index, false);
            }
        }
    }

    void stop() {
        generation++;
        if (session != null) {
            session.close();
            session = null;
        }
        if (camera != null) {
            camera.close();
            camera = null;
        }
        if (encoder != null) {
            try {
                encoder.stop();
            } catch (RuntimeException ignored) {
            }
            encoder.release();
            encoder = null;
        }
        if (input != null) {
            input.release();
            input = null;
        }
        if (preview != null) {
            preview.release();
            preview = null;
        }
        sps = pps = null;
    }
}
