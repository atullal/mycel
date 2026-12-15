package com.atullal.mycel.nativeapp;

import static android.view.MotionEvent.*;
import static org.junit.Assert.*;

import android.app.Application;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Binder;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.widget.TextView;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.io.File;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.concurrent.FutureTask;
import java.util.function.Consumer;

import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Dispatch real touch events with a deterministic long-press callback and no microphone. */
@RunWith(AndroidJUnit4.class)
public final class VoiceHoldTest {
    private final Instrumentation runner = InstrumentationRegistry.getInstrumentation();

    private static final class Mic extends View {
        final StringBuilder events = new StringBuilder();
        final VoiceHold gesture;
        boolean ready = true;
        Runnable timer;

        Mic() {
            super(InstrumentationRegistry.getInstrumentation().getTargetContext());
            layout(0, 0, 100, 100);
            setOnClickListener(v -> events.append("tap "));
            gesture = new VoiceHold(this, () -> {
                events.append("start ");
                return ready;
            }, send -> events.append(send ? "send " : "discard "));
        }

        @Override public boolean postDelayed(Runnable action, long delay) {
            if (!(action instanceof VoiceHold)) return super.postDelayed(action, delay);
            assertEquals(ViewConfiguration.getLongPressTimeout(), delay);
            timer = action;
            return true;
        }

        void touch(int action, int x, int y, long time) {
            MotionEvent event = MotionEvent.obtain(0, time, action, x, y, 0);
            try {
                assertTrue(dispatchTouchEvent(event));
            } finally {
                event.recycle();
            }
        }

        void touch(int action) { touch(action, 50, 50, 20); }
        void hold() {
            touch(ACTION_DOWN);
            timer.run();
        }
    }

    private void check(Consumer<Mic> test) throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            test.accept(new Mic());
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }

    @Test public void tapAndAccessibleClickStayHandsFree() throws Exception {
        check(mic -> {
            mic.touch(ACTION_DOWN);
            mic.touch(ACTION_UP);
            mic.timer.run();
            assertTrue(mic.performClick());
            assertEquals("tap tap ", mic.events.toString());
            assertFalse(mic.isPressed());
        });
    }

    @Test public void releaseSendsOnlyOnce() throws Exception {
        check(mic -> {
            mic.hold();
            mic.touch(ACTION_MOVE, 52, 54, 900);
            mic.touch(ACTION_UP, 52, 54, 1500);
            mic.gesture.cancel();
            assertEquals("start send ", mic.events.toString());
            assertFalse(mic.isPressed());
        });
    }

    @Test public void slidingAwayIsFinalEvenOnReleaseOrReturn() throws Exception {
        check(mic -> {
            mic.hold();
            mic.touch(ACTION_MOVE, -1000, 50, 1000);
            mic.touch(ACTION_UP, 50, 50, 1200);
            mic.hold();
            mic.touch(ACTION_UP, 50, -1000, 1800);
            assertEquals("start discard start discard ", mic.events.toString());
        });
    }

    @Test public void systemCancelSecondFingerAndDetachNeverSend() throws Exception {
        check(mic -> {
            mic.hold();
            mic.touch(ACTION_CANCEL);
            mic.hold();
            mic.touch(ACTION_POINTER_DOWN);
            mic.touch(ACTION_UP);
            mic.hold();
            mic.gesture.onViewDetachedFromWindow(mic);
            mic.touch(ACTION_UP);
            assertEquals("start discard start discard start discard ", mic.events.toString());
        });
    }

    @Test public void deniedStartAndInterruptedPressCannotFallBackToTap() throws Exception {
        check(mic -> {
            mic.ready = false;
            mic.hold();
            mic.touch(ACTION_UP);
            mic.ready = true;
            mic.touch(ACTION_DOWN);
            mic.touch(ACTION_MOVE, -1000, 50, 40);
            mic.timer.run();
            mic.touch(ACTION_UP);
            mic.touch(ACTION_DOWN);
            mic.touch(ACTION_UP, 50, 50, ViewConfiguration.getLongPressTimeout() + 1);
            mic.timer.run();
            assertEquals("start ", mic.events.toString());
        });
    }

    private void set(ChatsActivity activity, String name, Object value) throws Exception {
        Field field = ChatsActivity.class.getDeclaredField(name);
        field.setAccessible(true);
        field.set(activity, value);
    }

    private ChatsActivity fixture() throws Exception {
        Context app = runner.getTargetContext();
        Intent intent = new Intent(app, ChatsActivity.class);
        ChatsActivity chat = (ChatsActivity) runner.newActivity(ChatsActivity.class, app, new Binder(),
                (Application) app.getApplicationContext(), intent,
                app.getPackageManager().getActivityInfo(intent.getComponent(), 0), "Test", null, null, null);
        set(chat, "prefs", app.getSharedPreferences("voice-test", 0));
        set(chat, "selected", "thread");
        set(chat, "chat", new JSONObject().put("selfChat", true));
        return chat;
    }

    @Test public void heldComposerKeepsTheTouchTargetAndShowsCancelOnNarrowScreens() throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            ChatsActivity chat = fixture();
            Method composer = ChatsActivity.class.getDeclaredMethod("composerBar");
            composer.setAccessible(true);
            ViewGroup bar = (ViewGroup) composer.invoke(chat);
            ViewGroup trailing = (ViewGroup) bar.getChildAt(2);
            View mic = trailing.getChildAt(0);
            Method show = ChatsActivity.class.getDeclaredMethod("showRecordingControls", boolean.class);
            show.setAccessible(true);
            show.invoke(chat, true);
            bar.measure(View.MeasureSpec.makeMeasureSpec(MycelUi.dp(chat, 320), View.MeasureSpec.EXACTLY),
                    View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
            bar.layout(0, 0, bar.getMeasuredWidth(), bar.getMeasuredHeight());
            assertEquals(1, trailing.getChildCount());
            assertSame(mic, trailing.getChildAt(0));
            assertTrue(mic.isEnabled());
            ViewGroup box = (ViewGroup) bar.getChildAt(1);
            ViewGroup controls = (ViewGroup) box.getChildAt(2);
            assertEquals(View.VISIBLE, controls.getVisibility());
            TextView hint = (TextView) controls.getChildAt(2);
            assertEquals(chat.getString(R.string.media_slide_cancel), hint.getText().toString());
            assertTrue(hint.getWidth() > 0 && hint.getRight() <= controls.getWidth());
            assertTrue(hint.getLayout().getHeight() <= hint.getHeight());
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }

    @Test public void failedSendOnlyRestoresIntoAnUnchangedEmptyComposer() throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            Context app = runner.getTargetContext();
            SharedPreferences prefs = app.getSharedPreferences("voice-test", 0);
            ChatsActivity chat = fixture();
            Method done = ChatsActivity.class.getDeclaredMethod(
                    "voiceSent", String.class, String.class, File.class, boolean.class);
            done.setAccessible(true);
            for (String key : new String[]{"", "draft/thread", "attachment/thread", "reply/thread"}) {
                File file = File.createTempFile("voice", ".m4a", app.getCacheDir());
                try {
                    prefs.edit().clear().putString(key, "new").commit();
                    done.invoke(chat, "thread", "", file, false);
                    assertEquals("new", prefs.getString(key, ""));
                    assertEquals(key.isEmpty(), file.exists());
                    if (key.isEmpty()) assertEquals(Uri.fromFile(file).toString(), prefs.getString("attachment/thread", ""));
                } finally {
                    prefs.edit().clear().commit();
                    file.delete();
                }
            }
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }
}
