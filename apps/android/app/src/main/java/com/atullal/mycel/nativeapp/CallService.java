package com.atullal.mycel.nativeapp;

import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;
import org.json.JSONObject;

/** Keep an answered or outgoing call alive while the user switches apps. */
public final class CallService extends Service {
    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        JSONObject call = CallCenter.active();
        if (call == null || CallCenter.incoming(call)) {
            stopSelf(startId);
            return START_NOT_STICKY;
        }
        android.app.Notification notice = CallNotifications.ongoing(this, call, CallCenter.caller(call));
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                int types = ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL;
                if (Build.VERSION.SDK_INT >= 30) {
                    types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
                    if (CallCenter.videoScreen(call)) types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA;
                }
                startForeground(CallNotifications.ONGOING_ID, notice, types);
            } else startForeground(CallNotifications.ONGOING_ID, notice);
        } catch (SecurityException | IllegalStateException denied) {
            android.util.Log.w("Mycel", "Cannot keep call in the foreground");
            stopSelf(startId);
        }
        return START_NOT_STICKY;
    }

    @Override public void onDestroy() {
        CallCenter.serviceStopped();
        super.onDestroy();
    }
}
