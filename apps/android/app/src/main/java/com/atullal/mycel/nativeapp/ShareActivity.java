package com.atullal.mycel.nativeapp;

import android.app.Activity;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.Parcelable;
import android.provider.OpenableColumns;
import android.text.Editable;
import android.text.TextWatcher;
import android.text.format.Formatter;
import android.util.Patterns;
import android.util.Size;
import android.view.Gravity;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import androidx.core.content.pm.ShortcutManagerCompat;
import androidx.core.graphics.Insets;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.view.WindowInsetsCompat;
import androidx.core.view.WindowInsetsControllerCompat;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Sharing into Mycel (SCREENS.md section 16, Paper 06 and 07). The system share sheet lands here:
 * a Direct Share target goes straight to its chat; Mycel's own icon shows Send to, the chats
 * most recent first with Find a chat. The chosen chat opens with the item staged above the
 * composer, and nothing sends until Send.
 */
public final class ShareActivity extends Activity {
    /** ChatsActivity stages the shared item in the chat named by the intent's data. */
    static final String ACTION_SHARE_INTO = "com.atullal.mycel.SHARE_INTO";

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<JSONObject> chats = new ArrayList<>();
    private ArrayList<Uri> streams = new ArrayList<>();
    private String text, subject, type;
    private FrameLayout slot;
    private LinearLayout list;
    private String query = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (!read(getIntent())) {
            android.widget.Toast.makeText(this, R.string.share_nothing, android.widget.Toast.LENGTH_SHORT).show();
            finish();
            return;
        }
        String shortcut = getIntent().getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID);
        if (shortcut != null && !shortcut.isEmpty()) {
            handOff(shortcut);
            return;
        }
        setTitle(R.string.share_title);
        build();
        load();
    }

    @Override
    protected void onDestroy() {
        worker.shutdownNow();
        super.onDestroy();
    }

    // ------------------------------------------------------------------ the shared item

    /** Reads what's shared; false if there's nothing Mycel can send. */
    private boolean read(Intent intent) {
        String action = intent.getAction();
        type = intent.getType();
        text = intent.getStringExtra(Intent.EXTRA_TEXT);
        subject = intent.getStringExtra(Intent.EXTRA_SUBJECT);
        if (Intent.ACTION_SEND.equals(action)) {
            Uri one = stream(intent);
            if (one != null) streams.add(one);
        } else if (Intent.ACTION_SEND_MULTIPLE.equals(action)) {
            ArrayList<Uri> many = streams(intent);
            if (many != null) for (Uri u : many) if (u != null) streams.add(u);
        }
        if (streams.isEmpty() && intent.getClipData() != null) {
            ClipData clip = intent.getClipData();
            for (int i = 0; i < clip.getItemCount(); i++) {
                Uri u = clip.getItemAt(i).getUri();
                if (u != null) streams.add(u);
            }
        }
        boolean hasText = text != null && !text.trim().isEmpty();
        return !streams.isEmpty() || hasText;
    }

    @SuppressWarnings("deprecation")
    private static Uri stream(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) return intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class);
        Parcelable p = intent.getParcelableExtra(Intent.EXTRA_STREAM);
        return p instanceof Uri ? (Uri) p : null;
    }

    @SuppressWarnings("deprecation")
    private static ArrayList<Uri> streams(Intent intent) {
        if (Build.VERSION.SDK_INT >= 33) return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri.class);
        return intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
    }

    /** Opens the chat with the item staged; the read grants travel with the intent. */
    private void handOff(String chatId) {
        Intent into = new Intent(this, ChatsActivity.class)
                .setAction(ACTION_SHARE_INTO)
                .setData(new Uri.Builder().scheme("mycel-inbox").authority("chat").appendPath(chatId).build())
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        if (text != null) into.putExtra(Intent.EXTRA_TEXT, text);
        if (subject != null) into.putExtra(Intent.EXTRA_SUBJECT, subject);
        if (!streams.isEmpty()) {
            into.putParcelableArrayListExtra(Intent.EXTRA_STREAM, streams);
            ClipData clip = ClipData.newRawUri(null, streams.get(0));
            for (int i = 1; i < streams.size(); i++) clip.addItem(new ClipData.Item(streams.get(i)));
            into.setClipData(clip);
            into.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        }
        if (type != null) into.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {type});
        startActivity(into);
        ChatShortcuts.reportUsed(this, chatId);
        finish();
    }

    // ------------------------------------------------------------------ screen

    private int ink, ink2, ground;

    private void build() {
        ink = MycelUi.color(this, R.color.mycel_ink);
        ink2 = MycelUi.color(this, R.color.mycel_ink_2);
        ground = MycelUi.color(this, R.color.mycel_bg);
        WindowCompat.setDecorFitsSystemWindows(getWindow(), false);
        getWindow().setStatusBarColor(Color.TRANSPARENT);
        getWindow().setNavigationBarColor(Color.TRANSPARENT);
        WindowInsetsControllerCompat bars = WindowCompat.getInsetsController(getWindow(), getWindow().getDecorView());
        bars.setAppearanceLightStatusBars(!MycelUi.night(this));
        bars.setAppearanceLightNavigationBars(!MycelUi.night(this));

        LinearLayout root = MycelUi.column(this);
        root.setBackgroundColor(ground);
        if (Build.VERSION.SDK_INT >= 28) root.setAccessibilityPaneTitle(getString(R.string.share_title));
        ViewCompat.setOnApplyWindowInsetsListener(root, (v, insets) -> {
            Insets i = insets.getInsets(WindowInsetsCompat.Type.systemBars()
                    | WindowInsetsCompat.Type.displayCutout()
                    | WindowInsetsCompat.Type.ime());
            v.setPadding(i.left, i.top, i.right, i.bottom);
            return WindowInsetsCompat.CONSUMED;
        });
        root.addView(header(), new LinearLayout.LayoutParams(-1, -2));
        root.addView(summary(), new LinearLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams searchAt = new LinearLayout.LayoutParams(-1, -2);
        searchAt.setMargins(MycelUi.dp(this, 16), MycelUi.dp(this, 4), MycelUi.dp(this, 16), MycelUi.dp(this, 8));
        root.addView(search(), searchAt);
        slot = new FrameLayout(this);
        root.addView(slot, new LinearLayout.LayoutParams(-1, 0, 1));
        View loader = MycelUi.loader(this, 48);
        slot.addView(loader, new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER));
        setContentView(root);
    }

    /** Leading Cancel, the centred title; at least 56 high so a large title can wrap. */
    private View header() {
        FrameLayout bar = new FrameLayout(this);
        bar.setMinimumHeight(MycelUi.dp(this, 56));
        TextView title = MycelUi.text(this, getString(R.string.share_title), MycelUi.Type.TITLE, ink);
        title.setGravity(Gravity.CENTER);
        title.setMaxLines(2);
        title.setPadding(MycelUi.dp(this, 96), MycelUi.dp(this, 8), MycelUi.dp(this, 96), MycelUi.dp(this, 8));
        MycelUi.heading(title);
        bar.addView(title, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER_VERTICAL));
        TextView cancel = MycelUi.text(this, getString(R.string.share_cancel), MycelUi.Type.BODY,
                MycelUi.color(this, R.color.mycel_accent));
        cancel.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        cancel.setMinHeight(MycelUi.dp(this, 48));
        cancel.setMinWidth(MycelUi.dp(this, 48));
        cancel.setPadding(MycelUi.dp(this, 16), 0, MycelUi.dp(this, 16), 0);
        cancel.setBackground(MycelUi.pressed(MycelUi.round(Color.TRANSPARENT, MycelUi.dp(this, 10)),
                MycelUi.round(MycelUi.color(this, R.color.mycel_surface_2), MycelUi.dp(this, 10))));
        MycelUi.focusable(cancel);
        cancel.setOnClickListener(v -> {
            setResult(RESULT_CANCELED);
            finish();
        });
        cancel.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(View host, AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName(android.widget.Button.class.getName());
            }
        });
        bar.addView(cancel, new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER_VERTICAL | Gravity.START));
        return bar;
    }

    /** What is being shared: a 56 tile (the photo's thumbnail when there is one) and two lines. */
    private View summary() {
        LinearLayout row = MycelUi.row(this);
        row.setPadding(MycelUi.dp(this, 16), MycelUi.dp(this, 8), MycelUi.dp(this, 16), MycelUi.dp(this, 12));
        FrameLayout tile = new FrameLayout(this);
        tile.setBackground(MycelUi.round(MycelUi.color(this, R.color.mycel_fill), MycelUi.dp(this, 12)));
        tile.setClipToOutline(true);
        String mime = streams.isEmpty() ? null : mimeOf(streams.get(0));
        boolean link = streams.isEmpty() && isLink(text);
        int glyph = streams.isEmpty()
                ? (link ? R.drawable.ic_link : R.drawable.ic_message_circle)
                : mime != null && mime.startsWith("image/") ? R.drawable.ic_image
                : mime != null && mime.startsWith("video/") ? R.drawable.ic_video
                : R.drawable.ic_file;
        tile.addView(MycelUi.glyph(this, glyph, 24, ink2),
                new FrameLayout.LayoutParams(MycelUi.dp(this, 24), MycelUi.dp(this, 24), Gravity.CENTER));
        row.addView(tile, new LinearLayout.LayoutParams(MycelUi.dp(this, 56), MycelUi.dp(this, 56)));
        LinearLayout lines = MycelUi.column(this);
        TextView first = MycelUi.text(this, "", MycelUi.Type.PREVIEW, ink);
        first.setTypeface(MycelUi.medium(this));
        first.setMaxLines(2);
        first.setEllipsize(android.text.TextUtils.TruncateAt.END);
        TextView second = MycelUi.oneLine(MycelUi.text(this, "", MycelUi.Type.META, ink2));
        lines.addView(first, new LinearLayout.LayoutParams(-1, -2));
        LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(-1, -2);
        under.topMargin = MycelUi.dp(this, 2);
        lines.addView(second, under);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(0, -2, 1);
        at.setMarginStart(MycelUi.dp(this, 12));
        row.addView(lines, at);
        row.setFocusable(true);
        row.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);

        if (streams.isEmpty()) {
            String shown = text.trim().replaceAll("\\s+", " ");
            first.setText(shown);
            second.setText(link ? R.string.share_link : R.string.share_text);
            row.setContentDescription(second.getText() + ", " + shown);
            return row;
        }
        Uri firstUri = streams.get(0);
        ImageView thumb = new ImageView(this);
        thumb.setScaleType(ImageView.ScaleType.CENTER_CROP);
        thumb.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        tile.addView(thumb, new FrameLayout.LayoutParams(-1, -1));
        int px = MycelUi.dp(this, 56);
        boolean visual = mime != null && (mime.startsWith("image/") || mime.startsWith("video/"));
        worker.execute(() -> {
            String[] about = about(firstUri);
            Bitmap picture = visual ? thumbnail(firstUri, px) : null;
            main.post(() -> {
                if (isFinishing()) return;
                String name = about[0] == null ? "" : about[0];
                String kind = kind(mime);
                if (streams.size() == 1) {
                    first.setText(name.isEmpty() ? kind : name);
                    second.setText(about[1] == null || name.isEmpty() ? kind : kind + " · " + about[1]);
                } else {
                    boolean photos = allImages();
                    first.setText(photos
                            ? getResources().getQuantityString(R.plurals.share_photos, streams.size(), streams.size())
                            : getResources().getQuantityString(R.plurals.share_items, streams.size(), streams.size()));
                    second.setText(name);
                }
                row.setContentDescription(first.getText() + ", " + second.getText());
                if (picture != null) thumb.setImageBitmap(picture);
            });
        });
        return row;
    }

    private EditText searchField;
    private View clearButton;

    /** Find a chat: fill, radius 20, at least 40 high, with a real Clear search button. */
    private View search() {
        FrameLayout box = new FrameLayout(this);
        EditText field = new EditText(this);
        searchField = field;
        field.setSingleLine(true);
        field.setHint(R.string.share_find);
        field.setHintTextColor(ink2);
        field.setTextColor(ink);
        MycelUi.type(field, MycelUi.Type.BODY);
        field.setMinHeight(MycelUi.dp(this, 40));
        field.setPaddingRelative(MycelUi.dp(this, 40), MycelUi.dp(this, 9), MycelUi.dp(this, 48), MycelUi.dp(this, 9));
        android.graphics.drawable.Drawable rest = MycelUi.round(MycelUi.color(this, R.color.mycel_surface_3), MycelUi.dp(this, 20));
        android.graphics.drawable.Drawable focused = MycelUi.round(MycelUi.color(this, R.color.mycel_raised), MycelUi.dp(this, 20),
                MycelUi.dp(this, 2), MycelUi.color(this, R.color.mycel_focus_ring));
        field.setBackground(rest);
        field.setOnFocusChangeListener((v, has) -> field.setBackground(has ? focused : rest));
        field.setImeOptions(EditorInfo.IME_ACTION_SEARCH);
        field.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setContentDescription(getString(R.string.share_find));
        box.addView(field, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER_VERTICAL));
        ImageView glass = MycelUi.glyph(this, R.drawable.ic_search, 18, ink2);
        FrameLayout.LayoutParams glassAt = new FrameLayout.LayoutParams(MycelUi.dp(this, 18), MycelUi.dp(this, 18),
                Gravity.CENTER_VERTICAL | Gravity.START);
        glassAt.setMarginStart(MycelUi.dp(this, 14));
        box.addView(glass, glassAt);
        FrameLayout clear = MycelUi.iconButton(this, R.drawable.ic_close, 18, ink2, getString(R.string.share_clear_search),
                () -> {
                    field.setText("");
                    field.requestFocus();
                });
        clearButton = clear;
        clear.setVisibility(View.GONE);
        box.addView(clear, new FrameLayout.LayoutParams(MycelUi.dp(this, 48), MycelUi.dp(this, 48),
                Gravity.CENTER_VERTICAL | Gravity.END));
        field.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

            public void onTextChanged(CharSequence s, int start, int before, int count) {}

            public void afterTextChanged(Editable s) {
                query = s.toString();
                clear.setVisibility(query.isEmpty() ? View.GONE : View.VISIBLE);
                draw();
            }
        });
        return box;
    }

    // ------------------------------------------------------------------ chats

    private void load() {
        worker.execute(() -> {
            try {
                if (Core.needsNetworkChoice(this)) {
                    main.post(() -> { if (!isFinishing() && !isDestroyed()) draw(); });
                    return;
                }
                Core.ensureOpen(getApplicationContext());
                JSONArray all = (JSONArray) Core.run("list_conversations", new JSONObject());
                List<JSONObject> shown = new ArrayList<>();
                for (int i = 0; i < all.length(); i++) {
                    JSONObject chat = all.optJSONObject(i);
                    if (chat != null && ChatShortcuts.shareable(chat)) shown.add(chat);
                }
                Collections.sort(shown, (a, b) -> Long.compare(ChatShortcuts.sentAt(b), ChatShortcuts.sentAt(a)));
                main.post(() -> {
                    if (isFinishing()) return;
                    chats.clear();
                    chats.addAll(shown);
                    draw();
                });
            } catch (Exception e) {
                main.post(this::failed);
            }
        });
    }

    private void failed() {
        if (isFinishing()) return;
        slot.removeAllViews();
        LinearLayout box = centred(getString(R.string.share_failed), null);
        android.widget.Button retry = MycelUi.button(this, getString(R.string.share_try_again), MycelUi.SECONDARY, () -> {
            slot.removeAllViews();
            slot.addView(MycelUi.loader(this, 48), new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER));
            load();
        });
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.topMargin = MycelUi.dp(this, 20);
        box.addView(retry, at);
        slot.addView(box, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER));
    }

    private void draw() {
        if (slot == null) return;
        slot.removeAllViews();
        if (chats.isEmpty()) {
            LinearLayout box = centred(getString(R.string.share_no_chats_title), getString(R.string.share_no_chats_body));
            android.widget.Button open = MycelUi.button(this, getString(R.string.share_open_mycel), MycelUi.PRIMARY, () -> {
                startActivity(new Intent(this, ChatsActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                finish();
            });
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
            at.topMargin = MycelUi.dp(this, 20);
            box.addView(open, at);
            slot.addView(box, new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER));
            if (searchField != null) searchField.setVisibility(View.GONE);
            return;
        }
        String filter = query.trim().toLowerCase(Locale.getDefault());
        ScrollView scroll = new ScrollView(this);
        scroll.setClipToPadding(false);
        list = MycelUi.column(this);
        list.setPadding(0, 0, 0, MycelUi.dp(this, 16));
        int shown = 0;
        for (JSONObject chat : chats) {
            String title = MessageAlerts.title(this, chat);
            if (!filter.isEmpty() && !title.toLowerCase(Locale.getDefault()).contains(filter)) continue;
            list.addView(row(chat, title), new LinearLayout.LayoutParams(-1, -2));
            shown++;
        }
        if (shown == 0) {
            TextView none = MycelUi.text(this, getString(R.string.share_no_matches), MycelUi.Type.BODY, ink2);
            none.setGravity(Gravity.CENTER);
            none.setPadding(MycelUi.dp(this, 24), MycelUi.dp(this, 32), MycelUi.dp(this, 24), MycelUi.dp(this, 32));
            none.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
            list.addView(none, new LinearLayout.LayoutParams(-1, -2));
        }
        scroll.addView(list, new FrameLayout.LayoutParams(-1, -2));
        slot.addView(scroll, new FrameLayout.LayoutParams(-1, -1));
    }

    /** A chat: at least 72 high, avatar 48, gap 16, its name and who is in it. */
    private View row(JSONObject chat, String title) {
        LinearLayout r = MycelUi.row(this);
        r.setMinimumHeight(MycelUi.dp(this, 72));
        r.setPadding(MycelUi.dp(this, 16), MycelUi.dp(this, 10), MycelUi.dp(this, 16), MycelUi.dp(this, 10));
        r.addView(MycelUi.chatAvatar(this, chat, 48, null, ground),
                new LinearLayout.LayoutParams(MycelUi.dp(this, 48), MycelUi.dp(this, 48)));
        LinearLayout lines = MycelUi.column(this);
        TextView name = MycelUi.text(this, title, MycelUi.Type.NAME, ink);
        name.setMaxLines(2);
        name.setEllipsize(android.text.TextUtils.TruncateAt.END);
        lines.addView(name, new LinearLayout.LayoutParams(-1, -2));
        String detail = null;
        if (!chat.optBoolean("direct")) {
            int people = 0;
            JSONArray members = chat.optJSONArray("members");
            for (int i = 0; members != null && i < members.length(); i++) {
                JSONObject m = members.optJSONObject(i);
                if (m != null && !"keeper".equals(m.optString("role"))) people++;
            }
            detail = getResources().getQuantityString(R.plurals.share_members, people, people);
            TextView who = MycelUi.oneLine(MycelUi.text(this, detail, MycelUi.Type.PREVIEW, ink2));
            LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(-1, -2);
            under.topMargin = MycelUi.dp(this, 2);
            lines.addView(who, under);
        }
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(0, -2, 1);
        at.setMarginStart(MycelUi.dp(this, 16));
        r.addView(lines, at);
        r.setBackground(MycelUi.pressed(new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT),
                new android.graphics.drawable.ColorDrawable(MycelUi.color(this, R.color.mycel_surface_2))));
        MycelUi.focusable(r);
        r.setContentDescription(detail == null ? title : title + ", " + detail);
        r.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(View host, AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName(android.widget.Button.class.getName());
                info.addAction(new AccessibilityNodeInfo.AccessibilityAction(
                        AccessibilityNodeInfo.ACTION_CLICK, getString(R.string.share_send_to, title)));
            }
        });
        String id = chat.optString("id");
        r.setOnClickListener(v -> handOff(id));
        return r;
    }

    private LinearLayout centred(String title, String body) {
        LinearLayout box = MycelUi.column(this);
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        box.setPadding(MycelUi.dp(this, 32), MycelUi.dp(this, 24), MycelUi.dp(this, 32), MycelUi.dp(this, 24));
        TextView t = MycelUi.text(this, title, MycelUi.Type.EMPTY_TITLE, ink);
        t.setGravity(Gravity.CENTER);
        MycelUi.heading(t);
        t.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        box.addView(t, new LinearLayout.LayoutParams(-1, -2));
        if (body != null) {
            TextView b = MycelUi.text(this, body, MycelUi.Type.BODY, ink2);
            b.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
            at.topMargin = MycelUi.dp(this, 8);
            box.addView(b, at);
        }
        return box;
    }

    // ------------------------------------------------------------------ content details

    private String mimeOf(Uri uri) {
        String m = null;
        try {
            m = getContentResolver().getType(uri);
        } catch (Exception ignored) {
            // A provider that won't say: fall back to the intent's type.
        }
        return m != null ? m : type;
    }

    private boolean allImages() {
        for (Uri u : streams) {
            String m = mimeOf(u);
            if (m == null || !m.startsWith("image/")) return false;
        }
        return true;
    }

    private String kind(String mime) {
        if (mime != null && mime.startsWith("image/")) return getString(R.string.share_photo);
        if (mime != null && mime.startsWith("video/")) return getString(R.string.share_video);
        return getString(R.string.share_file);
    }

    /** The display name and formatted size of a shared file, either of which may be null. */
    private String[] about(Uri uri) {
        String[] out = new String[2];
        if (!ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) {
            out[0] = uri.getLastPathSegment();
            return out;
        }
        try (Cursor cursor = getContentResolver().query(uri,
                new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int name = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                int size = cursor.getColumnIndex(OpenableColumns.SIZE);
                if (name >= 0 && !cursor.isNull(name)) out[0] = cursor.getString(name);
                if (size >= 0 && !cursor.isNull(size)) out[1] = Formatter.formatShortFileSize(this, cursor.getLong(size));
            }
        } catch (Exception ignored) {
            // Some providers refuse queries; the summary shows the kind alone.
        }
        return out;
    }

    private Bitmap thumbnail(Uri uri, int px) {
        try {
            if (Build.VERSION.SDK_INT >= 29) return getContentResolver().loadThumbnail(uri, new Size(px, px), null);
            try (java.io.InputStream in = getContentResolver().openInputStream(uri)) {
                android.graphics.BitmapFactory.Options o = new android.graphics.BitmapFactory.Options();
                o.inSampleSize = 8;
                return in == null ? null : android.graphics.BitmapFactory.decodeStream(in, null, o);
            }
        } catch (Exception e) {
            return null;
        }
    }

    private static boolean isLink(String text) {
        return text != null && Patterns.WEB_URL.matcher(text.trim()).matches();
    }
}
