package com.atullal.mycel.nativeapp;

import android.app.Application;

/** Process start: token-reading drawables need a context before any screen exists. */
public final class MycelApp extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        MycelUi.init(this);
    }
}
