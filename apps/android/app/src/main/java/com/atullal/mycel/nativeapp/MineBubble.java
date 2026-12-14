package com.atullal.mycel.nativeapp;

import android.graphics.Canvas;
import android.graphics.ColorFilter;
import android.graphics.LinearGradient;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.graphics.Rect;
import android.graphics.RectF;
import android.graphics.Shader;
import android.graphics.drawable.Drawable;
import android.view.View;

/** A rounded slice of the visible conversation's gradient, including the bubble padding. */
final class MineBubble extends Drawable {
    private final View viewport;
    private final View bubble;
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private final Path path = new Path();
    private final Matrix offset = new Matrix();
    private final int[] location = new int[2];
    private final float[] radii;
    private final ChatAppearance colors;
    private int height;

    MineBubble(View viewport, View bubble, ChatAppearance colors, float tl, float tr, float br, float bl) {
        this.viewport = viewport;
        this.bubble = bubble;
        this.colors = colors;
        radii = new float[] {tl, tl, tr, tr, br, br, bl, bl};
        paint.setColor(colors.middle);
    }

    @Override
    protected void onBoundsChange(Rect bounds) {
        path.rewind();
        path.addRoundRect(new RectF(bounds), radii, Path.Direction.CW);
    }

    @Override
    public void draw(Canvas canvas) {
        int h = viewport.getHeight();
        if (height != h) {
            height = h;
            paint.setShader(h > 0 && colors.top != colors.bottom
                    ? new LinearGradient(0, 0, 0, h, colors.top, colors.bottom, Shader.TileMode.CLAMP)
                    : null);
        }
        if (paint.getShader() != null) {
            viewport.getLocationInWindow(location);
            int origin = location[1];
            bubble.getLocationInWindow(location);
            offset.setTranslate(0, origin - location[1]);
            paint.getShader().setLocalMatrix(offset);
        }
        canvas.drawPath(path, paint);
    }

    @Override public void setAlpha(int alpha) { paint.setAlpha(alpha); invalidateSelf(); }
    @Override public void setColorFilter(ColorFilter filter) { paint.setColorFilter(filter); invalidateSelf(); }
    @Override public int getOpacity() { return PixelFormat.TRANSLUCENT; }
}
