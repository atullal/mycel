package com.atullal.mycel.nativeapp;

import static org.junit.Assert.*;
import android.app.Application;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.os.Binder;
import android.view.View;
import android.widget.EditText;
import android.widget.FrameLayout;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.concurrent.FutureTask;
import org.json.JSONObject;
import org.junit.Test;
import org.junit.runner.RunWith;

/** No real profiles, camera, audio or networking. */
@RunWith(AndroidJUnit4.class)
public final class LinkedCopyTest {
    private final Instrumentation runner = InstrumentationRegistry.getInstrumentation();

    private static void set(ChatsActivity activity, String field, Object value) throws Exception {
        Field f = ChatsActivity.class.getDeclaredField(field);
        f.setAccessible(true);
        f.set(activity, value);
    }

    private static Object call(String name, JSONObject arg) throws Exception {
        Method m = ChatsActivity.class.getDeclaredMethod(name, JSONObject.class);
        m.setAccessible(true);
        return m.invoke(null, arg);
    }

    private static void refresh(ChatsActivity app, String method) throws Exception {
        Method m = ChatsActivity.class.getDeclaredMethod(method);
        m.setAccessible(true);
        m.invoke(app);
    }

    @Test
    public void linkedSharingCodeRemainsPlainText() throws Exception {
        JSONObject message = new JSONObject().put("body","MD1-ABCDEF").put("displayBody","spoof");
        assertEquals(true, call("isShareCode", message));
        Context context = runner.getTargetContext();
        assertEquals(context.getString(R.string.direct_preview), ChatsActivity.displayBody(context, message));
        message.put("linkedCopy",true);
        assertEquals(false, call("isShareCode", message));
        assertEquals("MD1-ABCDEF", ChatsActivity.displayBody(context, message));
    }

    @Test
    public void linkedGrantsGateTextAndAlwaysForbidQuotedReplies() throws Exception {
        JSONObject chat = new JSONObject().put("linkedCopy",true).put("active",true);
        for (String role : new String[]{"readOnly", "read_only", "", "member", "keeper"}) {
            chat.put("myRole", role);
            assertEquals("member".equals(role),call("canSendText",chat));
            assertEquals(false, call("canReply",chat));
        }
        chat.put("myRole", "member").put("request",true);
        assertEquals(false, call("canSendText",chat));
        chat.put("request",false).put("active",false);
        assertEquals(false, call("canSendText",chat));
        chat.put("active",true).put("linkedCopy",false);
        assertEquals(true, call("canReply",chat));
    }

    @Test
    public void mirroredComposerHasNoAttachmentOrMicAndSendsOnlyNonblankText() throws Exception {
        FutureTask<Void> task = new FutureTask<>(() -> {
            Context ctx = runner.getTargetContext();
            Intent intent = new Intent(ctx, ChatsActivity.class);
            ActivityInfo info = ctx.getPackageManager().getActivityInfo(intent.getComponent(), 0);
            ChatsActivity app = (ChatsActivity) runner.newActivity(ChatsActivity.class, ctx, new Binder(),
                    (Application) ctx.getApplicationContext(), intent, info, "Test", null, null, null);
            FrameLayout leading = new FrameLayout(app), trailing = new FrameLayout(app);
            EditText draft = new EditText(app);
            set(app,"appearance",new ChatAppearance(app,""));
            set(app,"chat",new JSONObject().put("active",true).put("linkedCopy",true).put("myRole","member"));
            set(app,"leadSlot",leading);
            set(app,"trailSlot",trailing);
            set(app,"composer",draft);
            refresh(app,"updateLeading");
            assertEquals(View.GONE,leading.getVisibility());
            assertEquals(0,leading.getChildCount());
            for (String text : new String[]{"","  ","Hello","","Again"}) {
                draft.setText(text);
                refresh(app, "updateTrailing");
                boolean empty = text.trim().isEmpty();
                assertEquals(empty ? View.INVISIBLE : View.VISIBLE, trailing.getVisibility());
                if (!empty) {
                    assertEquals(1, trailing.getChildCount());
                    assertEquals("Send", trailing.getChildAt(0).getContentDescription());
                }
            }
            return null;
        });
        runner.runOnMainSync(task);
        task.get();
    }
}
