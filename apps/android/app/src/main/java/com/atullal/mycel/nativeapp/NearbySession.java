package com.atullal.mycel.nativeapp;

import android.annotation.SuppressLint;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Settings;
import android.widget.Toast;

import java.util.Date;

/** Only an explicit action in the foreground starts a session. No boot or process-death resume. */
public final class NearbySession extends Service {
    private static final String START = "com.atullal.mycel.NEARBY_START";
    private static final String STOP = "com.atullal.mycel.NEARBY_STOP";
    private static final int NOTICE = 3027;
    private static final NearbyDeadline deadline = new NearbyDeadline();
    private final Handler main = new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock cpu;

    static boolean active() {
        return deadline.remaining(SystemClock.elapsedRealtime()) > 0;
    }

    static String summary(Context c) {
        if (!active()) return null;
        long end = System.currentTimeMillis() + deadline.remaining(SystemClock.elapsedRealtime());
        return c.getString(R.string.session_until,
                android.text.format.DateFormat.getTimeFormat(c).format(new Date(end)));
    }

    private static boolean notices(Context c) {
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        String id = Channels.ensure(c, Channels.NEARBY);
        if (Build.VERSION.SDK_INT < 31 || !nm.areNotificationsEnabled()) return false;
        android.app.NotificationChannel channel = nm.getNotificationChannel(id);
        android.app.NotificationChannelGroup group = nm.getNotificationChannelGroup(Channels.GROUP);
        return channel != null && channel.getImportance() != NotificationManager.IMPORTANCE_NONE
                && group != null && !group.isBlocked();
    }

    @SuppressLint("MissingPermission") // NearbyRadios.granted checks all three runtime permissions.
    private static boolean available(Context c) {
        if (Build.VERSION.SDK_INT < 31 || !NearbyRadios.enabled(c) || !NearbyRadios.granted(c)) return false;
        try {
            BluetoothManager manager = c.getSystemService(BluetoothManager.class);
            BluetoothAdapter adapter = manager == null ? null : manager.getAdapter();
            return adapter != null && adapter.isEnabled();
        } catch (SecurityException revoked) {
            return false;
        }
    }

    static void review(ChatsActivity app) {
        if (Build.VERSION.SDK_INT < 31) return;
        MycelSheet sheet = new MycelSheet(app, app.getString(R.string.session_title),
                app.getString(android.R.string.cancel), null, null);
        if (active()) {
            sheet.note(summary(app));
            sheet.button(app.getString(R.string.session_stop), MycelUi.PRIMARY, () -> end(app));
        } else if (!NearbyRadios.enabled(app) || !NearbyRadios.granted(app)) {
            sheet.note(app.getString(R.string.session_need_bluetooth));
        } else if (!available(app)) {
            sheet.note(app.getString(R.string.bluetooth_off));
            sheet.button(app.getString(R.string.open_settings), MycelUi.PRIMARY,
                    () -> app.startActivity(new Intent(Settings.ACTION_BLUETOOTH_SETTINGS)));
        } else if (!notices(app)) {
            sheet.note(app.getString(R.string.session_need_notification));
            sheet.button(app.getString(R.string.open_settings), MycelUi.PRIMARY,
                    () -> app.startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                            .putExtra(Settings.EXTRA_APP_PACKAGE, app.getPackageName())));
        } else {
            sheet.note(app.getString(R.string.session_info));
            sheet.note(app.getString(R.string.session_cost));
            sheet.button(app.getString(R.string.session_start), MycelUi.PRIMARY, () -> {
                try {
                    app.startForegroundService(new Intent(app, NearbySession.class).setAction(START));
                } catch (IllegalStateException | SecurityException e) {
                    app.toast(app.getString(R.string.session_failed));
                }
            });
        }
        sheet.show();
    }

    static void end(Context c) {
        c.stopService(new Intent(c, NearbySession.class));
    }

    @Override public IBinder onBind(Intent ignored) { return null; }

    @Override public int onStartCommand(Intent request, int flags, int startId) {
        if (Build.VERSION.SDK_INT < 31 || request == null || !START.equals(request.getAction())) {
            stopSelf();
            return START_NOT_STICKY;
        }
        try {
            if (!available(this) || !notices(this)) throw new IllegalStateException();
            if (!deadline.begin(SystemClock.elapsedRealtime())) return START_NOT_STICKY;
            PendingIntent stop = PendingIntent.getService(this, NOTICE,
                    new Intent(this, NearbySession.class).setAction(STOP), PendingIntent.FLAG_IMMUTABLE);
            PendingIntent open = PendingIntent.getActivity(this, NOTICE,
                    new Intent(this, ChatsActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP
                            | Intent.FLAG_ACTIVITY_CLEAR_TOP), PendingIntent.FLAG_IMMUTABLE);
            Notification notification = new Notification.Builder(this, Channels.NEARBY)
                    .setSmallIcon(R.drawable.ic_stat_mycel)
                    .setContentTitle(getString(R.string.session_active))
                    .setContentText(summary(this))
                    .setContentIntent(open)
                    .setCategory(Notification.CATEGORY_SERVICE)
                    .setOngoing(true)
                    .setDeleteIntent(stop)
                    .setOnlyAlertOnce(true)
                    .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
                    .addAction(new Notification.Action.Builder(null, getString(R.string.session_notification_stop), stop).build())
                    .build();
            startForeground(NOTICE, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE);
            // The bounded lock keeps the timer and BLE I/O running with the screen off. Never
            // extend by tapping Start again. Android can still suspend or terminate this service.
            cpu = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Mycel:NearbySession");
            cpu.acquire(NearbyDeadline.LENGTH);
            NearbyRadios.session(this, true);
            check();
        } catch (IllegalStateException | SecurityException denied) {
            Toast.makeText(this, R.string.session_failed, Toast.LENGTH_SHORT).show();
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    private void check() {
        long remaining = deadline.remaining(SystemClock.elapsedRealtime());
        if (remaining <= 0 || !available(this) || !notices(this)) stopSelf();
        else main.postDelayed(this::check, Math.min(remaining, 5000L));
    }

    @Override public void onDestroy() {
        main.removeCallbacksAndMessages(null);
        deadline.clear();
        NearbyRadios.session(this, false);
        if (cpu != null && cpu.isHeld()) cpu.release();
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
}
