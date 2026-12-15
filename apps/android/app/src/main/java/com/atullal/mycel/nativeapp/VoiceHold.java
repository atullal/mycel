package com.atullal.mycel.nativeapp;

import android.view.HapticFeedbackConstants;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;

import java.util.function.BooleanSupplier;
import java.util.function.Consumer;

/** Keep the microphone under the finger until release. A tap still uses the accessible click. */
final class VoiceHold implements View.OnTouchListener, View.OnAttachStateChangeListener, Runnable {
    private final View button;
    private final BooleanSupplier begin;
    private final Consumer<Boolean> finish;
    private final int slop, cancelDistance;
    private float startX, startY;
    private boolean pending, holding;

    VoiceHold(View button, BooleanSupplier begin, Consumer<Boolean> finish) {
        this.button = button;
        this.begin = begin;
        this.finish = finish;
        slop = ViewConfiguration.get(button.getContext()).getScaledTouchSlop();
        cancelDistance = MycelUi.dp(button.getContext(), 56);
        button.setOnTouchListener(this);
        button.addOnAttachStateChangeListener(this);
    }

    @Override public void run() {
        if (!pending) return;
        pending = false;
        holding = begin.getAsBoolean();
        if (holding) button.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        else button.setPressed(false);
    }

    @Override public boolean onTouch(View view, MotionEvent event) {
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
                cancel();
                pending = true;
                startX = event.getRawX();
                startY = event.getRawY();
                button.setPressed(true);
                button.postDelayed(this, ViewConfiguration.getLongPressTimeout());
                break;
            case MotionEvent.ACTION_MOVE:
            case MotionEvent.ACTION_UP:
                boolean up = event.getActionMasked() == MotionEvent.ACTION_UP;
                if (holding && Math.hypot(event.getRawX() - startX, event.getRawY() - startY) >= cancelDistance) {
                    // Once canceled, moving back over the mic must never send.
                    cancel();
                    button.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
                } else if (pending && (event.getX() < -slop || event.getX() >= button.getWidth() + slop
                        || event.getY() < -slop || event.getY() >= button.getHeight() + slop)) {
                    cancel();
                } else if (up) {
                    // A stalled UI thread can deliver UP before the long-press callback.
                    // Never turn that delayed release into a hands-free recording.
                    boolean tap = pending && event.getEventTime() - event.getDownTime()
                            < ViewConfiguration.getLongPressTimeout();
                    end(true);
                    if (tap) button.performClick();
                }
                break;
            case MotionEvent.ACTION_POINTER_DOWN:
            case MotionEvent.ACTION_CANCEL:
            case MotionEvent.ACTION_OUTSIDE:
                cancel();
                break;
        }
        return true;
    }

    private void end(boolean send) {
        button.removeCallbacks(this);
        pending = false;
        button.setPressed(false);
        if (holding) {
            holding = false;
            finish.accept(send);
        }
    }

    void cancel() { end(false); }

    @Override public void onViewDetachedFromWindow(View view) { cancel(); }
    @Override public void onViewAttachedToWindow(View view) {}
}
