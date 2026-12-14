package com.atullal.mycel.nativeapp;

import android.app.Application;

public final class WakeApplication extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        MycelUi.init(this);
        if (WakeDelivery.enabled(this)) {
            WakeDelivery.init(this);
            WakeDelivery.enqueue(this);
        }
    }
}
