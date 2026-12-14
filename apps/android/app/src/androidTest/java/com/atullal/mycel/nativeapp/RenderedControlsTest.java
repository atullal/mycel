package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Typeface;
import android.view.View;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.core.graphics.ColorUtils;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.util.concurrent.FutureTask;

import org.junit.Test;
import org.junit.runner.RunWith;

/** Measure the production controls without opening a profile or connecting to a peer. */
@RunWith(AndroidJUnit4.class)
public final class RenderedControlsTest {
    private final Context app = InstrumentationRegistry.getInstrumentation().getTargetContext();

    private static void onMain(Runnable check) throws Exception {
        FutureTask<Void> task = new FutureTask<>(check, null);
        InstrumentationRegistry.getInstrumentation().runOnMainSync(task);
        task.get();
    }

    private Context themed(boolean dark, float scale) {
        Configuration config = new Configuration(app.getResources().getConfiguration());
        config.uiMode = (config.uiMode & ~Configuration.UI_MODE_NIGHT_MASK)
                | (dark ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO);
        config.fontScale = scale;
        if (android.os.Build.VERSION.SDK_INT >= 31) config.fontWeightAdjustment = 0;
        return app.createConfigurationContext(config);
    }

    private static void measure(View view, int width, int height) {
        view.measure(View.MeasureSpec.makeMeasureSpec(width, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(height, View.MeasureSpec.EXACTLY));
        view.layout(0, 0, width, height);
    }

    @Test
    public void connectionLockupCentersTheVisibleMarkAndWordInAFullWidthRow() throws Exception {
        onMain(() -> {
            LinearLayout logo = MycelUi.lockup(app, 88, true);
            measure(logo, MycelUi.dp(app, 360), MycelUi.dp(app, 88));
            View mark = logo.getChildAt(0), wordmark = logo.getChildAt(1);
            assertEquals(logo.getWidth(), mark.getLeft() + wordmark.getRight(), 1);
            assertEquals(mark.getHeight(), wordmark.getHeight());
        });
    }

    @Test
    public void profileInitialsStayInsideTheRingAtLargeTextInBothDirections() throws Exception {
        onMain(() -> {
            Context context = themed(false, 1.5f);
            for (int direction : new int[]{View.LAYOUT_DIRECTION_LTR, View.LAYOUT_DIRECTION_RTL}) {
                FrameLayout profile = MycelUi.profileButton(context, "fixture", "River Iris", "You", null);
                profile.setLayoutDirection(direction);
                int size = MycelUi.dp(context, 48);
                measure(profile, size, size);
                View ring = profile.getChildAt(0);
                FrameLayout avatar = (FrameLayout) profile.getChildAt(1);
                TextView initials = (TextView) ((FrameLayout) avatar.getChildAt(0)).getChildAt(0);
                assertEquals("RI", initials.getText().toString());
                assertEquals(context.getResources().getFont(R.font.inter_semibold), initials.getPaint().getTypeface());
                assertEquals(MycelUi.dp(context, 40), ring.getWidth());
                assertEquals(MycelUi.dp(context, 28), avatar.getWidth());
                assertEquals(avatar.getWidth(), avatar.getHeight());
                assertEquals(avatar.getLeft() - ring.getLeft(), ring.getRight() - avatar.getRight(), 1);
                assertEquals(avatar.getTop() - ring.getTop(), ring.getBottom() - avatar.getBottom(), 1);
            }
        });
    }

    @Test
    public void searchHintStaysLegibleAndUsesTheBundledBodyFace() throws Exception {
        onMain(() -> {
            for (boolean dark : new boolean[]{false, true}) {
                Context c = themed(dark, 1.5f);
                EditText field = MycelUi.searchInput(c, "Search");
                assertEquals(c.getResources().getFont(R.font.inter_regular), field.getPaint().getTypeface());
                int ground = MycelUi.color(c, R.color.mycel_surface_3);
                assertTrue(ColorUtils.calculateContrast(field.getCurrentHintTextColor(), ground) >= 4.5);
            }
        });
    }

    @Test
    public void everyTextPaintUsesTheExpectedBundledFaceAndScaledSize() throws Exception {
        onMain(() -> {
            for (float scale : new float[]{1f, 1.5f}) {
                Context c = themed(false, scale);
                for (MycelUi.Type role : MycelUi.Type.values()) {
                    TextView text = MycelUi.text(c, "Mycel", role, 0xff000000);
                    int id = role.display ? (role.weight == 700 ? R.font.inter_display_bold : R.font.inter_display_semibold)
                            : role.weight == 400 ? R.font.inter_regular
                            : role.weight == 500 ? R.font.inter_medium
                            : role.weight == 600 ? R.font.inter_semibold : R.font.inter_bold;
                    Typeface font = text.getPaint().getTypeface();
                    assertEquals(role.name(), c.getResources().getFont(id), font);
                    assertEquals(role.name(), c.getResources().getDimension(role.size), text.getTextSize(), 0.1f);
                }
            }
        });
    }

    @Test
    public void bubbleFollowsTheViewportWhenItScrollsAndResizes() throws Exception {
        onMain(() -> {
            View viewport = new View(app);
            measure(viewport, 100, 240);
            View bubble = new View(app) {
                @Override public void getLocationInWindow(int[] location) {
                    location[0] = 0;
                    location[1] = getTop();
                }
            };
            ChatAppearance colors = new ChatAppearance(app, "pine");
            MineBubble fill = new MineBubble(viewport, bubble, colors, 12, 12, 12, 12);
            fill.setBounds(0, 0, 100, 40);
            Bitmap image = Bitmap.createBitmap(100, 40, Bitmap.Config.ARGB_8888);
            Canvas canvas = new Canvas(image);
            fill.draw(canvas);
            assertEquals(0, image.getPixel(0, 0));
            int upper = image.getPixel(50, 5);
            bubble.offsetTopAndBottom(200);
            fill.draw(canvas);
            int lower = image.getPixel(50, 5);
            assertTrue(ColorUtils.calculateContrast(colors.ink, lower) >= 4.5);
            if (MycelUi.increasedContrast(app)) assertEquals(upper, lower);
            else {
                assertNotEquals(upper, lower);
                measure(viewport, 100, 480);
                fill.draw(canvas);
                assertNotEquals(lower, image.getPixel(50, 5));
            }
        });
    }
}
