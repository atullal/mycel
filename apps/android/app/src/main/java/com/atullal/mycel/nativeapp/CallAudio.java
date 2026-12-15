package com.atullal.mycel.nativeapp;

import android.app.NotificationManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.media.AudioAttributes;
import android.media.AudioDeviceInfo;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.Ringtone;
import android.media.RingtoneManager;
import android.media.ToneGenerator;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.VibrationEffect;
import android.os.Vibrator;

import java.util.ArrayList;
import java.util.List;

/**
 * The sound side of a call (SCREENS.md 7.2): the in-app ring, which follows the ringer mode and
 * Do Not Disturb; the ringback while their device rings; the call's audio mode, focus and route.
 * Audio calls start on the earpiece with the proximity sensor on, video calls on the speaker.
 * The Rust core plays and records through AAudio's voice-communication stream; this class only
 * steers where that stream goes. Main thread only.
 */
final class CallAudio {
    /** Where call audio plays. */
    enum Route {
        PHONE,
        SPEAKER,
        HEADPHONES,
        BLUETOOTH
    }

    private final Context context;
    private final AudioManager audio;
    private final Handler main = new Handler(Looper.getMainLooper());
    private Ringtone ringtone;
    private Vibrator vibrator;
    private ToneGenerator ringback;
    private AudioFocusRequest ringFocus, callFocus;
    private boolean inCall, video;
    private int previousMode = AudioManager.MODE_NORMAL;
    private PowerManager.WakeLock proximity;
    private Route chosen;
    private Runnable routeChanged;
    private final Runnable loopRing =
            new Runnable() {
                @Override
                public void run() {
                    if (ringtone == null) return;
                    if (!ringtone.isPlaying()) ringtone.play();
                    main.postDelayed(this, 1000);
                }
            };
    private final BroadcastReceiver devices =
            new BroadcastReceiver() {
                @Override
                public void onReceive(Context c, Intent i) {
                    // Headphones unplugged: back to the route the call would start on.
                    if (AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(i.getAction()) && inCall) {
                        chosen = null;
                        applyDefaultRoute();
                    }
                    if (routeChanged != null) routeChanged.run();
                }
            };
    private boolean listening;

    CallAudio(Context c) {
        context = c.getApplicationContext();
        audio = context.getSystemService(AudioManager.class);
    }

    /** Runs when the available routes or the current one change, for the Speaker control. */
    void onRouteChange(Runnable r) {
        routeChanged = r;
    }

    // ------------------------------------------------------------------ ringing

    /**
     * The in-app ring for an incoming call while Mycel is in front: the default ringtone looped,
     * plus vibration, as the ringer mode allows. Silent under Do Not Disturb unless calls from
     * anyone may ring.
     */
    void ring() {
        if (ringtone != null || vibrator != null) return;
        int mode = audio.getRingerMode();
        if (mode == AudioManager.RINGER_MODE_SILENT || !callsMayInterrupt()) return;
        if (mode == AudioManager.RINGER_MODE_NORMAL) {
            Ringtone r =
                    RingtoneManager.getRingtone(
                            context, RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE));
            if (r != null) {
                AudioAttributes attrs =
                        new AudioAttributes.Builder()
                                .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                                .build();
                r.setAudioAttributes(attrs);
                ringFocus =
                        new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                                .setAudioAttributes(attrs)
                                .build();
                audio.requestAudioFocus(ringFocus);
                if (Build.VERSION.SDK_INT >= 28) r.setLooping(true);
                r.play();
                ringtone = r;
                if (Build.VERSION.SDK_INT < 28) main.postDelayed(loopRing, 1000);
            }
        }
        Vibrator v = context.getSystemService(Vibrator.class);
        if (v != null && v.hasVibrator()) {
            long[] pattern = {0, 1000, 1000};
            AudioAttributes attrs =
                    new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                            .build();
            v.vibrate(VibrationEffect.createWaveform(pattern, 0), attrs);
            vibrator = v;
        }
    }

    /** Stops the ring and its vibration (answered, declined, or silenced with a volume key). */
    void silence() {
        main.removeCallbacks(loopRing);
        if (ringtone != null) {
            ringtone.stop();
            ringtone = null;
        }
        if (vibrator != null) {
            vibrator.cancel();
            vibrator = null;
        }
        if (ringFocus != null) {
            audio.abandonAudioFocusRequest(ringFocus);
            ringFocus = null;
        }
    }

    boolean ringing() {
        return ringtone != null || vibrator != null;
    }

    /** Do Not Disturb: total silence and alarms only never ring; priority rings if any caller may. */
    private boolean callsMayInterrupt() {
        NotificationManager nm = context.getSystemService(NotificationManager.class);
        if (nm == null) return true;
        int filter = nm.getCurrentInterruptionFilter();
        if (filter == NotificationManager.INTERRUPTION_FILTER_ALL
                || filter == NotificationManager.INTERRUPTION_FILTER_UNKNOWN) return true;
        if (filter != NotificationManager.INTERRUPTION_FILTER_PRIORITY) return false;
        NotificationManager.Policy policy = nm.getNotificationPolicy();
        return policy != null
                && (policy.priorityCategories & NotificationManager.Policy.PRIORITY_CATEGORY_CALLS) != 0
                && policy.priorityCallSenders == NotificationManager.Policy.PRIORITY_SENDERS_ANY;
    }

    // ------------------------------------------------------------------ ringback

    /** The soft ringback tone at call volume while their device rings. */
    void ringback(boolean on) {
        if (on && ringback == null) {
            try {
                ringback = new ToneGenerator(AudioManager.STREAM_VOICE_CALL, 60);
                ringback.startTone(ToneGenerator.TONE_SUP_RINGTONE);
            } catch (RuntimeException e) {
                // No tone generator (some emulators): the status line still says Ringing.
                ringback = null;
            }
        } else if (!on && ringback != null) {
            ringback.stopTone();
            ringback.release();
            ringback = null;
        }
    }

    // ------------------------------------------------------------------ the call

    /** Takes the audio mode and focus for a call; audio on the earpiece, video on the speaker. */
    void begin(boolean withVideo) {
        if (!inCall) {
            silence();
            previousMode = audio.getMode();
            audio.setMode(AudioManager.MODE_IN_COMMUNICATION);
            AudioAttributes attrs =
                    new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
                            .build();
            callFocus =
                    new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
                            .setAudioAttributes(attrs)
                            .build();
            audio.requestAudioFocus(callFocus);
            listen(true);
            inCall = true;
            video = withVideo;
            chosen = null;
            applyDefaultRoute();
        } else if (withVideo != video) {
            video = withVideo;
            // Turning video on moves a phone-held call to the speaker, unless a route was chosen.
            if (chosen == null) applyDefaultRoute();
            else updateProximity();
        }
    }

    /** Gives the audio mode, focus, route and proximity sensor back. */
    void end() {
        silence();
        ringback(false);
        if (!inCall) return;
        inCall = false;
        chosen = null;
        listen(false);
        if (Build.VERSION.SDK_INT >= 31) audio.clearCommunicationDevice();
        else audio.setSpeakerphoneOn(false);
        audio.setMode(previousMode == AudioManager.MODE_IN_COMMUNICATION ? AudioManager.MODE_NORMAL : previousMode);
        if (callFocus != null) {
            audio.abandonAudioFocusRequest(callFocus);
            callFocus = null;
        }
        releaseProximity();
    }

    boolean inCall() {
        return inCall;
    }

    private void listen(boolean on) {
        if (on == listening) return;
        listening = on;
        if (on) {
            IntentFilter f = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
            f.addAction(AudioManager.ACTION_HEADSET_PLUG);
            f.addAction("android.bluetooth.headset.profile.action.CONNECTION_STATE_CHANGED");
            if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(devices, f, Context.RECEIVER_EXPORTED);
            else context.registerReceiver(devices, f);
        } else {
            context.unregisterReceiver(devices);
        }
    }

    // ------------------------------------------------------------------ routes

    /** Headphones or Bluetooth win; otherwise the earpiece for audio, the speaker for video. */
    private void applyDefaultRoute() {
        List<Route> routes = routes();
        Route r;
        if (routes.contains(Route.BLUETOOTH)) r = Route.BLUETOOTH;
        else if (routes.contains(Route.HEADPHONES)) r = Route.HEADPHONES;
        else r = video || !routes.contains(Route.PHONE) ? Route.SPEAKER : Route.PHONE;
        apply(r);
    }

    /** The routes a call can use right now, in the order a picker lists them. */
    List<Route> routes() {
        List<Route> out = new ArrayList<>();
        if (Build.VERSION.SDK_INT >= 31) {
            for (AudioDeviceInfo d : audio.getAvailableCommunicationDevices()) {
                Route r = routeOf(d);
                if (r != null && !out.contains(r)) out.add(r);
            }
        } else {
            if (context.getPackageManager().hasSystemFeature("android.hardware.telephony")) out.add(Route.PHONE);
            out.add(Route.SPEAKER);
            for (AudioDeviceInfo d : audio.getDevices(AudioManager.GET_DEVICES_OUTPUTS)) {
                int t = d.getType();
                if (t == AudioDeviceInfo.TYPE_WIRED_HEADSET || t == AudioDeviceInfo.TYPE_WIRED_HEADPHONES || t == AudioDeviceInfo.TYPE_USB_HEADSET) {
                    // Below Android 12 plugged-in headphones replace the earpiece by themselves.
                    out.remove(Route.PHONE);
                    if (!out.contains(Route.HEADPHONES)) out.add(0, Route.HEADPHONES);
                }
            }
        }
        java.util.Collections.sort(out);
        return out;
    }

    private static Route routeOf(AudioDeviceInfo d) {
        switch (d.getType()) {
            case AudioDeviceInfo.TYPE_BUILTIN_EARPIECE:
                return Route.PHONE;
            case AudioDeviceInfo.TYPE_BUILTIN_SPEAKER:
                return Route.SPEAKER;
            case AudioDeviceInfo.TYPE_WIRED_HEADSET:
            case AudioDeviceInfo.TYPE_WIRED_HEADPHONES:
            case AudioDeviceInfo.TYPE_USB_HEADSET:
                return Route.HEADPHONES;
            case AudioDeviceInfo.TYPE_BLUETOOTH_SCO:
            case AudioDeviceInfo.TYPE_HEARING_AID:
                return Route.BLUETOOTH;
            default:
                if (Build.VERSION.SDK_INT >= 31 && d.getType() == AudioDeviceInfo.TYPE_BLE_HEADSET) return Route.BLUETOOTH;
                return null;
        }
    }

    /** The route in use. */
    Route route() {
        if (Build.VERSION.SDK_INT >= 31) {
            AudioDeviceInfo d = audio.getCommunicationDevice();
            Route r = d == null ? null : routeOf(d);
            if (r != null) return r;
        } else if (audio.isSpeakerphoneOn()) return Route.SPEAKER;
        else if (routes().contains(Route.HEADPHONES)) return Route.HEADPHONES;
        return chosen != null ? chosen : video ? Route.SPEAKER : Route.PHONE;
    }

    /** The user's choice from the Speaker control. */
    void choose(Route r) {
        chosen = r;
        apply(r);
    }

    private void apply(Route r) {
        if (Build.VERSION.SDK_INT >= 31) {
            for (AudioDeviceInfo d : audio.getAvailableCommunicationDevices())
                if (routeOf(d) == r) {
                    audio.setCommunicationDevice(d);
                    break;
                }
        } else {
            audio.setSpeakerphoneOn(r == Route.SPEAKER);
        }
        updateProximity();
        if (routeChanged != null) routeChanged.run();
    }

    /** The proximity sensor turns the screen off against the ear: audio calls on the earpiece only. */
    private void updateProximity() {
        boolean want = inCall && !video && route() == Route.PHONE;
        if (want && proximity == null) {
            PowerManager pm = context.getSystemService(PowerManager.class);
            if (pm != null && pm.isWakeLockLevelSupported(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK)) {
                proximity = pm.newWakeLock(PowerManager.PROXIMITY_SCREEN_OFF_WAKE_LOCK, "mycel:call-proximity");
                proximity.setReferenceCounted(false);
                proximity.acquire(4 * 60 * 60 * 1000L);
            }
        } else if (!want) releaseProximity();
    }

    private void releaseProximity() {
        if (proximity != null) {
            if (proximity.isHeld()) proximity.release(PowerManager.RELEASE_FLAG_WAIT_FOR_NO_PROXIMITY);
            proximity = null;
        }
    }
}
