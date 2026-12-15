package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.widget.LinearLayout;
import java.util.function.Consumer;

/** Pinch and pan an upright, downsampled image. The round preview exports the square under it. */
final class PhotoPanel extends View {
    private final Bitmap bitmap;
    private final Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.ANTI_ALIAS_FLAG);
    private final ScaleGestureDetector scaler;
    private final boolean editing;
    private float zoom = 1, x, y, lastX, lastY;

    static void show(Activity activity, Bitmap photo, Consumer<Bitmap> save) {
        Dialog dialog = new Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen);
        LinearLayout root = MycelUi.column(activity);
        root.setFitsSystemWindows(true);
        root.setPadding(0, MycelUi.dp(activity, 24), 0, MycelUi.dp(activity, 32));
        root.setGravity(Gravity.CENTER_HORIZONTAL);
        PhotoPanel panel = new PhotoPanel(activity, photo, save != null);
        root.addView(panel, new LinearLayout.LayoutParams(-1, 0, 1));
        LinearLayout controls = MycelUi.row(activity);
        android.widget.Button cancel = MycelUi.button(activity, save == null ? "Close" : "Cancel", MycelUi.QUIET, dialog::dismiss);
        cancel.setTextColor(Color.WHITE);
        controls.addView(cancel);
        controls.addView(MycelUi.button(activity, "−", MycelUi.QUIET, () -> panel.scale(0.8f)));
        controls.addView(MycelUi.button(activity, "+", MycelUi.QUIET, () -> panel.scale(1.25f)));
        for (int i = 1; i <= 2; i++) {
            android.widget.Button button = (android.widget.Button) controls.getChildAt(i);
            button.setMinWidth(MycelUi.dp(activity, 48));
            button.setTextColor(Color.WHITE);
            button.setContentDescription(i == 1 ? "Zoom out" : "Zoom in");
        }
        if (save != null) controls.addView(MycelUi.button(activity, "Save", MycelUi.PRIMARY, () -> {
            if (panel.getWidth() == 0 || panel.getHeight() == 0) return;
            Bitmap crop = Bitmap.createBitmap(ProfilePhoto.SIDE, ProfilePhoto.SIDE, Bitmap.Config.ARGB_8888);
            panel.drawImage(new Canvas(crop), ProfilePhoto.SIDE / panel.side());
            dialog.dismiss();
            save.accept(crop);
        }));
        root.addView(controls);
        dialog.setContentView(root);
        dialog.show();
    }

    private PhotoPanel(Activity activity, Bitmap image, boolean editing) {
        super(activity);
        this.editing = editing;
        bitmap = image;
        setContentDescription(editing ? "Move and zoom your photo" : "Photo");
        scaler = new ScaleGestureDetector(activity, new ScaleGestureDetector.SimpleOnScaleGestureListener() {
            @Override public boolean onScale(ScaleGestureDetector detector) {
                scale(detector.getScaleFactor());
                return true;
            }
        });
    }

    private float side() { return Math.min(getWidth(), getHeight()) * .88f; }
    private void scale(float factor) { zoom = Math.max(1, Math.min(6, zoom * factor)); invalidate(); }

    private void drawImage(Canvas canvas, float ratio) {
        float w = bitmap.getWidth(), h = bitmap.getHeight();
        float scale = zoom * (editing ? side() / Math.min(w, h) : Math.min(getWidth() / w, getHeight() / h));
        float dx = Math.max(0, (w * scale - (editing ? side() : getWidth())) / 2);
        float dy = Math.max(0, (h * scale - (editing ? side() : getHeight())) / 2);
        x = Math.max(-dx, Math.min(dx, x));
        y = Math.max(-dy, Math.min(dy, y));
        float left = canvas.getWidth() / 2f + ratio * (x - w * scale / 2);
        float top = canvas.getHeight() / 2f + ratio * (y - h * scale / 2);
        canvas.drawBitmap(bitmap, null, new RectF(left, top, left + w * scale * ratio, top + h * scale * ratio), paint);
    }

    @Override protected void onDraw(Canvas canvas) {
        drawImage(canvas, 1);
        if (editing) {
            android.graphics.Path mask = new android.graphics.Path();
            mask.addCircle(getWidth() / 2f, getHeight() / 2f, side() / 2, android.graphics.Path.Direction.CW);
            canvas.save();
            canvas.clipOutPath(mask);
            canvas.drawColor(0xb0000000);
            canvas.restore();
        }
    }

    @Override public boolean onTouchEvent(MotionEvent event) {
        scaler.onTouchEvent(event);
        if (event.getActionMasked() == MotionEvent.ACTION_MOVE && !scaler.isInProgress()) {
            x += event.getX() - lastX;
            y += event.getY() - lastY;
            invalidate();
        }
        lastX = event.getX();
        lastY = event.getY();
        return true;
    }
}
