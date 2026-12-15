package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.view.ContextThemeWrapper;
import android.view.View;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;

import java.io.File;
import java.io.FileOutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.Callable;
import java.util.concurrent.FutureTask;

import org.json.JSONArray;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Drive the production review body without starting an activity, node or real profile. */
@RunWith(AndroidJUnit4.class)
public final class DirectSharingTest {
    private static void onMain(Callable<Void> check) throws Exception {
        FutureTask<Void> task = new FutureTask<>(check);
        InstrumentationRegistry.getInstrumentation().runOnMainSync(task);
        task.get();
    }

    private Context context(String language, float scale) {
        Context app = InstrumentationRegistry.getInstrumentation().getTargetContext();
        Configuration config = new Configuration(app.getResources().getConfiguration());
        config.setLocale(Locale.forLanguageTag(language));
        config.fontScale = scale;
        return new ContextThemeWrapper(app.createConfigurationContext(config), R.style.MycelTheme);
    }

    private static JSONObject device(int index) throws Exception {
        // Same names and ID prefixes. The full ID is needed to distinguish them.
        return new JSONObject().put("id", String.format(Locale.ROOT, "%064x", index))
                .put("name", "Laptop").put("role", "companion").put("state", "linked");
    }

    private static JSONObject offer() throws Exception {
        return new JSONObject().put("step", "accept").put("name", "Ana").put("devices", new JSONArray());
    }

    private static Button action(LinearLayout body) {
        return (Button) body.getChildAt(body.getChildCount() - 1);
    }

    private static String text(LinearLayout body) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < body.getChildCount(); i++)
            out.append(((TextView) body.getChildAt(i)).getText()).append('\n');
        return out.toString();
    }

    @Test
    public void acceptRequiresLocalSelectionOnlyWhenSenderHasNone() throws Exception {
        onMain(() -> {
            Context c = context("en", 1f);
            List<JSONArray> submitted = new ArrayList<>();
            JSONArray unavailable = new JSONArray().put(device(1).put("role", "owner"))
                    .put(device(2).put("state", "granting")).put(device(3).put("state", "revoking"));
            LinearLayout blocked = DirectSharing.reviewBody(c, offer(), unavailable, submitted::add);
            assertTrue(text(blocked).contains(c.getString(R.string.direct_link_first)));
            assertFalse(blocked.getChildAt(blocked.getChildCount() - 1) instanceof Button);
            JSONObject nonempty = offer().put("devices", new JSONArray().put(device(9)));
            for (JSONObject preview : new JSONObject[]{null, nonempty}) {
                Button next = action(DirectSharing.reviewBody(c, preview, unavailable, submitted::add));
                assertTrue(next.isEnabled());
                next.performClick();
                next.performClick();
            }
            assertEquals(2, submitted.size());
            for (JSONArray ids : submitted) assertEquals(0, ids.length());
            return null;
        });
    }

    @Test
    public void resendShowsSignedLocalChoicesAndNeverDisplaysTheCode() throws Exception {
        Context c = context("es", 1f);
        for (String step : new String[]{"offer", "response", "receipt"}) {
            JSONObject state = new JSONObject().put("step", step).put("code", "synthetic");
            assertNull(DirectSharing.sendDetails(c, state));
            JSONArray devices = new JSONArray();
            state.put("devices", devices);
            assertTrue(DirectSharing.sendDetails(c, state).contains(c.getString(R.string.settings_no_device)));
            devices.put(device(1).put("name", "River\n\u202eLaptop")).put(device(2));
            String detail = DirectSharing.sendDetails(c, state);
            assertTrue(detail.contains(c.getString(R.string.direct_ours)));
            assertTrue(detail.contains("River Laptop"));
            assertTrue(detail.contains(device(1).getString("id")));
            assertTrue(detail.contains(device(2).getString("id")));
            assertFalse(detail.contains("synthetic"));
            assertFalse(detail.contains("\u202e"));
        }
    }

    @Test
    public void pickerKeepsChoicesAtSixAndOnlySubmitsExplicitCompanions() throws Exception {
        onMain(() -> {
            JSONArray local = new JSONArray().put(device(8).put("role", "owner"))
                    .put(device(9).put("state", "revoking"));
            for (int i = 1; i <= 7; i++) local.put(device(i));
            List<JSONArray> submitted = new ArrayList<>();
            LinearLayout body = DirectSharing.reviewBody(context("en", 1f), offer(), local, submitted::add);
            List<CheckBox> boxes = new ArrayList<>();
            for (int i = 0; i < body.getChildCount(); i++) {
                View child = body.getChildAt(i);
                if (child instanceof CheckBox) boxes.add((CheckBox) child);
            }
            assertEquals(7, boxes.size());
            for (CheckBox box : boxes) assertFalse(box.isChecked());
            Button next = action(body);
            assertFalse(next.isEnabled());
            next.performClick();
            for (int i = 0; i < 6; i++) boxes.get(i).performClick();
            assertTrue(next.isEnabled());
            assertFalse(boxes.get(6).isEnabled());
            for (int i = 0; i < 6; i++) {
                assertTrue(boxes.get(i).isChecked());
                assertTrue(boxes.get(i).isEnabled());
                boxes.get(i).performClick();
            }
            assertFalse(next.isEnabled());
            assertTrue(boxes.get(6).isEnabled());
            boxes.get(6).performClick();
            assertTrue(submitted.isEmpty());
            next.performClick();
            assertEquals(1, submitted.size());
            assertEquals(1, submitted.get(0).length());
            assertEquals(device(7).getString("id"), submitted.get(0).getString(0));
            return null;
        });
    }

    @Test
    public void signedListsRemainFixedAndUnknownOrIncompleteStepsHaveNoAction() throws Exception {
        onMain(() -> {
            Context c = context("es", 1.3f);
            List<JSONArray> submitted = new ArrayList<>();
            JSONObject preview = offer().put("devices", new JSONArray().put(device(1)))
                    .put("ownDevices", new JSONArray().put(device(2)));
            for (String step : new String[]{"authorize", "finish"}) {
                preview.put("step", step);
                LinearLayout body = DirectSharing.reviewBody(c, preview, null, submitted::add);
                assertTrue(text(body).contains(device(1).getString("id")));
                assertTrue(text(body).contains(device(2).getString("id")));
                for (int i = 0; i < body.getChildCount(); i++)
                    assertFalse(body.getChildAt(i) instanceof CheckBox);
                action(body).performClick();
            }
            assertEquals(2, submitted.size());
            for (JSONArray ids : submitted) assertEquals(0, ids.length());
            for (JSONObject invalid : new JSONObject[]{preview.put("step", "future"),
                    offer().put("step", "authorize"), offer().put("devices", new JSONArray().put("bad"))}) {
                LinearLayout body = DirectSharing.reviewBody(c, invalid, null, submitted::add);
                assertTrue(text(body).contains(c.getString(R.string.direct_invalid)));
                assertFalse(body.getChildAt(body.getChildCount() - 1) instanceof Button);
            }
            return null;
        });
    }

    @Test
    public void duplicateNamesAndRtlContentKeepIdsVisibleAtLargeText() throws Exception {
        onMain(() -> {
            for (String language : new String[]{"en", "es"}) {
                Context c = context(language, 1.3f);
                JSONObject preview = offer().put("devices", new JSONArray().put(device(1)));
                JSONArray local = new JSONArray();
                for (int i = 2; i <= 3; i++)
                    local.put(device(i).put("name", "مكتبة\u202e\n · River Iris · Laptop"));
                LinearLayout body = DirectSharing.reviewBody(c, preview, local, ids -> fail());
                body.setBackgroundColor(MycelUi.color(c, R.color.mycel_raised));
                body.measure(View.MeasureSpec.makeMeasureSpec(MycelUi.dp(c, 320), View.MeasureSpec.EXACTLY),
                        View.MeasureSpec.makeMeasureSpec(0, View.MeasureSpec.UNSPECIFIED));
                body.layout(0, 0, body.getMeasuredWidth(), body.getMeasuredHeight());
                assertEquals("es".equals(language) ? "Continuar" : "Continue", action(body).getText().toString());
                assertFalse(text(body).contains("\u202e"));
                for (int i = 1; i <= 3; i++) assertTrue(text(body).contains(device(i).getString("id")));
                for (int i = 0; i < body.getChildCount(); i++) {
                    TextView row = (TextView) body.getChildAt(i);
                    assertTrue(row.getLineCount() > 0);
                    for (int j = 0; j < row.getLineCount(); j++)
                        assertEquals(0, row.getLayout().getEllipsisCount(j));
                    assertEquals(row.getText().length(), row.getLayout().getLineEnd(row.getLineCount() - 1));
                }
                if ("true".equals(InstrumentationRegistry.getArguments().getString("mycelCapture"))) {
                    Bitmap image = Bitmap.createBitmap(body.getWidth(), body.getHeight(), Bitmap.Config.ARGB_8888);
                    body.draw(new Canvas(image));
                    try (FileOutputStream out = new FileOutputStream(
                            new File(c.getFilesDir(), "direct-sharing-" + language + ".png"))) {
                        assertTrue(image.compress(Bitmap.CompressFormat.PNG, 100, out));
                    } finally {
                        image.recycle();
                    }
                }
            }
            return null;
        });
    }
}
