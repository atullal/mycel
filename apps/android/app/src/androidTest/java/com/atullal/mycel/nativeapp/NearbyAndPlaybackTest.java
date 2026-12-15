package com.atullal.mycel.nativeapp;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.ContextWrapper;
import android.content.Intent;
import android.content.IntentFilter;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.view.View;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;

import org.junit.Test;
import org.junit.runner.RunWith;

@RunWith(AndroidJUnit4.class)
public final class NearbyAndPlaybackTest {
    private final Context app = InstrumentationRegistry.getInstrumentation().getTargetContext();

    @Test
    public void nearbyCanRestartAfterThePreviousDriverHasStopped() throws Exception {
        for (int i = 0; i < 2; i++) {
            CompletableFuture<Thread> started = new CompletableFuture<>();
            // No Bluetooth service or system broadcasts, even on a device with a radio.
            NativeBle driver = new NativeBle(new ContextWrapper(app) {
                @Override public Context getApplicationContext() { return this; }
                @Override public Object getSystemService(String name) {
                    started.complete(Thread.currentThread());
                    return null;
                }
                @Override public Intent registerReceiver(BroadcastReceiver r, IntentFilter f) { return null; }
                @Override public Intent registerReceiver(BroadcastReceiver r, IntentFilter f, int flags) { return null; }
                @Override public void unregisterReceiver(BroadcastReceiver r) {}
            });
            Thread worker;
            try {
                driver.start();
                worker = started.get(5, TimeUnit.SECONDS);
            } finally {
                driver.shutdown();
            }
            worker.join(5000);
            assertFalse("Radio worker should stop before recreating the driver", worker.isAlive());
        }
    }

    @Test
    public void playKeepsTheSameDirectionInRtl() {
        Drawable play = app.getDrawable(R.drawable.ic_play).mutate();
        play.setBounds(0, 0, 48, 48);
        Bitmap ltr = Bitmap.createBitmap(48, 48, Bitmap.Config.ARGB_8888);
        Bitmap rtl = Bitmap.createBitmap(48, 48, Bitmap.Config.ARGB_8888);
        play.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        play.draw(new Canvas(ltr));
        play.setLayoutDirection(View.LAYOUT_DIRECTION_RTL);
        play.draw(new Canvas(rtl));
        assertTrue("Playback controls must not mirror with text", ltr.sameAs(rtl));
    }
}
