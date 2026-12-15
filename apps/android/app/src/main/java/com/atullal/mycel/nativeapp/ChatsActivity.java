package com.atullal.mycel.nativeapp;

import android.app.*;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.Configuration;
import android.database.Cursor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.*;
import android.provider.OpenableColumns;
import android.text.Editable;
import android.text.TextWatcher;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.*;
import android.widget.*;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.integration.android.IntentIntegrator;
import com.journeyapps.barcodescanner.BarcodeEncoder;

import org.json.*;

import java.io.*;
import java.text.DateFormat;
import java.util.*;
import java.util.concurrent.Callable;
import java.util.function.Consumer;

public final class ChatsActivity extends Activity {
    private LinearLayout root, toolbar, content, timeline, inboxRows;
    private String query = "";
    private ScrollView scroll, chatScroll;
    // Mine bubbles on screen, which share the chat column's gradient and redraw as it scrolls.
    private final List<View> mineBubbles = new ArrayList<>();
    private EditText composer;
    private JSONObject profile, chat;
    private ChatAppearance appearance;
    private JSONArray chats = new JSONArray(),
            friends = new JSONArray(),
            messages = new JSONArray();
    private String selected, pendingLink, pendingAlert;
    private long revision = -1;
    // Token colours (mycel_tokens.xml): paper is the raised panel (--surface), surface the
    // filled inputs (--surface-2), bg the pearl ground around them (--bg).
    private int ink, paper, muted, surface;
    private int bg, faint, accent, accentInk, raised, line, lineSoft;
    private boolean ready, refreshing, sending, resumed;
    // The host's bar: people found nearby who aren't contacts yet, and peers online.
    private JSONArray nearbyPeople = new JSONArray();
    private int onlineCount;
    private boolean requestsOpen = true;
    private TextView largeTitle, smallTitle, headerStatus;
    private String headerStatusText, page, restorePage;
    private View headRule;
    private View loaderView;
    private FrameLayout nearbySlot;
    private LinearLayout listSlot;
    private boolean requestsView;
    private static final long GROUP_GAP_MS = 6 * 60_000L;
    private volatile String uploadId, uploadChat;
    private android.content.SharedPreferences prefs;
    private final String[] reactions = {"👍", "❤️", "😂", "🎉", "😮", "🙏"};
    private String historyAnchor, focusMessage, exportPath;
    private int historyBefore = 30, historyAfter = 30;
    private boolean earlier, later, archivedView;
    private long lastTyping;
    private boolean scrollToNewest;
    private static final int PAGE = 60;
    private boolean scanningLink;
    private boolean privateMedia;
    private String pickingFor;
    private final Handler main = new Handler(Looper.getMainLooper());

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        // Keep conversations out of the Android task switcher without blocking deliberate screenshots.
        if (Build.VERSION.SDK_INT >= 33) setRecentsScreenshotEnabled(false);
        // values-night/mycel_tokens.xml supplies the dark set.
        ink = tok(R.color.mycel_ink);
        paper = tok(R.color.mycel_surface);
        surface = tok(R.color.mycel_surface_2);
        muted = tok(R.color.mycel_ink_2);
        bg = tok(R.color.mycel_bg);
        faint = tok(R.color.mycel_ink_3);
        accent = tok(R.color.mycel_accent);
        accentInk = tok(R.color.mycel_accent_ink);
        raised = tok(R.color.mycel_raised);
        line = tok(R.color.mycel_line);
        lineSoft = tok(R.color.mycel_line_soft);
        if (state != null) selected = state.getString("chat");
        if (state != null) restorePage = state.getString("page");
        if (state != null) {
            pickingFor = state.getString("pickingFor");
            scanningLink = state.getBoolean("scanningLink");
            privateMedia = state.getBoolean("privateMedia");
            exportPath = state.getString("exportPath");
            if (state.getString("capture") != null) capture = new File(state.getString("capture"));
        }
        captureIntent(getIntent());
        startProfile(null);
    }

    private void startProfile(String choice) {
        // Launch (SCREENS 1.1): the plain ground, as the splash; the 40 loader if start-up is slow.
        shell(bg);
        showLoader(40);
        submit(
                () -> {
                    if (choice == null && Core.needsNetworkChoice(this)) return false;
                    try {
                        Core.ensureOpen(this, choice);
                        return true;
                    } catch (Exception e) {
                        runOnUiThread(() -> {
                            if (isDestroyed() || isFinishing()) return;
                            shell(bg);
                            LinearLayout retry = column();
                            retry.setGravity(Gravity.CENTER);
                            retry.setPadding(dp(24), dp(24), dp(24), dp(24));
                            retry.addView(ink(getString(R.string.share_failed), MycelUi.Type.BODY));
                            retry.addView(MycelUi.button(this, getString(R.string.share_try_again),
                                    MycelUi.PRIMARY, () -> startProfile(null)));
                            content.addView(retry, new LinearLayout.LayoutParams(-1, 0, 1));
                            alert(getString(R.string.share_failed), e.getMessage());
                        });
                        return null;
                    }
                },
                opened -> {
                    if (opened == null) return;
                    afterLoader(() -> {
                        if (isDestroyed() || isFinishing()) return;
                        if (!opened) {
                            firstConnection();
                            return;
                        }
                        prefs = Core.profileSettings(this);
                        if (resumed) NearbyRadios.foreground(this);
                        ready = true;
                        events = NativeEvents.get(this);
                        if (resumed) {
                            events.foreground(this, selected);
                            callStatus(false);
                        }
                        refresh(true);
                        handleInvite();
                        openAlert();
                    });
                });
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        captureIntent(intent);
        handleInvite();
    }

    private void captureIntent(Intent intent) {
        if (NativeEvents.OPEN_CHAT.equals(intent.getAction()) && intent.getData() != null) {
            pendingAlert = intent.getData().getLastPathSegment();
            if (ready) openAlert();
            intent.setData(null);
        }
        if (Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null) {
            pendingLink = intent.getData().toString();
            intent.setData(null);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        if (ready) NearbyRadios.foreground(this);
        AttachmentTransfers.observe(this);
        poll.run();
        if (events != null) {
            events.foreground(this, selected);
            callStatus(false);
        }
        if ("settings".equals(page) && alertsState != null) alertsState.run();
        if ("settings".equals(page)) updateSessionRow();
    }

    @Override
    protected void onPause() {
        resumed = false;
        cancelVoiceInput();
        NearbyRadios.background(this);
        AttachmentTransfers.observe(null);
        if (events != null) events.background(this);
        main.removeCallbacks(poll);
        super.onPause();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (!focused) cancelVoiceInput();
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        out.putString("chat", selected);
        out.putString("page", page);
        out.putString("exportPath", exportPath);
        if (capture != null) out.putString("capture", capture.getPath());
        out.putString("pickingFor", pickingFor);
        out.putBoolean("scanningLink", scanningLink);
        out.putBoolean("privateMedia", privateMedia);
    }

    private final Runnable poll =
            new Runnable() {
                public void run() {
                    if (ready && !refreshing && Core.revision() != revision) refresh(false);
                    if (ready && "settings".equals(page) && sessionRow != null
                            && sessionShown != NearbySession.active()) {
                        updateSessionRow();
                    }
                    if (resumed) main.postDelayed(this, 800);
                }
            };

    private <T> void submit(Callable<T> work, Consumer<T> done) {
        Core.worker.execute(
                () -> {
                    try {
                        T value = work.call();
                        runOnUiThread(
                                () -> {
                                    if (!isDestroyed()) done.accept(value);
                                });
                    } catch (Exception e) {
                        runOnUiThread(
                                () -> {
                                    if (isDestroyed()) return;
                                    refreshing = false;
                                    sending = false;
                                    alert("That didn\u2019t work", e.getMessage());
                                });
                    }
                });
    }

    private void refresh(boolean rebuild) {
        refreshing = true;
        String id = selected, anchor = historyAnchor;
        int before = historyBefore, after = historyAfter;
        submit(
                () -> {
                    long current = Core.revision();
                    JSONObject result = new JSONObject().put("revision", current);
                    result.put("profile", Core.run("get_profile", new JSONObject()));
                    result.put("chats", Core.run("list_conversations", new JSONObject()));
                    result.put("friends", Core.run("list_contacts", new JSONObject()));
                    if (id == null) {
                        // Counts for the bottom bar. Neither is worth failing the list over.
                        try {
                            result.put("nearby", Core.run("list_nearby", new JSONObject()));
                        } catch (Exception ignored) {
                        }
                        try {
                            Object network = Core.run("network_status", new JSONObject());
                            JSONArray online =
                                    network instanceof JSONObject
                                            ? ((JSONObject) network).optJSONArray("onlinePeers")
                                            : null;
                            result.put("online", online == null ? 0 : online.length());
                        } catch (Exception ignored) {
                        }
                    }
                    if (id != null && anchor != null) {
                        JSONObject window =
                                (JSONObject)
                                        Core.run(
                                                "messages_around",
                                                Core.args(
                                                        "id", id, "message", anchor, "before",
                                                        before, "after", after));
                        result.put("messages", window.getJSONArray("messages"))
                                .put("earlier", window.getBoolean("hasEarlier"))
                                .put("later", window.getBoolean("hasLater"));
                    } else if (id != null) {
                        JSONArray page =
                                (JSONArray)
                                        Core.run(
                                                "list_messages",
                                                Core.args("id", id, "limit", PAGE + 1));
                        result.put("earlier", page.length() > PAGE);
                        if (page.length() > PAGE) page.remove(0);
                        result.put("messages", page);
                    }
                    return result;
                },
                result -> {
                    refreshing = false;
                    if (!Objects.equals(id, selected)
                            || !Objects.equals(anchor, historyAnchor)
                            || before != historyBefore
                            || after != historyAfter) return;
                    revision = result.optLong("revision");
                    profile = result.optJSONObject("profile");
                    friends = result.optJSONArray("friends");
                    chats = result.optJSONArray("chats");
                    if (result.optJSONArray("nearby") != null)
                        nearbyPeople = result.optJSONArray("nearby");
                    if (result.has("online")) onlineCount = result.optInt("online");
                    // Settings, chat info and onboarding hold their own state; a background
                    // change must not replace them under the person's finger.
                    if ("settings".equals(page) || "details".equals(page) || "onboarding".equals(page)) {
                        if (split != null && listSlot != null) drawRows();
                        return;
                    }
                    chat = null;
                    for (int i = 0; i < chats.length(); i++) {
                        JSONObject item = chats.optJSONObject(i);
                        if (item.optString("id").equals(id)
                                || contains(item.optJSONArray("aliases"), id)) chat = item;
                    }
                    if (chat == null) {
                        cancelVoiceInput();
                        selected = null;
                        if (!rebuild && inboxRows != null && chats.length() > 0) drawRows();
                        else renderInbox();
                        if ("settings".equals(restorePage) && page == null) {
                            restorePage = null;
                            settings();
                        }
                    } else {
                        if (wide() && (split == null || panes[LIST].getChildCount() == 0)) renderInbox();
                        else if (split != null && listSlot != null) drawRows();
                        messages = result.optJSONArray("messages");
                        earlier = result.optBoolean("earlier");
                        later = result.optBoolean("later");
                        boolean canWrite = canSendText(chat);
                        String status = chatSubtitle(chat, MycelUi.directPresence(chat, friends));
                        if (rebuild
                                || timeline == null
                                || (composer != null) != canWrite
                                || (!recording && !status.equals(headerStatusText))) renderChat();
                        else fillTimeline();
                        if (resumed
                                && !later
                                && chat.optInt("unread") > 0
                                && !chat.optBoolean("request")) {
                            submit(() -> Core.run("mark_read", Core.args("id", id)), ignored -> {});
                        }
                    }
                });
    }

    private void openAlert() {
        String target = pendingAlert;
        pendingAlert = null;
        if (target == null || target.length() > 512) return;
        command(
                "alert_route",
                result -> {
                    if (result instanceof String) {
                        select((String) result);
                        callStatus(false);
                    }
                },
                "target",
                target);
    }

    private void handleInvite() {
        if (!ready || pendingLink == null) return;
        Uri uri = Uri.parse(pendingLink);
        pendingLink = null;
        String code = uri.getFragment();
        boolean website = InviteLinks.isWebsite(uri);
        boolean app =
                ("mycel".equals(uri.getScheme()) || "mycel-native".equals(uri.getScheme()))
                        && "invite".equals(uri.getEncodedAuthority())
                        && uri.getPath().isEmpty();
        if ((!website && !app)
                || uri.getQuery() != null
                || code == null
                || !code.startsWith("mycel:")
                || code.length() > 8192) {
            alert("Invite link not valid", "This invite link is invalid. Ask them to share it again.");
            return;
        }
        previewCode(code);
    }

    private void readInvite(String value) {
        String code = value.trim();
        if (GroupInvitations.isGroupCode(code)) {
            new GroupInvitations(this).preview(code);
        } else if (code.startsWith("https://")
                || code.startsWith("mycel://")
                || code.startsWith("mycel-native://")) {
            pendingLink = code;
            handleInvite();
        } else {
            previewCode(code);
        }
    }

    private void previewCode(String code) {
        submit(
                () -> (JSONObject) Core.run("preview_invite", Core.args("code", code)),
                person -> {
                    String name = person.optString("name");
                    MycelSheet sheet = new MycelSheet(this, name.isEmpty() ? "Add someone" : name, "Cancel", null, null);
                    LinearLayout who = column();
                    who.setGravity(Gravity.CENTER_HORIZONTAL);
                    who.setPadding(0, dp(8), 0, dp(16));
                    who.addView(MycelUi.avatar(this, person.optString("id"), name.isEmpty() ? "?" : name, 64, null, raised), dp(64), dp(64));
                    sheet.body.addView(who, -1, -2);
                    sheet.note((name.isEmpty() ? "This person" : name) + " will be added to your contacts, and you can start a chat.");
                    sheet.button("Add and start a chat", MycelUi.PRIMARY, () ->
                            submit(() -> (JSONObject) Core.run("add_contact", Core.args("code", person.getString("code"))),
                                    this::startChat));
                    sheet.show();
                });
    }

    /** A message in a sheet with one button: errors and notices that need reading. */
    void alert(String title, String message) {
        MycelSheet sheet = new MycelSheet(this, title, null, null, null);
        sheet.note(message == null ? "" : message);
        sheet.button("OK", MycelUi.SECONDARY, null);
        sheet.show();
    }

    /** Your code: the QR, then scan, enter or share an invite. */
    private void share() {
        String code = profile.optString("compactCode");
        MycelSheet sheet = new MycelSheet(this, "Your code", "Close", null, null);
        ImageView qr = new ImageView(this);
        try {
            BarcodeEncoder enc = new BarcodeEncoder();
            Bitmap bmp = enc.encodeBitmap(code, BarcodeFormat.QR_CODE, 512, 512);
            qr.setImageBitmap(bmp);
        } catch (Exception e) {
            toast("Couldn’t show the QR code");
        }
        qr.setContentDescription("Your Mycel code as a QR code");
        qr.setBackground(MycelUi.round(Color.WHITE, dp(16)));
        qr.setPadding(dp(12), dp(12), dp(12), dp(12));
        LinearLayout.LayoutParams qrAt = new LinearLayout.LayoutParams(dp(220), dp(220));
        qrAt.gravity = Gravity.CENTER_HORIZONTAL;
        qrAt.bottomMargin = dp(12);
        sheet.body.addView(qr, qrAt);
        TextView mono = MycelUi.text(this, code, MycelUi.Type.CODE, muted);
        mono.setGravity(Gravity.CENTER);
        mono.setPadding(dp(24), 0, dp(24), dp(16));
        mono.setTextIsSelectable(true);
        sheet.body.addView(mono, -1, -2);
        sheet.action(R.drawable.ic_copy, "Copy your code", false, () -> {
            getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Mycel code", code));
            toast("Code copied");
        });
        sheet.action(R.drawable.ic_scan, "Scan their code", false, () ->
                new IntentIntegrator(this)
                        .setDesiredBarcodeFormats(Collections.singletonList("QR_CODE"))
                        .setPrompt("Scan their Mycel code")
                        .setBeepEnabled(false)
                        .initiateScan());
        sheet.action(R.drawable.ic_pencil, "Enter their code", false, () ->
                askCode("Enter their code", "", "Continue", this::readInvite));
        sheet.action(R.drawable.ic_share, "Share an invite link", false, this::shareLink);
        sheet.show();
    }

    void scanLinkCode() {
        scanningLink = true;
        new IntentIntegrator(this)
                .setDesiredBarcodeFormats(Collections.singletonList("QR_CODE"))
                .setPrompt("Scan the other device’s linking code")
                .setBeepEnabled(false)
                .initiateScan();
    }

    private void shareLink() {
        Uri url =
                new Uri.Builder()
                        .scheme("https")
                        .authority(InviteLinks.HOST)
                        .path(InviteLinks.PATH)
                        .encodedFragment(Uri.encode(profile.optString("contactCodeFull"), ":@,"))
                        .build();
        Intent send =
                new Intent(Intent.ACTION_SEND)
                        .setType("text/plain")
                        .putExtra(
                                Intent.EXTRA_TEXT,
                                url + "\n\nMycel code: " + profile.optString("compactCode"))
                        .putExtra(Intent.EXTRA_TITLE, "Mycel invitation");
        startActivity(Intent.createChooser(send, null));
    }

    private void startChat(JSONObject person) {
        if (person.optBoolean("awaitingKeys")) {
            toast("Contact saved. Waiting to connect.");
            refresh(false);
            return;
        }
        submit(
                () ->
                        (JSONObject)
                                Core.run(
                                        "create_conversation",
                                        Core.args(
                                                "members",
                                                new JSONArray().put(person.getString("id")))),
                conversation -> select(conversation.optString("id")));
    }

    void select(String id) {
        // Remove the old composer before a new selection's async history read can complete.
        if (!Objects.equals(selected, id)) {
            if (!wide()) {
                shell(paper);
                showLoader();
            } else if (id == null) {
                emptyDetail();
            } else {
                shell(bg, DETAIL, null);
                showLoader();
            }
        }
        historyAnchor = focusMessage = null;
        historyBefore = historyAfter = 30;
        scrollToNewest = true;
        selected = id;
        page = null;
        if (events != null && resumed) events.foreground(this, id);
        refresh(true);
    }

    // Android 13+ uses OnBackInvokedDispatcher in updateBack(). Keep this for API 26–32.
    @android.annotation.SuppressLint("GestureBackNavigation")
    @Override
    public void onBackPressed() {
        if (!goBack()) super.onBackPressed();
        updateBack();
    }

    // ------------------------------------------------------------------ Chats
    // Paper, board 09 (rows, avatars, headers and search, empty state) and board 08 decision 5:
    // no tabs. Chats is the one screen; new chat and you (settings, linked devices, message
    // requests) open from its header, and a Nearby row of avatars sits on top when anyone is near.

    private TextView ink(CharSequence value, MycelUi.Type role) {
        return MycelUi.text(this, value, role, ink);
    }

    private TextView tone(CharSequence value, MycelUi.Type role, int color) {
        return MycelUi.text(this, value, role, color);
    }

    private void renderInbox() {
        if (needsOnboarding()) {
            int step = prefs.getInt("welcomeStep", 0);
            if (step >= 1 && step <= 3 && !profile.optString("name").isEmpty()) welcome(step);
            else onboarding();
            return;
        }
        page = null;
        boolean sub = archivedView || requestsView;
        shell(paper, LIST, sub ? (archivedView ? "Archived chats" : "Message requests") : "Chats");
        if (split != null && selected == null) emptyDetail();
        if (sub) {
            pageHeader(archivedView ? "Archived chats" : "Message requests", () -> {
                archivedView = requestsView = false;
                renderInbox();
            });
        } else {
            chatsHeader();
        }
        if (chats.length() == 0 && !sub) {
            emptyInbox();
            landOnHeading();
            updateBack();
            return;
        }
        inboxRows = scrollable(content);
        inboxRows.setPadding(0, 0, 0, dp(16));
        if (!sub) {
            EditText search = searchField();
            LinearLayout.LayoutParams field = new LinearLayout.LayoutParams(-1, -2);
            field.setMargins(dp(16), dp(12), dp(16), dp(8));
            inboxRows.addView(search, field);
            nearbySlot = new FrameLayout(this);
            inboxRows.addView(nearbySlot, -1, -2);
            listSlot = MycelUi.column(this);
            inboxRows.addView(listSlot, -1, -2);
            TextView large = largeTitle, small = smallTitle;
            View rule = headRule;
            scroll.setOnScrollChangeListener(
                    (v, x, y, ox, oy) -> {
                        float t = Math.min(1f, Math.max(0f, (y - dp(4)) / (float) dp(24)));
                        large.setAlpha(1 - t);
                        small.setAlpha(t);
                        rule.setVisibility(y > 0 ? View.VISIBLE : View.INVISIBLE);
                    });
        } else {
            listSlot = MycelUi.column(this);
            inboxRows.addView(listSlot, -1, -2);
            View rule = headRule;
            scroll.setOnScrollChangeListener((v, x, y, ox, oy) -> rule.setVisibility(y > 0 ? View.VISIBLE : View.INVISIBLE));
        }
        drawRows();
        landOnHeading();
        updateBack();
    }

    /**
     * The Chats header (7.7): large title "Chats" (display) 16 from the edge in a 44 row; it gives
     * way to a centred title on scroll. Right: ring buttons for new chat and for you (your avatar
     * 28 inside the ring).
     */
    private void chatsHeader() {
        toolbar.removeAllViews();
        FrameLayout bar = new FrameLayout(this);
        largeTitle = ink("Chats", MycelUi.Type.DISPLAY);
        MycelUi.heading(largeTitle);
        screenHeading = largeTitle;
        FrameLayout.LayoutParams titleAt =
                new FrameLayout.LayoutParams(-2, -2, Gravity.START | Gravity.CENTER_VERTICAL);
        titleAt.leftMargin = dp(16);
        bar.addView(largeTitle, titleAt);
        smallTitle = ink("Chats", MycelUi.Type.TITLE);
        smallTitle.setAlpha(0f);
        smallTitle.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        bar.addView(smallTitle, new FrameLayout.LayoutParams(-2, -2, Gravity.CENTER));
        LinearLayout actions = MycelUi.row(this);
        actions.addView(MycelUi.ringButton(this, R.drawable.ic_square_pen_lg, "New chat", this::compose));
        String myId = profile == null ? "" : profile.optString("id");
        String myName = profile == null ? "" : profile.optString("name");
        FrameLayout me = MycelUi.profileButton(this, myId, myName,
                "You: settings, devices and requests", this::youMenu);
        int requests = 0;
        for (JSONObject c : objects(chats)) if (c.optBoolean("request")) requests++;
        if (requests > 0) {
            View dot = new View(this);
            dot.setBackground(MycelUi.ring(accent, dp(2), paper));
            FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(dp(12), dp(12), Gravity.TOP | Gravity.END);
            at.topMargin = dp(2);
            at.rightMargin = dp(2);
            me.addView(dot, at);
            me.setContentDescription("You: settings, devices and requests. " + requests + " message request" + (requests > 1 ? "s" : ""));
        }
        LinearLayout.LayoutParams meAt = new LinearLayout.LayoutParams(dp(48), dp(48));
        actions.addView(me, meAt);
        FrameLayout.LayoutParams actionsAt =
                new FrameLayout.LayoutParams(-2, -2, Gravity.END | Gravity.CENTER_VERTICAL);
        actionsAt.rightMargin = dp(10);
        bar.addView(actions, actionsAt);
        bar.setMinimumHeight(dp(52));
        toolbar.addView(bar, new LinearLayout.LayoutParams(-1, -2));
        headRule = new View(this);
        headRule.setBackgroundColor(lineSoft);
        headRule.setVisibility(View.INVISIBLE);
        root.addView(headRule, 1, new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this)));
    }

    /** A sub-page header: back 40 (glyph 22), centred title, on the page's ground. */
    private void pageHeader(String title, Runnable back) {
        toolbar.removeAllViews();
        FrameLayout bar = new FrameLayout(this);
        TextView t = ink(title, MycelUi.Type.TITLE);
        t.setMaxLines(MycelUi.largeText(this) ? 3 : 1);
        t.setEllipsize(android.text.TextUtils.TruncateAt.END);
        t.setGravity(Gravity.CENTER);
        MycelUi.heading(t);
        screenHeading = t;
        FrameLayout.LayoutParams tAt = new FrameLayout.LayoutParams(-1, -2, Gravity.CENTER_VERTICAL);
        tAt.leftMargin = tAt.rightMargin = dp(56);
        bar.addView(t, tAt);
        FrameLayout b = MycelUi.iconButton(this, R.drawable.ic_chevron_left, 22, ink, "Back", back);
        FrameLayout.LayoutParams bAt = new FrameLayout.LayoutParams(dp(44), dp(44), Gravity.START | Gravity.CENTER_VERTICAL);
        bAt.leftMargin = dp(4);
        bar.addView(b, bAt);
        toolbar.addView(bar, new LinearLayout.LayoutParams(-1, dp(56)));
        headRule = new View(this);
        headRule.setBackgroundColor(lineSoft);
        headRule.setVisibility(View.INVISIBLE);
        root.addView(headRule, 1, new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this)));
    }

    /**
     * Search (7.8): height 40, radius full, surface-3, padding 0 x 14, glyph 18 ink-3, gap 8,
     * body text. Focused: raised with a 2 ring of accent at 45 % and a clear button.
     */
    private EditText searchField() {
        return searchBox("Search", "Search chats", query, q -> {
            query = q;
            drawRows();
        });
    }

    private EditText searchBox(String hint, String label, String initial, Consumer<String> changed) {
        EditText search = MycelUi.searchInput(this, hint);
        int surface3 = tok(R.color.mycel_surface_3);
        android.graphics.drawable.Drawable rest = MycelUi.round(surface3, dp(20));
        android.graphics.drawable.Drawable focused =
                MycelUi.round(raised, dp(20), dp(2), tok(R.color.mycel_focus_ring));
        search.setBackground(rest);
        android.graphics.drawable.Drawable glass = getDrawable(R.drawable.ic_search).mutate();
        glass.setTint(faint);
        glass.setBounds(0, 0, dp(18), dp(18));
        android.graphics.drawable.Drawable clear = getDrawable(R.drawable.ic_close).mutate();
        clear.setTint(faint);
        clear.setBounds(0, 0, dp(18), dp(18));
        search.setCompoundDrawablePadding(dp(8));
        search.setCompoundDrawables(glass, null, initial.isEmpty() ? null : clear, null);
        search.setText(initial);
        search.setContentDescription(label);
        search.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH);
        search.setOnFocusChangeListener(
                (v, has) -> {
                    search.setBackground(has ? focused : rest);
                    glass.setTint(has ? muted : faint);
                });
        search.setOnTouchListener(
                (v, e) -> {
                    if (e.getAction() == MotionEvent.ACTION_UP
                            && search.getCompoundDrawables()[2] != null
                            && e.getX() > search.getWidth() - dp(44)) {
                        search.setText("");
                        return true;
                    }
                    return false;
                });
        search.addTextChangedListener(
                new TextWatcher() {
                    public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

                    public void afterTextChanged(Editable s) {}

                    public void onTextChanged(CharSequence s, int start, int before, int count) {
                        search.setCompoundDrawables(glass, null, s.length() == 0 ? null : clear, null);
                        changed.accept(s.toString());
                    }
                });
        return search;
    }

    /**
     * The empty state (7.13): first-run Chats carries the lockup at 32, then "No chats yet"
     * (emptyTitle) 24 below, the body (preview, ink-2, max 280) 6 below, one primary 20 below.
     */
    private void emptyInbox() {
        LinearLayout center = column();
        center.setGravity(Gravity.CENTER_HORIZONTAL);
        pad(center, 32, 0);
        ScrollView scroller = new ScrollView(this);
        scroller.setFillViewport(true);
        scroller.addView(center);
        content.addView(scroller, new LinearLayout.LayoutParams(-1, 0, 1));
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        center.addView(MycelUi.lockup(this, 32, false), new LinearLayout.LayoutParams(-2, -2));
        TextView title = ink("No chats yet", MycelUi.Type.EMPTY_TITLE);
        title.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams titleAt = new LinearLayout.LayoutParams(-2, -2);
        titleAt.topMargin = dp(24);
        center.addView(title, titleAt);
        TextView body =
                tone(
                        "Add someone by their code, or meet nearby and swap codes in person.",
                        MycelUi.Type.PREVIEW,
                        muted);
        body.setGravity(Gravity.CENTER);
        body.setMaxWidth(dp(280));
        LinearLayout.LayoutParams bodyAt = new LinearLayout.LayoutParams(-2, -2);
        bodyAt.topMargin = dp(6);
        center.addView(body, bodyAt);
        LinearLayout.LayoutParams action = new LinearLayout.LayoutParams(-2, dp(44));
        action.topMargin = dp(20);
        center.addView(MycelUi.button(this, "Start a chat", MycelUi.PRIMARY, this::compose), action);
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1.3f));
    }

    private static int unreadOf(JSONObject c) {
        return c.optBoolean("active") && !c.optBoolean("request") ? c.optInt("unread") : 0;
    }

    /** Title, member names and the preview, lower-cased for the search field. */
    private String searchText(JSONObject item) {
        StringBuilder text = new StringBuilder(item.optString("title"));
        for (JSONObject m : objects(item.optJSONArray("members")))
            text.append(' ').append(m.optString("name"));
        JSONObject last = item.optJSONObject("lastMessage");
        if (last != null) text.append(' ').append(previewText(last));
        return text.toString().toLowerCase(Locale.getDefault());
    }

    /** One-line preview of a message. */
    private String previewText(JSONObject m) {
        if (m.optBoolean("deleted")) return "Message deleted";
        String body = displayBody(this, m).replaceAll("\\s+", " ").trim();
        if (!body.isEmpty()) return body;
        JSONArray files = m.optJSONArray("attachments");
        if (files == null || files.length() == 0) return "";
        JSONObject first = files.optJSONObject(0);
        String mime = first == null ? "" : first.optString("mime");
        String kind =
                mime.startsWith("image/")
                        ? "Photo"
                        : mime.startsWith("audio/")
                                ? "Voice message"
                                : first == null ? "Attachment" : first.optString("name");
        return files.length() > 1 ? kind + " and " + (files.length() - 1) + " more" : kind;
    }

    private void drawRows() {
        if (listSlot == null) return;
        LinearLayout rows = listSlot;
        rows.removeAllViews();
        if (nearbySlot != null) drawNearby();
        List<JSONObject> visible = objects(chats);
        visible.sort((a, b) -> Boolean.compare(flag("pin", b), flag("pin", a)));
        String filter = query.trim().toLowerCase(Locale.getDefault());
        List<JSONObject> shown = new ArrayList<>();
        for (JSONObject item : visible) {
            if (requestsView) {
                if (!item.optBoolean("request")) continue;
            } else if (flag("archive", item) != archivedView) continue;
            if (!filter.isEmpty() && !searchText(item).contains(filter)) continue;
            shown.add(item);
        }
        for (int i = 0; i < shown.size(); i++) {
            rows.addView(row(shown.get(i)), -1, -2);
            if (i < shown.size() - 1) {
                View rule = new View(this);
                rule.setBackgroundColor(lineSoft);
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this));
                at.setMarginStart(dp(76));
                rows.addView(rule, at);
            }
        }
        if (shown.isEmpty()) {
            TextView empty =
                    tone(
                            !filter.isEmpty()
                                    ? "No matches"
                                    : requestsView
                                            ? "No message requests"
                                            : archivedView ? "Nothing archived" : "No chats yet",
                            MycelUi.Type.PREVIEW,
                            muted);
            empty.setGravity(Gravity.CENTER);
            pad(empty, 24, 32);
            rows.addView(empty, -1, -2);
        }
    }

    /**
     * Nearby row (7.2): items 76 wide, 12 apart, avatar 64 inside a 2 nearby ring with a 2 gap,
     * first name below in meta, ink. Shown only when someone is in range.
     */
    private void drawNearby() {
        nearbySlot.removeAllViews();
        List<JSONObject> people = objects(nearbyPeople);
        if (people.isEmpty() || !query.trim().isEmpty()) return;
        LinearLayout box = column();
        TextView label = tone("Nearby", MycelUi.Type.SECTION_LABEL, faint);
        label.setPadding(dp(16), dp(8), dp(16), dp(8));
        box.addView(label);
        HorizontalScrollView strip = new HorizontalScrollView(this);
        strip.setHorizontalScrollBarEnabled(false);
        LinearLayout items = MycelUi.row(this);
        items.setPadding(dp(16), 0, dp(16), dp(12));
        items.setGravity(Gravity.TOP);
        int nearby = tok(R.color.mycel_nearby);
        for (int i = 0; i < people.size(); i++) {
            JSONObject person = people.get(i);
            LinearLayout item = column();
            item.setGravity(Gravity.CENTER_HORIZONTAL);
            FrameLayout ringed = new FrameLayout(this);
            ringed.setBackground(MycelUi.ring(Color.TRANSPARENT, dp(2), nearby));
            // Someone who hides their name nearby (Show my name to people nearby is off).
            boolean hidden = person.optString("name").trim().isEmpty();
            JSONObject known = byId(friends, person.optString("id"));
            ringed.addView(
                    hidden
                            ? MycelUi.neutralAvatar(this, 64)
                            : MycelUi.avatar(this, person.optString("id"), person.optString("name"),
                                    Avatars.photoOf(known), 64, null, paper),
                    new FrameLayout.LayoutParams(dp(64), dp(64), Gravity.CENTER));
            item.addView(ringed, new LinearLayout.LayoutParams(dp(72), dp(72)));
            String first = hidden ? getString(R.string.someone_nearby) : person.optString("name").trim();
            int space = first.indexOf(' ');
            if (space > 0 && !hidden) first = first.substring(0, space);
            TextView name = ink(first, MycelUi.Type.META);
            name.setMaxLines(2);
            name.setEllipsize(android.text.TextUtils.TruncateAt.END);
            name.setGravity(Gravity.CENTER);
            LinearLayout.LayoutParams nameAt = new LinearLayout.LayoutParams(dp(76), -2);
            nameAt.topMargin = dp(6);
            item.addView(name, nameAt);
            item.setContentDescription(
                    (hidden ? getString(R.string.someone_nearby) : person.optString("name") + ", nearby")
                            + (person.optBoolean("isContact") ? "" : ", " + getString(R.string.not_in_contacts)));
            item.setOnClickListener(v -> nearbyPerson(person));
            item.setBackground(MycelUi.pressed(MycelUi.round(Color.TRANSPARENT, dp(12)), MycelUi.round(surface, dp(12))));
            MycelUi.focusable(item);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(76), -2);
            if (i > 0) at.setMarginStart(dp(12));
            items.addView(item, at);
        }
        strip.addView(items);
        box.addView(strip);
        nearbySlot.addView(box);
    }

    private void nearbyPerson(JSONObject person) {
        String id = person.optString("id");
        if (person.optBoolean("isContact")) {
            JSONObject contact = byId(friends, id);
            if (contact != null) startChat(contact);
            return;
        }
        String shown = person.optString("name").trim();
        if (shown.isEmpty()) {
            // A hidden name can't be added from the nearby list: codes are swapped in person.
            MycelSheet sheet = new MycelSheet(this, getString(R.string.someone_nearby), "Cancel", null, null);
            sheet.note(getString(R.string.someone_nearby_note));
            sheet.button(getString(R.string.swap_codes), MycelUi.PRIMARY, this::share);
            sheet.show();
            return;
        }
        MycelSheet sheet = new MycelSheet(this, person.optString("name"), "Cancel", null, null);
        sheet.note(person.optString("name") + " is nearby and not in your contacts yet. Add them to start a chat.");
        sheet.button(
                "Add to contacts",
                MycelUi.PRIMARY,
                () ->
                        command(
                                "add_nearby_contact",
                                ignored -> {
                                    toast(person.optString("name") + " added");
                                    refresh(false);
                                },
                                "id",
                                id));
        sheet.show();
    }

    /**
     * One chat (7.1): height 76, padding 14 x 16, avatar 48, gap 12. Line 1: name, inline glyph,
     * time in the trailing slot. Line 2: preview and the trailing slot for a badge, pin or pill.
     * The trailing slot is 72 wide on both lines.
     */
    private View row(JSONObject item) {
        LinearLayout row = MycelUi.row(this);
        row.setPadding(dp(16), dp(14), dp(16), dp(14));
        row.setMinimumHeight(dp(76));
        boolean chosen = split != null && item.optString("id").equals(selected);
        if (chosen) {
            // Paper 08: the open chat's row in a split window, accent-soft, radius 10, inset 8.
            int soft = tok(R.color.mycel_accent_soft);
            row.setBackground(new android.graphics.drawable.InsetDrawable(MycelUi.round(soft, dp(10)), dp(8), dp(2), dp(8), dp(2)));
            row.setSelected(true);
        } else {
            row.setBackground(
                    MycelUi.pressed(
                            new android.graphics.drawable.InsetDrawable(MycelUi.round(Color.TRANSPARENT, dp(10)), dp(split != null ? 8 : 0), 0, dp(split != null ? 8 : 0), 0),
                            new android.graphics.drawable.InsetDrawable(MycelUi.round(surface, dp(split != null ? 10 : 0)), dp(split != null ? 8 : 0), 0, dp(split != null ? 8 : 0), 0)));
        }
        MycelUi.focusable(row);
        boolean active = item.optBoolean("active");
        String presence = MycelUi.directPresence(item, friends);
        View face = MycelUi.chatAvatar(this, item, 48, presence, paper);
        // A chat you've left fades by colour, not by alpha, so its text keeps its contrast.
        if (!active) face.setAlpha(0.6f);
        row.addView(face, dp(48), dp(48));
        int unread = unreadOf(item);
        boolean silenced = flag("mute", item), pinned = flag("pin", item);
        boolean request = item.optBoolean("request");
        LinearLayout labels = column();
        LinearLayout.LayoutParams labelsAt = new LinearLayout.LayoutParams(0, -2, 1);
        labelsAt.setMarginStart(dp(12));
        // At large text the time leaves the name's line and sits under the preview (decision 3).
        boolean reflow = getResources().getConfiguration().fontScale >= 1.3f;

        LinearLayout top = MycelUi.row(this);
        TextView title = ink(item.optString("title"), MycelUi.Type.NAME);
        title.setMaxLines(reflow ? 2 : 1);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        if (!active) title.setTextColor(muted);
        LinearLayout nameBox = MycelUi.row(this);
        nameBox.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
        nameBox.setGravity(Gravity.CENTER_VERTICAL);
        if (silenced) {
            ImageView bell = MycelUi.glyph(this, R.drawable.ic_bell_off, 14, faint);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(14), dp(14));
            at.setMarginStart(dp(6));
            nameBox.addView(bell, at);
        }
        // The name's box shrinks to its text so the bell follows the name.
        ((LinearLayout.LayoutParams) title.getLayoutParams()).width = -2;
        ((LinearLayout.LayoutParams) title.getLayoutParams()).weight = 0;
        title.setLayoutParams(title.getLayoutParams());
        top.addView(nameBox, new LinearLayout.LayoutParams(0, -2, 1));
        JSONObject last = item.optJSONObject("lastMessage");
        TextView when =
                MycelUi.tabular(
                        tone(
                                last == null ? "" : MycelUi.listTime(this, last.optLong("sentAt")),
                                MycelUi.Type.META,
                                unread > 0 && !silenced ? accent : faint));
        if (unread > 0 && !silenced) when.setTypeface(MycelUi.semibold(this));
        when.setGravity(Gravity.END);
        when.setMaxLines(1);
        if (!reflow) {
            LinearLayout.LayoutParams whenAt = new LinearLayout.LayoutParams(-2, -2);
            whenAt.setMarginStart(dp(8));
            when.setMinWidth(dp(40));
            top.addView(when, whenAt);
        }
        labels.addView(top);

        LinearLayout bottom = MycelUi.row(this);
        LinearLayout.LayoutParams bottomAt = new LinearLayout.LayoutParams(-1, -2);
        bottomAt.topMargin = dp(2);
        boolean mine = last != null && last.optBoolean("isMine") && !last.optBoolean("deleted");
        String draft = saved("draft", item.optString("id"));
        if (mine && !last.optBoolean("linkedCopy") && !item.optBoolean("selfChat") && draft.isEmpty()) {
            View tick = deliveryGlyph(last.optString("delivery"), faint, 16);
            if (tick != null) {
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(16), dp(16));
                at.setMarginEnd(dp(4));
                bottom.addView(tick, at);
            }
        }
        TextView preview = tone(rowPreview(item, draft), MycelUi.Type.PREVIEW, !active ? faint : unread > 0 ? ink : muted);
        preview.setMaxLines(reflow ? 2 : 1);
        preview.setEllipsize(android.text.TextUtils.TruncateAt.END);
        bottom.addView(preview, new LinearLayout.LayoutParams(0, -2, 1));
        View trailing = null;
        if (request) trailing = MycelUi.pill(this, getString(R.string.request_pill));
        else if (unread > 0)
            trailing =
                    MycelUi.badge(
                            this,
                            MycelUi.count(unread, 99),
                            silenced ? tok(R.color.mycel_surface_3) : accent,
                            silenced ? muted : accentInk);
        else if (pinned) trailing = MycelUi.glyph(this, R.drawable.ic_pin, 16, faint);
        if (trailing != null) {
            LinearLayout.LayoutParams at = trailing instanceof ImageView
                    ? new LinearLayout.LayoutParams(dp(16), dp(16))
                    : new LinearLayout.LayoutParams(-2, -2);
            at.setMarginStart(dp(8));
            at.gravity = Gravity.CENTER_VERTICAL;
            bottom.addView(trailing, at);
        }
        labels.addView(bottom, bottomAt);
        if (reflow && last != null) {
            when.setGravity(Gravity.START);
            LinearLayout.LayoutParams whenAt = new LinearLayout.LayoutParams(-2, -2);
            whenAt.topMargin = dp(2);
            labels.addView(when, whenAt);
        }
        row.addView(labels, labelsAt);
        StringBuilder said = new StringBuilder(item.optString("title"));
        if (request) said.append(", ").append(getString(R.string.request_a11y));
        if (unread > 0) said.append(", ").append(getResources().getQuantityString(R.plurals.unread_messages, unread, unread));
        if (silenced) said.append(", ").append(getString(R.string.muted));
        if (pinned) said.append(", ").append(getString(R.string.pinned));
        if (presence != null && !MycelUi.OFFLINE.equals(presence)) said.append(", ").append(MycelUi.presenceLabel(presence));
        said.append(". ").append(preview.getText());
        if (last != null) said.append(", ").append(when.getText());
        row.setContentDescription(said);
        row.setOnClickListener(v -> select(item.optString("id")));
        row.setOnLongClickListener(
                v -> {
                    chatPreferences(item);
                    return true;
                });
        // TalkBack's actions menu carries what the long press offers.
        chatActions(row, item);
        return row;
    }

    private void chatActions(View row, JSONObject item) {
        String[] names = {
            flag("pin", item) ? "Unpin" : "Pin to top",
            flag("mute", item) ? "Unmute notifications" : "Mute notifications",
            flag("archive", item) ? "Unarchive" : "Archive"
        };
        String[] keys = {"pin", "mute", "archive"};
        for (int i = 0; i < keys.length; i++) {
            String key = keys[i];
            if (item.optBoolean("selfChat") && key.equals("mute")) continue;
            androidx.core.view.ViewCompat.addAccessibilityAction(row, names[i], (v, args) -> {
                toggle(key, item);
                return true;
            });
        }
    }

    /**
     * The row's preview: a draft ("Draft" in accent, 500), a group sender's first name in ink 500,
     * "Message deleted" in ink-3, or the text itself.
     */
    private CharSequence rowPreview(JSONObject item, String draft) {
        android.text.SpannableStringBuilder out = new android.text.SpannableStringBuilder();
        if (!item.optBoolean("active")) return "You’re no longer in this group";
        if (!draft.isEmpty() && !item.optBoolean("request")) {
            // "Draft:" in ink at 500, then the draft (decision 2's quieter draft label).
            String label = getString(R.string.draft_label) + " ";
            out.append(label);
            out.setSpan(new android.text.style.ForegroundColorSpan(ink), 0, label.length() - 1, 0);
            out.setSpan(new MycelUi.FaceSpan(MycelUi.medium(this)), 0, label.length() - 1, 0);
            int at = out.length();
            out.append(draft.replaceAll("\\s+", " ").trim());
            out.setSpan(new android.text.style.ForegroundColorSpan(muted), at, out.length(), 0);
            return out;
        }
        JSONObject last = item.optJSONObject("lastMessage");
        if (last == null) return "No messages yet";
        String text = previewText(last);
        if (last.optBoolean("deleted")) {
            out.append(text);
            out.setSpan(new android.text.style.ForegroundColorSpan(faint), 0, out.length(), 0);
            return out;
        }
        if (!item.optBoolean("direct") && !last.optBoolean("isMine")) {
            String author = last.optString("authorName").trim();
            int space = author.indexOf(' ');
            String first = (space > 0 ? author.substring(0, space) : author) + ": ";
            out.append(first);
            out.setSpan(new android.text.style.ForegroundColorSpan(ink), 0, first.length(), 0);
            out.setSpan(new MycelUi.FaceSpan(MycelUi.medium(this)), 0, first.length(), 0);
        }
        out.append(text);
        return out;
    }

    /** Delivery (7.4): clock, check, double check (read in the read colour). Stroke 2. */
    private ImageView deliveryGlyph(String delivery, int color, int size) {
        return deliveryGlyph(delivery, color, size, false);
    }

    /** On a mine bubble Read is white (mine-read); elsewhere the read colour. */
    private ImageView deliveryGlyph(String delivery, int color, int size, boolean onMine) {
        int res;
        switch (delivery) {
            case "local":
                res = R.drawable.ic_clock;
                break;
            case "sent":
                res = R.drawable.ic_check;
                break;
            case "delivered":
            case "read":
                res = R.drawable.ic_check_double;
                break;
            default:
                return null;
        }
        ImageView g;
        if ("read".equals(delivery)) {
            // Read (decision 4): a filled disc with the two ticks cut out, so it differs from
            // Delivered by shape as well as colour.
            g = new ImageView(this);
            g.setImageDrawable(new MycelUi.ReadMark(onMine ? appearance.read : tok(R.color.mycel_read)));
        } else g = MycelUi.glyph(this, res, size, color);
        g.setContentDescription(tickLabel(delivery));
        g.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        return g;
    }

    /** You (SCREENS.md 2.1): who you are on this device, then requests, archive, devices, code, settings. */
    private void youMenu() {
        int requests = 0, archived = 0;
        for (JSONObject c : objects(chats)) {
            if (c.optBoolean("request")) requests++;
            if (flag("archive", c)) archived++;
        }
        String myId = profile == null ? "" : profile.optString("id");
        String myName = profile == null ? "" : profile.optString("name");
        MycelSheet sheet = new MycelSheet(this, null, "Close", null, null);
        LinearLayout head = MycelUi.row(this);
        head.setPadding(dp(16), 0, dp(16), dp(16));
        head.addView(MycelUi.avatar(this, myId, myName, 48, null, raised), dp(48), dp(48));
        LinearLayout who = column();
        who.setPadding(dp(12), 0, 0, 0);
        who.addView(MycelUi.oneLine(ink(myName, MycelUi.Type.NAME)));
        who.addView(tone("This device", MycelUi.Type.META, muted));
        head.addView(who, weight());
        head.setContentDescription(myName + ", this device");
        head.setFocusable(true);
        sheet.body.addView(head, -1, -2);
        sheet.addRow(MycelUi.listRow(this, R.drawable.ic_inbox, "Message requests",
                requests > 0 ? String.valueOf(requests) : "None", null, () -> {
                    sheet.dismiss();
                    requestsView = true;
                    archivedView = false;
                    renderInbox();
                }));
        sheet.addRow(MycelUi.listRow(this, R.drawable.ic_archive, "Archived chats",
                archived > 0 ? String.valueOf(archived) : "None", null, () -> {
                    sheet.dismiss();
                    archivedView = true;
                    requestsView = false;
                    renderInbox();
                }));
        sheet.action(R.drawable.ic_smartphone, "Linked devices", false, () -> new DeviceLinks(this).open(chats));
        sheet.action(R.drawable.ic_qr, "Your code", false, this::share);
        sheet.endGroup();
        View rule = new View(this);
        rule.setBackgroundColor(lineSoft);
        LinearLayout.LayoutParams ruleAt = new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this));
        ruleAt.topMargin = ruleAt.bottomMargin = dp(8);
        sheet.body.addView(rule, ruleAt);
        sheet.action(R.drawable.ic_user, "Settings", false, this::settings);
        sheet.show();
    }

    // ------------------------------------------------------------------ people sheets

    /** A person in a sheet: avatar 40, name, a status line in meta. */
    private LinearLayout personRow(String id, String name, String presence, String note, int noteColor) {
        LinearLayout row = MycelUi.row(this);
        row.setMinimumHeight(dp(60));
        row.setPadding(dp(16), dp(10), dp(16), dp(10));
        row.addView(MycelUi.avatar(this, id, name, 40, presence, raised), dp(40), dp(40));
        LinearLayout labels = column();
        labels.setPadding(dp(12), 0, dp(8), 0);
        labels.addView(MycelUi.oneLine(ink(name, MycelUi.Type.NAME)));
        if (!note.isEmpty()) labels.addView(tone(note, MycelUi.Type.META, noteColor));
        row.addView(labels, weight());
        row.setTag(68);
        row.setContentDescription(note.isEmpty() ? name : name + ", " + note);
        row.setBackground(
                MycelUi.pressed(
                        new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT),
                        new android.graphics.drawable.ColorDrawable(surface)));
        return row;
    }

    private void nearbyPanel() {
        command(
                "list_nearby",
                value -> {
                    if (value instanceof JSONArray) nearbyPeople = (JSONArray) value;
                    MycelSheet sheet = new MycelSheet(this, "Nearby", "Close", null, null);
                    sheet.note(
                            "People using Mycel on the same network or over a direct radio link. No"
                                    + " internet needed.");
                    for (JSONObject person : objects(nearbyPeople)) {
                        boolean contact = person.optBoolean("isContact");
                        LinearLayout row =
                                personRow(
                                        person.optString("id"),
                                        person.optString("name"),
                                        MycelUi.NEARBY,
                                        contact ? "In your contacts" : "Not in your contacts",
                                        muted);
                        row.setOnClickListener(
                                v -> {
                                    sheet.dismiss();
                                    nearbyPerson(person);
                                });
                        sheet.addRow(row);
                    }
                    if (nearbyPeople.length() == 0)
                        sheet.note("Nobody nearby right now. Keep Mycel open on both devices to find each other.");
                    sheet.endGroup();
                    sheet.button("Nearby Bluetooth", MycelUi.SECONDARY, () -> NearbyRadios.settings(this));
                    sheet.show();
                });
    }

    // ------------------------------------------------------------------ chat
    // Paper, board 09: bubbles (with group tints and the voice note), delivery states, the
    // composer and its states, the chat header, the request banner, notices.

    private int othersIn(JSONObject c) {
        int n = 0;
        for (JSONObject m : objects(c.optJSONArray("members")))
            if (!m.optBoolean("isMe") && !"keeper".equals(m.optString("role"))) n++;
        return n;
    }

    /** The status under the name: "Nearby", "Online" (after an 8 dot), or "4 people". */
    private String chatSubtitle(JSONObject c, String presence) {
        if (c.optBoolean("linkedCopy")) return getString(canSendText(c) ? R.string.linked_text : R.string.linked_read);
        if (c.optBoolean("selfChat")) return getString(R.string.self_chat_subtitle);
        int people = othersIn(c) + 1;
        if (!c.optBoolean("active")) return "You’re no longer in this group";
        if (c.optBoolean("request"))
            return c.optBoolean("direct") ? "Message request" : "Message request · " + people + " people";
        if (c.optBoolean("direct"))
            return presence != null && !MycelUi.OFFLINE.equals(presence)
                    ? MycelUi.presenceLabel(presence)
                    : "No live connection";
        return people + " people";
    }

    private String composerHint() {
        return "Message";
    }

    private void renderChat() {
        page = null;
        appearance = new ChatAppearance(this, ChatAppearance.read(prefs, chat));
        shell(bg, DETAIL, chat.optString("title"));
        String id = chat.optString("id");
        boolean group = !chat.optBoolean("direct");
        // Chat header (7.7): 56 on bg. Back 40 (glyph 22, stroke 2), avatar 40, name in title type,
        // status in meta ink-2 after an 8 dot. Ring buttons for audio and video call.
        toolbar.removeAllViews();
        toolbar.setPadding(dp(4), 0, dp(10), 0);
        // Beside Chats there's nothing to go back to (Paper 08).
        if (split == null)
            toolbar.addView(
                    MycelUi.iconButton(this, R.drawable.ic_chevron_left, 22, ink, "Back to Chats", () -> select(null)));
        else toolbar.setPaddingRelative(dp(16), 0, dp(10), 0);
        String presence = MycelUi.directPresence(chat, friends);
        LinearLayout who = MycelUi.row(this);
        who.addView(MycelUi.chatAvatar(this, chat, 40, null, bg), dp(40), dp(40));
        LinearLayout heading = column();
        heading.setPadding(dp(10), 0, dp(4), 0);
        TextView chatTitle = MycelUi.oneLine(ink(chat.optString("title"), MycelUi.Type.TITLE));
        MycelUi.heading(chatTitle);
        screenHeading = chatTitle;
        heading.addView(chatTitle);
        LinearLayout statusLine = MycelUi.row(this);
        if (!chat.optBoolean("linkedCopy") && !group && (MycelUi.NEARBY.equals(presence) || MycelUi.ONLINE.equals(presence))) {
            View dot = new View(this);
            dot.setBackground(MycelUi.circle(MycelUi.presenceColor(this, presence)));
            LinearLayout.LayoutParams dotAt = new LinearLayout.LayoutParams(dp(8), dp(8));
            dotAt.rightMargin = dp(6);
            statusLine.addView(dot, dotAt);
        }
        headerStatus = MycelUi.oneLine(tone(chatSubtitle(chat, presence), MycelUi.Type.META, muted));
        headerStatusText = headerStatus.getText().toString();
        statusLine.addView(headerStatus);
        heading.addView(statusLine);
        who.addView(heading, weight());
        who.setContentDescription(chat.optString("title") + ", " + headerStatus.getText() + ". Chat info");
        who.setOnClickListener(v -> details());
        toolbar.addView(who, weight());
        if (!chat.optBoolean("request") && canReply(chat) && othersIn(chat) > 0) {
            toolbar.addView(MycelUi.ringButton(this, R.drawable.ic_phone_lg, "Audio call", () -> voiceCall(id)));
            View gap = new View(this);
            toolbar.addView(gap, dp(4), 1);
            toolbar.addView(MycelUi.ringButton(this, R.drawable.ic_video_lg, "Video call", () -> videoCall(id)));
        }
        toolbar.setMinimumHeight(dp(56));
        toolbar.setLayoutParams(new LinearLayout.LayoutParams(-1, -2));
        headRule = new View(this);
        headRule.setBackgroundColor(lineSoft);
        headRule.setVisibility(View.INVISIBLE);
        root.addView(headRule, 1, new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this)));
        timeline = scrollable(content);
        timeline.setPadding(dp(16), 0, dp(16), dp(8));
        chatScroll = scroll;
        scroll.addOnLayoutChangeListener((v, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (b - t != oldB - oldT) for (View bubble : mineBubbles) bubble.invalidate();
        });
        View chatRule = headRule;
        scroll.setOnScrollChangeListener(
                (v, x, y, ox, oy) -> {
                    chatRule.setVisibility(y > 0 ? View.VISIBLE : View.INVISIBLE);
                    for (View b : mineBubbles) b.invalidate();
                });
        transientStatus = tone("", MycelUi.Type.META, faint);
        transientStatus.setGravity(Gravity.CENTER);
        transientStatus.setPadding(dp(16), dp(4), dp(16), 0);
        transientStatus.setVisibility(View.GONE);
        content.addView(transientStatus, -1, -2);
        fillTimeline();
        if (chat.optBoolean("request")) {
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
            at.setMargins(dp(12), dp(4), dp(12), dp(12));
            content.addView(requestBanner(), at);
        } else if (canSendText(chat)) {
            if (!chat.optBoolean("linkedCopy") && !group && !chat.optBoolean("selfChat") && (presence == null || MycelUi.OFFLINE.equals(presence))) {
                JSONObject other = MycelUi.otherMember(chat);
                String first = firstName(other == null ? chat.optString("title") : other.optString("name", chat.optString("title")));
                View away = notice(R.drawable.ic_clock,
                        getString(R.string.delivery_waiting, first));
                away.setPadding(dp(24), dp(8), dp(24), 0);
                content.addView(away, -1, -2);
            }
            content.addView(composerBar(), -1, -2);
        } else {
            TextView off =
                    tone(
                            chat.optBoolean("linkedCopy") ? getString(R.string.linked_read) :
                            chat.optBoolean("active") ? "This chat is read-only." : "You’re no longer in this group.",
                            MycelUi.Type.META,
                            faint);
            off.setGravity(Gravity.CENTER);
            pad(off, 16, 16);
            content.addView(off, -1, -2);
        }
        landOnHeading();
        updateBack();
    }

    // ------------------------------------------------------------------ composer (7.6)

    private LinearLayout fieldBox, quoteSlot, recordLine;
    private FrameLayout leadSlot, trailSlot;
    private String editingId;
    private boolean recording, holdingVoice;
    private VoiceHold voiceHold;
    private String recordChat, recordReply;
    private File recordFile;
    private long recordStart;
    private LiveBars liveBars;
    private TextView recordTimer;

    /**
     * On the chat ground, padding 8 x 12. Leading button, field, trailing button, gaps 8, aligned
     * to the bottom. Field: fill, radius 20, min 40, padding 9 x 16, body, "Message" in ink-3.
     * Trailing: mic when empty; send (arrow up, white) on a 40 accent circle with text.
     */
    private View composerBar() {
        LinearLayout bar = MycelUi.row(this);
        bar.setGravity(Gravity.BOTTOM);
        bar.setPadding(dp(8), dp(8), dp(8), dp(8));
        leadSlot = new FrameLayout(this);
        bar.addView(leadSlot, dp(44), dp(44));
        fieldBox = column();
        fieldBox.setBackground(MycelUi.round(tok(R.color.mycel_fill), MycelUi.dimen(this, R.dimen.mycel_r_field)));
        fieldBox.setMinimumHeight(dp(40));
        quoteSlot = column();
        fieldBox.addView(quoteSlot, -1, -2);
        composer = new EditText(this);
        composer.setHint(composerHint());
        composer.setHintTextColor(faint);
        composer.setTextColor(ink);
        MycelUi.type(composer, MycelUi.Type.BODY);
        composer.setBackground(null);
        composer.setSingleLine(false);
        composer.setInputType(
                android.text.InputType.TYPE_CLASS_TEXT
                        | android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE
                        | android.text.InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        composer.setMaxLines(6);
        composer.setMinHeight(dp(40));
        composer.setMinimumHeight(dp(40));
        composer.setGravity(Gravity.CENTER_VERTICAL | Gravity.START);
        composer.setPadding(dp(16), dp(9), dp(16), dp(9));
        String draftId = selected;
        boolean showTyping = !chat.optBoolean("selfChat") && !chat.optBoolean("linkedCopy");
        composer.setText(saved("draft", draftId));
        composer.setSelection(composer.length());
        composer.addTextChangedListener(
                new TextWatcher() {
                    public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

                    public void afterTextChanged(Editable s) {}

                    public void onTextChanged(CharSequence s, int start, int before, int count) {
                        if (editingId == null) saveText("draft", draftId, s.toString());
                        updateTrailing();
                        long now = SystemClock.elapsedRealtime();
                        if (showTyping && s.length() > 0 && now - lastTyping > 2400 && resumed && editingId == null) {
                            lastTyping = now;
                            Core.worker.execute(
                                    () -> {
                                        try {
                                            Core.run("set_typing", Core.args("id", draftId));
                                        } catch (Exception ignored) {
                                        }
                                    });
                        }
                    }
                });
        composer.setOnKeyListener(
                (v, key, event) -> {
                    if (key == KeyEvent.KEYCODE_ESCAPE && editingId != null) {
                        if (event.getAction() == KeyEvent.ACTION_UP) stopEditing();
                        return true;
                    }
                    if (key != KeyEvent.KEYCODE_ENTER && key != KeyEvent.KEYCODE_NUMPAD_ENTER)
                        return false;
                    if (event.getDeviceId() == android.view.KeyCharacterMap.VIRTUAL_KEYBOARD
                            || event.isAltPressed()) return false;
                    if (android.view.inputmethod.BaseInputConnection.getComposingSpanStart(composer.getText()) >= 0)
                        return false;
                    if (event.isShiftPressed()) {
                        if (event.getAction() == KeyEvent.ACTION_DOWN && event.getRepeatCount() == 0) {
                            int a = Math.max(0, composer.getSelectionStart()),
                                    b = Math.max(0, composer.getSelectionEnd());
                            composer.getText().replace(Math.min(a, b), Math.max(a, b), "\n");
                        }
                        return true;
                    }
                    if (event.getAction() == KeyEvent.ACTION_DOWN && event.getRepeatCount() == 0) send();
                    return true;
                });
        fieldBox.addView(composer, -1, -2);
        recordLine = MycelUi.row(this);
        recordLine.setPadding(dp(16), 0, dp(12), 0);
        recordLine.setMinimumHeight(dp(40));
        recordLine.setVisibility(View.GONE);
        fieldBox.addView(recordLine, -1, -2);
        LinearLayout.LayoutParams fieldAt = weight();
        fieldAt.leftMargin = dp(4);
        fieldAt.rightMargin = dp(4);
        fieldAt.bottomMargin = dp(2);
        bar.addView(fieldBox, fieldAt);
        trailSlot = new FrameLayout(this);
        bar.addView(trailSlot, dp(44), dp(44));
        updateReplyBar();
        updateLeading();
        updateTrailing();
        return bar;
    }

    private void updateLeading() {
        if (leadSlot == null) return;
        leadSlot.removeAllViews();
        if (chat != null && chat.optBoolean("linkedCopy")) {
            leadSlot.setVisibility(View.GONE);
            return;
        }
        leadSlot.addView(
                recording
                        ? MycelUi.iconButton(this, R.drawable.ic_trash_lg, 22, muted, getString(R.string.media_discard_voice), this::cancelVoiceInput)
                        : MycelUi.iconButton(this, R.drawable.ic_plus_lg, 22, muted, "Attach a photo, file or voice note", this::attachmentMenu),
                new FrameLayout.LayoutParams(dp(44), dp(44)));
    }

    private String trailingKind = "";

    /** Mic when empty; send on the accent circle with text; check while editing. 150 ms swap. */
    private void updateTrailing() {
        // Replacing the touched mic would cancel the gesture before its release.
        if (trailSlot == null || composer == null || holdingVoice) return;
        boolean linked = chat != null && chat.optBoolean("linkedCopy");
        boolean hasText = linked ? !composer.getText().toString().trim().isEmpty()
                : composer.length() > 0 || (selected != null && attachment(selected) != null);
        trailSlot.setVisibility(linked && !hasText ? View.INVISIBLE : View.VISIBLE);
        if (linked && !hasText) return;
        String kind = recording ? "send" : editingId != null ? "check" : hasText ? "send" : "mic";
        if (kind.equals(trailingKind)) return;
        boolean first = trailingKind.isEmpty();
        trailingKind = kind;
        if (voiceHold != null) {
            voiceHold.cancel();
            voiceHold = null;
        }
        View next;
        if (kind.equals("mic")) {
            next = MycelUi.iconButton(this, R.drawable.ic_mic_lg, 22, muted, getString(R.string.media_record), this::startRecording);
            next.setTooltipText(getString(R.string.media_hold_help));
            voiceHold = new VoiceHold(next, () -> beginRecording(true), this::finishRecording);
        } else {
            FrameLayout hit = new FrameLayout(this);
            FrameLayout circle = new FrameLayout(this);
            circle.setBackground(
                    MycelUi.pressed(MycelUi.circle(appearance.accent), MycelUi.circle(appearance.accentHover)));
            circle.setDuplicateParentStateEnabled(true);
            circle.addView(
                    MycelUi.glyph(this, kind.equals("check") ? R.drawable.ic_check : R.drawable.ic_arrow_up, 20, appearance.accentInk),
                    new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
            hit.addView(circle, new FrameLayout.LayoutParams(dp(40), dp(40), Gravity.CENTER));
            hit.setContentDescription(kind.equals("check") ? "Save the edit" : recording ? getString(R.string.media_send_voice) : "Send");
            hit.setClickable(true);
            hit.setOnClickListener(v -> {
                if (recording) finishRecording(true);
                else send();
            });
            next = hit;
        }
        FrameLayout slot = trailSlot;
        View old = slot.getChildCount() > 0 ? slot.getChildAt(slot.getChildCount() - 1) : null;
        if (old != null) old.setEnabled(false);
        trailSlot.addView(next, new FrameLayout.LayoutParams(dp(44), dp(44)));
        if (old == null || first || MycelUi.reducedMotion(this)) {
            if (old != null) trailSlot.removeView(old);
            return;
        }
        next.setAlpha(0f);
        next.animate().alpha(1f).setDuration(MycelUi.DUR_SWAP);
        old.animate().alpha(0f).setDuration(MycelUi.DUR_SWAP).withEndAction(() -> slot.removeView(old));
        if (android.os.Build.VERSION.SDK_INT >= 31) {
            old.setRenderEffect(android.graphics.RenderEffect.createBlurEffect(dp(4), dp(4), android.graphics.Shader.TileMode.DECAL));
        }
    }

    private String fileLabel(Uri uri) {
        String name = uri.getLastPathSegment();
        try (Cursor c = getContentResolver().query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) name = c.getString(0);
        } catch (Exception ignored) {
        }
        return name == null ? "File" : name;
    }

    private static String firstName(String name) {
        String n = name.trim();
        int space = n.indexOf(' ');
        return space > 0 ? n.substring(0, space) : n;
    }

    private View fieldQuote(int icon, String label, String line, Runnable close) {
        LinearLayout quote = MycelUi.row(this);
        quote.setBackground(MycelUi.round(tok(R.color.mycel_quote_fill), MycelUi.dimen(this, R.dimen.mycel_r_lg)));
        quote.setPadding(dp(10), dp(8), dp(8), dp(8));
        View barView = new View(this);
        barView.setBackground(MycelUi.round(accent, dp(1)));
        quote.addView(barView, dp(2), -1);
        LinearLayout words = column();
        words.setPadding(dp(10), 0, dp(8), 0);
        LinearLayout head = MycelUi.row(this);
        if (icon != 0) {
            ImageView g = MycelUi.glyph(this, icon, 16, accent);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(16), dp(16));
            at.rightMargin = dp(6);
            head.addView(g, at);
        }
        TextView title = tone(label, MycelUi.Type.META, accent);
        title.setTypeface(MycelUi.semibold(this));
        head.addView(title);
        words.addView(head);
        if (!line.isEmpty()) {
            TextView said = MycelUi.oneLine(tone(line, MycelUi.Type.META, muted));
            said.setTextSize(14);
            MycelUi.lineHeight(said, 18);
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
            at.topMargin = dp(2);
            words.addView(said, at);
        }
        quote.addView(words, weight());
        FrameLayout x = MycelUi.iconButton(this, R.drawable.ic_close, 18, faint, "Cancel", close);
        x.getChildAt(0).setBackground(null);
        quote.addView(x, dp(32), dp(32));
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.setMargins(dp(4), dp(4), dp(4), 0);
        quote.setLayoutParams(at);
        return quote;
    }

    private void startEditing(JSONObject msg) {
        editingId = msg.optString("id");
        saveText("reply", selected, "");
        if (composer != null) {
            composer.setText(msg.optString("body"));
            composer.setSelection(composer.length());
            composer.requestFocus();
        }
        updateReplyBar();
    }

    private void stopEditing() {
        editingId = null;
        if (composer != null) {
            composer.setText(saved("draft", selected));
            composer.setSelection(composer.length());
        }
        trailingKind = "";
        updateReplyBar();
    }

    private void startRecording() {
        beginRecording(false);
    }

    private boolean canRecordHere() {
        return resumed && !isFinishing() && !isDestroyed() && composer != null && composer.isAttachedToWindow()
                && selected != null && chat != null && canReply(chat) && editingId == null && !sending
                && CallCenter.active() == null
                && (shownCall == null || "joinable".equals(shownCall.optString("state")));
    }

    private boolean beginRecording(boolean held) {
        if (recording || !canRecordHere()) return false;
        String id = selected;
        if (held && (composer.length() != 0 || attachment(id) != null)) return false;
        if (checkSelfPermission(android.Manifest.permission.RECORD_AUDIO)
                != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            // A permission dialog ends the gesture. A grant must never start the mic by itself.
            permission(android.Manifest.permission.RECORD_AUDIO, () -> {
                if (id.equals(selected)) toast(getString(R.string.media_mic_ready));
            });
            return false;
        }
        File file;
        try {
            file = mediaDraft(".m4a");
        } catch (IOException e) {
            toast(e.getMessage());
            return false;
        }
        android.media.MediaRecorder r = null;
        try {
            VoiceNotes.stop();
            stopPlayer();
            r = new android.media.MediaRecorder();
            r.setAudioSource(android.media.MediaRecorder.AudioSource.MIC);
            r.setOutputFormat(android.media.MediaRecorder.OutputFormat.MPEG_4);
            r.setAudioEncoder(android.media.MediaRecorder.AudioEncoder.AAC);
            r.setOutputFile(file.getPath());
            r.setOnErrorListener((source, what, extra) -> {
                if (source == recorder) {
                    cancelVoiceInput();
                    toast(getString(R.string.media_record_failed));
                }
            });
            r.prepare();
            r.start();
        } catch (Exception e) {
            if (r != null) r.release();
            file.delete();
            toast(getString(R.string.media_record_failed));
            return false;
        }
        recorder = r;
        recordFile = file;
        recordChat = id;
        recordReply = saved("reply", id);
        recordStart = SystemClock.elapsedRealtime();
        showRecordingControls(held);
        main.post(recordTick);
        return true;
    }

    private void showRecordingControls(boolean held) {
        recording = true;
        holdingVoice = held;
        composer.setVisibility(View.GONE);
        quoteSlot.setVisibility(View.GONE);
        recordLine.removeAllViews();
        recordLine.setVisibility(View.VISIBLE);
        View dot = new View(this);
        dot.setBackground(MycelUi.circle(tok(R.color.mycel_danger)));
        recordLine.addView(dot, dp(8), dp(8));
        recordTimer = MycelUi.tabular(ink("0:00", MycelUi.Type.PREVIEW));
        LinearLayout.LayoutParams tAt = new LinearLayout.LayoutParams(-2, -2);
        tAt.setMarginStart(dp(8));
        recordLine.addView(recordTimer, tAt);
        LinearLayout.LayoutParams bAt = new LinearLayout.LayoutParams(0, held ? -2 : dp(24), 1);
        bAt.setMarginStart(dp(12));
        if (held) {
            TextView hint = tone(getString(R.string.media_slide_cancel), MycelUi.Type.META, muted);
            hint.setGravity(Gravity.CENTER);
            recordLine.addView(hint, bAt);
        } else {
            liveBars = new LiveBars(this, faint);
            recordLine.addView(liveBars, bAt);
        }
        recordLine.setContentDescription(getString(R.string.media_recording));
        updateLeading();
        updateTrailing();
    }

    private final Runnable recordTick =
            new Runnable() {
                public void run() {
                    if (!recording || recorder == null) return;
                    if (!recordChat.equals(selected) || !canRecordHere()) {
                        cancelVoiceInput();
                        return;
                    }
                    if (recordTimer != null)
                        recordTimer.setText(MycelUi.duration(SystemClock.elapsedRealtime() - recordStart));
                    try {
                        if (liveBars != null) liveBars.push(recorder.getMaxAmplitude() / 32767f);
                    } catch (RuntimeException ignored) {
                    }
                    main.postDelayed(this, 90);
                }
            };

    private void cancelVoiceInput() {
        if (voiceHold != null) voiceHold.cancel();
        if (recording) finishRecording(false);
    }

    private void finishRecording(boolean send) {
        if (!recording) return;
        main.removeCallbacks(recordTick);
        android.media.MediaRecorder r = recorder;
        File file = recordFile;
        String id = recordChat, reply = recordReply;
        boolean held = holdingVoice;
        boolean valid = SystemClock.elapsedRealtime() - recordStart >= 400;
        recorder = null;
        recordFile = null;
        recordChat = recordReply = null;
        recording = holdingVoice = false;
        liveBars = null;
        recordTimer = null;
        try {
            r.stop();
        } catch (RuntimeException e) {
            valid = false;
        } finally {
            r.release();
        }
        if (recordLine != null) recordLine.setVisibility(View.GONE);
        if (composer != null) composer.setVisibility(View.VISIBLE);
        if (quoteSlot != null) quoteSlot.setVisibility(View.VISIBLE);
        if (!held) trailingKind = "";
        updateLeading();
        updateTrailing();
        if (!send || !id.equals(selected) || !canRecordHere() || !reply.equals(saved("reply", id))) {
            file.delete();
            if (held && resumed && id.equals(selected) && composer != null) toast(getString(R.string.media_canceled));
            return;
        }
        if (!valid || file.length() == 0) {
            file.delete();
            toast(getString(R.string.media_too_short));
            return;
        }
        sending = true;
        Core.worker.execute(() -> {
            try {
                sendContent(id, "", Uri.fromFile(file), reply);
            } catch (Exception e) {
                runOnUiThread(() -> voiceSent(id, reply, file, false));
                return;
            }
            runOnUiThread(() -> voiceSent(id, reply, file, true));
        });
    }

    private void voiceSent(String id, String reply, File file, boolean sent) {
        sending = false;
        // Check and restore on the UI thread so new edits cannot race a failed upload.
        boolean sameReply = reply.equals(saved("reply", id));
        boolean empty = saved("draft", id).isEmpty() && attachment(id) == null;
        if (!sent && sameReply && empty) {
            saveText("attachment", id, Uri.fromFile(file).toString());
        } else {
            file.delete();
        }
        if (sent && sameReply && empty) saveText("reply", id, "");
        if (isDestroyed() || isFinishing()) return;
        if (id.equals(selected)) updateReplyBar();
        if (sent) refresh(false);
        else toast(getString(R.string.media_send_failed));
    }

    /** Live recording bars: 2 wide, 2 apart, ink-3, filling from the right. */
    static final class LiveBars extends View {
        private final java.util.ArrayDeque<Float> levels = new java.util.ArrayDeque<>();
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);

        LiveBars(android.content.Context c, int color) {
            super(c);
            paint.setColor(color);
        }

        void push(float level) {
            levels.addLast(Math.min(1f, (float) Math.sqrt(Math.max(0f, level))));
            while (levels.size() > 200) levels.removeFirst();
            invalidate();
        }

        @Override
        protected void onDraw(Canvas canvas) {
            float d = getResources().getDisplayMetrics().density;
            float x = getWidth() - 2 * d, mid = getHeight() / 2f;
            java.util.Iterator<Float> it = levels.descendingIterator();
            while (it.hasNext() && x >= 0) {
                float h = Math.max(3 * d, it.next() * getHeight());
                canvas.drawRoundRect(x, mid - h / 2, x + 2 * d, mid + h / 2, d, d, paint);
                x -= 4 * d;
            }
        }
    }

    /**
     * Message-request banner (7.14): replaces the composer until answered. Raised, radius 20,
     * padding 16, 12 from the edges. Avatar 40, "Jonas Berg wants to message you" (name type),
     * one line 14/20 ink-2; 16 below, Block (quiet, danger) left, Delete (secondary) and Accept
     * (primary) right, 8 apart. No tint, no ochre.
     */
    private View requestBanner() {
        LinearLayout card = column();
        card.setBackground(MycelUi.round(tok(R.color.mycel_fill), MycelUi.dimen(this, R.dimen.mycel_r_field)));
        card.setPadding(dp(16), dp(16), dp(16), dp(16));
        boolean direct = chat.optBoolean("direct");
        JSONObject person = direct ? MycelUi.otherMember(chat) : byId(chat.optJSONArray("members"), chat.optString("invitedBy"));
        String name = person == null ? chat.optString("title") : person.optString("name", "Someone");
        LinearLayout head = MycelUi.row(this);
        head.setGravity(Gravity.TOP);
        head.addView(
                MycelUi.avatar(this, person == null ? chat.optString("id") : person.optString("id"), name, 40, null, tok(R.color.mycel_fill)),
                dp(40), dp(40));
        LinearLayout words = column();
        words.setPadding(dp(12), 0, 0, 0);
        words.addView(
                ink(direct ? name + " wants to message you" : name + " added you to " + chat.optString("title"), MycelUi.Type.NAME));
        TextView note =
                tone(
                        direct
                                ? firstName(name) + " isn’t in your contacts. Accept to reply and add them."
                                : "Accept to join the group chat and reply.",
                        MycelUi.Type.META,
                        muted);
        note.setTextSize(14);
        MycelUi.lineHeight(note, 20);
        LinearLayout.LayoutParams noteAt = new LinearLayout.LayoutParams(-2, -2);
        noteAt.topMargin = dp(2);
        words.addView(note, noteAt);
        head.addView(words, weight());
        card.addView(head);
        LinearLayout actions = MycelUi.row(this);
        android.widget.Button block = MycelUi.onFill(MycelUi.button(this, "Block", MycelUi.QUIET, () -> blockRequest(chat.optString("id"))), MycelUi.QUIET);
        block.setTextColor(tok(R.color.mycel_danger));
        actions.addView(block, new LinearLayout.LayoutParams(-2, dp(44)));
        actions.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        actions.addView(MycelUi.onFill(MycelUi.button(this, "Delete", MycelUi.SECONDARY, () -> request(false)), MycelUi.SECONDARY), new LinearLayout.LayoutParams(-2, dp(44)));
        LinearLayout.LayoutParams acceptAt = new LinearLayout.LayoutParams(-2, dp(44));
        acceptAt.leftMargin = dp(8);
        actions.addView(MycelUi.button(this, "Accept", MycelUi.PRIMARY, () -> request(true)), acceptAt);
        LinearLayout.LayoutParams actionsAt = new LinearLayout.LayoutParams(-1, -2);
        actionsAt.topMargin = dp(16);
        card.addView(actions, actionsAt);
        return card;
    }

    private void voiceCall(String id) {
        if (shownCall != null) callStatus(true);
        else callWithPermission(id, false);
    }

    private void videoCall(String id) {
        cancelVoiceInput();
        if (shownCall != null && !"ended".equals(shownCall.optString("state"))) {
            videoPanel(shownCall.optString("id"));
            return;
        }
        permission(
                android.Manifest.permission.RECORD_AUDIO,
                () ->
                        permission(
                                android.Manifest.permission.CAMERA,
                                () ->
                                        command(
                                                "start_call",
                                                result -> videoPanel(((JSONObject) result).optString("id")),
                                                "conversation",
                                                id,
                                                "video",
                                                true)));
    }

    /** Day separator (7.5): bubbleMeta 600, ink-3, centred, no line, no pill, 16 above and below. */
    private View dayLabel(long at) {
        TextView label = tone(MycelUi.dayLabel(at), MycelUi.Type.BUBBLE_META, faint);
        label.setTypeface(MycelUi.semibold(this));
        label.setGravity(Gravity.CENTER);
        label.setPadding(0, dp(16), 0, dp(16));
        MycelUi.heading(label);
        return label;
    }

    /** A notice (7.15): inline, centred, max 280, 13/18 ink-3 with a 14 glyph. */
    private View notice(int icon, String value) {
        LinearLayout n = MycelUi.row(this);
        n.setGravity(Gravity.CENTER_HORIZONTAL | Gravity.TOP);
        ImageView g = MycelUi.glyph(this, icon, 14, faint);
        LinearLayout.LayoutParams gAt = new LinearLayout.LayoutParams(dp(14), dp(14));
        gAt.rightMargin = dp(6);
        gAt.topMargin = dp(2);
        n.addView(g, gAt);
        TextView t = tone(value, MycelUi.Type.META, faint);
        MycelUi.lineHeight(t, 18);
        t.setGravity(Gravity.CENTER);
        t.setMaxWidth(dp(260));
        n.addView(t);
        n.setPadding(0, dp(16), 0, dp(4));
        return n;
    }

    /**
     * The meta line inside the last bubble of a run: time and, for yours, the delivery glyph 14.
     * bubbleMeta in mine-meta on yours, ink-3 on theirs, ink-2 on a tint; right-aligned.
     */
    private View meta(JSONObject item, boolean mine, int color) {
        LinearLayout line = MycelUi.row(this);
        line.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        String delivery = item.optString("delivery");
        boolean waiting = item.optBoolean("linkedCopy") && "local".equals(delivery);
        boolean showDelivery = mine && !item.optBoolean("deleted")
                && (waiting || (!item.optBoolean("linkedCopy") && !chat.optBoolean("selfChat")));
        String stamp =
                (item.optBoolean("edited") && !item.optBoolean("deleted") ? "Edited · " : "")
                        + MycelUi.clock(this, item.optLong("sentAt"));
        line.addView(MycelUi.tabular(tone(stamp, MycelUi.Type.BUBBLE_META, color)));
        if (showDelivery) {
            int receipt = "delivered".equals(delivery) ? appearance.delivered : color;
            ImageView tick = deliveryGlyph(delivery, receipt, 14, true);
            if (tick != null) {
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(14), dp(14));
                at.setMarginStart(dp(4));
                line.addView(tick, at);
            }
        }
        line.setContentDescription(
                (item.optBoolean("edited") ? "Edited, " : "")
                        + MycelUi.clock(this, item.optLong("sentAt"))
                        + (showDelivery ? ", " + (waiting ? getString(R.string.linked_wait) : tickLabel(delivery)) : ""));
        line.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        return line;
    }

    private static String tickLabel(String delivery) {
        switch (delivery) {
            case "local":
                return "Waiting to send";
            case "sent":
                return "Sent";
            case "delivered":
                return "Delivered";
            case "read":
                return "Read";
            default:
                return "";
        }
    }

    private final Set<String> openMeta = new HashSet<>();
    private static final long RUN_GAP_MS = 5 * 60_000L;

    private boolean joins(JSONObject a, JSONObject b) {
        return a != null
                && b != null
                && a.optString("author").equals(b.optString("author"))
                && MycelUi.sameDay(a.optLong("sentAt"), b.optLong("sentAt"))
                && Math.abs(b.optLong("sentAt") - a.optLong("sentAt")) < RUN_GAP_MS;
    }

    private void fillTimeline() {
        ScrollView scroll = chatScroll;
        int previousY = scroll.getScrollY();
        boolean follow =
                scrollToNewest
                        || scroll.getHeight() == 0
                        || (timeline.getHeight() - previousY - scroll.getHeight() < dp(56) && historyAnchor == null);
        scrollToNewest = false;
        mineBubbles.clear();
        timeline.removeAllViews();
        if (earlier && messages.length() > 0) {
            android.widget.Button more =
                    MycelUi.button(this, "Earlier messages", MycelUi.QUIET,
                            () -> showWindow(messages.optJSONObject(0).optString("id"), PAGE, 0, null));
            timeline.addView(more, centered());
        } else if (!chat.optBoolean("selfChat")) {
            timeline.addView(
                    notice(R.drawable.ic_lock, chat.optBoolean("direct")
                            ? "End-to-end encrypted. Messages go from device to device."
                            : "End-to-end encrypted. Messages go between the members\u2019 devices."),
                    -1, -2);
        }
        if (messages == null || messages.length() == 0) {
            LinearLayout empty = column();
            empty.setGravity(Gravity.CENTER_HORIZONTAL);
            pad(empty, 24, 40);
            TextView title = ink("No messages yet", MycelUi.Type.NAME);
            title.setGravity(Gravity.CENTER);
            empty.addView(title, -2, -2);
            if (chat.optBoolean("active")) {
                TextView hello = tone(chat.optBoolean("selfChat")
                                ? getString(R.string.self_chat_hint)
                                : "Say hello. Your first message starts the chat.",
                        MycelUi.Type.PREVIEW, muted);
                hello.setGravity(Gravity.CENTER);
                hello.setMaxWidth(dp(280));
                LinearLayout.LayoutParams helloAt = new LinearLayout.LayoutParams(-2, -2);
                helloAt.topMargin = dp(4);
                empty.addView(hello, helloAt);
            }
            timeline.addView(empty, -1, -2);
        }
        View target = null;
        boolean group = !chat.optBoolean("direct");
        int column = getResources().getDisplayMetrics().widthPixels - dp(32);
        int widest = Math.round((group ? column - dp(36) : column) * 0.78f);
        float radius = MycelUi.dimen(this, R.dimen.mycel_r_bubble), joined = MycelUi.dimen(this, R.dimen.mycel_r_sm);
        for (int i = 0; messages != null && i < messages.length(); i++) {
            JSONObject item = messages.optJSONObject(i);
            JSONObject prev = i > 0 ? messages.optJSONObject(i - 1) : null;
            JSONObject next = i + 1 < messages.length() ? messages.optJSONObject(i + 1) : null;
            boolean mine = item.optBoolean("isMine");
            long at = item.optLong("sentAt");
            boolean newDay = prev == null || !MycelUi.sameDay(prev.optLong("sentAt"), at);
            boolean joinsPrev = !newDay && joins(prev, item);
            boolean joinsNext = joins(item, next);
            if (newDay) timeline.addView(dayLabel(at), -1, -2);
            boolean tinted = group && !mine;
            int textColor = mine ? appearance.ink : tinted ? ink : tok(R.color.mycel_theirs_ink);
            int metaColor = mine ? appearance.meta : muted;
            int voiceColor = tinted ? MycelUi.tone(this, item.optString("author")) : appearance.accent;
            boolean showMeta = !joinsNext || openMeta.contains(item.optString("id"));
            LinearLayout row = column();
            row.setGravity(mine ? Gravity.END : Gravity.START);
            if (group && !mine && !joinsPrev) {
                TextView author = tone(item.optString("authorName"), MycelUi.Type.META, muted);
                author.setTypeface(MycelUi.semibold(this));
                author.setPadding(dp(14), newDay ? 0 : dp(8), 0, dp(4));
                row.addView(author);
            }
            float tl = radius, tr = radius, br = radius, bl = radius;
            if (mine) {
                if (joinsPrev) tr = joined;
                if (joinsNext) br = joined;
            } else {
                if (joinsPrev) tl = joined;
                if (joinsNext) bl = joined;
            }
            boolean deleted = item.optBoolean("deleted");
            View.OnLongClickListener openActions =
                    v -> {
                        messageActions(item);
                        return true;
                    };
            View.OnClickListener toggleMeta =
                    v -> {
                        String mid = item.optString("id");
                        if (!openMeta.remove(mid)) openMeta.add(mid);
                        fillTimeline();
                    };
            if (deleted) {
                LinearLayout gone = MycelUi.row(this);
                gone.setBackground(MycelUi.corners(Color.TRANSPARENT, tl, tr, br, bl));
                ((GradientDrawable) gone.getBackground()).setStroke(Math.max(1, dp(1)), tok(R.color.mycel_ring_translucent));
                gone.setPadding(dp(14), dp(9), dp(14), dp(9));
                gone.addView(MycelUi.glyph(this, R.drawable.ic_ban, 14, faint), dp(14), dp(14));
                TextView words = tone(mine ? "You deleted this message" : "Message deleted", MycelUi.Type.PREVIEW, faint);
                words.setPadding(dp(6), 0, 0, 0);
                gone.addView(words);
                gone.setOnLongClickListener(openActions);
                row.addView(gone, -2, -2);
            } else {
                List<JSONObject> photos = new ArrayList<>(), voices = new ArrayList<>(), files = new ArrayList<>(), pending = new ArrayList<>();
                for (JSONObject f : objects(item.optBoolean("linkedCopy") ? null : item.optJSONArray("attachments"))) {
                    if (f.isNull("localPath")) pending.add(f);
                    else if (f.optString("mime").startsWith("image/")) photos.add(f);
                    else if (VoiceNotes.isVoice(f)) voices.add(f);
                    else files.add(f);
                }
                String body = displayBody(this, item);
                boolean hasBubble = !body.isEmpty() || !item.isNull("replyTo") || !voices.isEmpty() || !files.isEmpty() || !pending.isEmpty();
                for (int p = 0; p < photos.size(); p++) {
                    boolean lastPiece = p == photos.size() - 1 && !hasBubble;
                    View photo = photo(photos.get(p), item, tl, tr, lastPiece ? br : joined, lastPiece ? bl : joined, lastPiece && showMeta);
                    LinearLayout.LayoutParams pAt = new LinearLayout.LayoutParams(-2, -2);
                    if (p > 0) pAt.topMargin = dp(2);
                    row.addView(photo, pAt);
                }
                if (hasBubble) {
                    LinearLayout bubble = column();
                    float left = photos.isEmpty() ? tl : joined, right = photos.isEmpty() ? tr : joined;
                    if (mine) {
                        bubble.setBackground(new MineBubble(scroll, bubble, appearance, left, right, br, bl));
                        mineBubbles.add(bubble);
                    } else {
                        int fill = tinted ? MycelUi.tint(this, item.optString("author")) : tok(R.color.mycel_theirs);
                        bubble.setBackground(MycelUi.corners(fill, left, right, br, bl));
                    }
                    boolean quoted = !item.optBoolean("linkedCopy") && !item.isNull("replyTo");
                    int padX = quoted ? 4 : 14;
                    bubble.setPadding(dp(padX), dp(quoted ? 4 : 10), dp(padX), dp(showMeta ? 8 : 10));
                    if (quoted) addBubbleControl(bubble, bubbleQuote(item, mine, widest), openActions);
                    for (JSONObject v : voices) {
                        LinearLayout voice = mine
                                ? VoiceNotes.outgoing(this, v, appearance, () -> messageActions(item))
                                : VoiceNotes.view(this, v, voiceColor, () -> messageActions(item));
                        voice.setPadding(quoted ? dp(0) : -dp(10), 0, 0, 0);
                        bubble.addView(voice, new LinearLayout.LayoutParams(dp(250) - dp(18), -2));
                    }
                    for (JSONObject f : files) addBubbleControl(bubble, fileBlock(f, mine, () -> fileActions(f)), openActions);
                    for (JSONObject f : pending) {
                        String blob = f.optString("blob");
                        addBubbleControl(bubble,
                                fileBlockLabel(f, mine, AttachmentTransfers.label(blob, f.optString("name"), prefs),
                                        () -> AttachmentTransfers.toggle(blob, prefs)), openActions);
                    }
                    if (!body.isEmpty()) {
                        TextView words = tone(body, MycelUi.Type.BODY, textColor);
                        words.setMaxWidth(widest - dp(28));
                        if (quoted) words.setPadding(dp(10), dp(6), dp(10), 0);
                        words.setOnClickListener(toggleMeta);
                        addBubbleControl(bubble, words, openActions);
                    }
                    if (showMeta) {
                        View m = meta(item, mine, metaColor);
                        LinearLayout.LayoutParams mAt = new LinearLayout.LayoutParams(-1, -2);
                        mAt.topMargin = dp(2);
                        if (quoted) mAt.rightMargin = dp(10);
                        bubble.addView(m, mAt);
                    }
                    bubble.setOnLongClickListener(openActions);
                    bubble.setOnClickListener(toggleMeta);
                    LinearLayout.LayoutParams bAt = new LinearLayout.LayoutParams(-2, -2);
                    if (!photos.isEmpty()) bAt.topMargin = dp(2);
                    row.addView(bubble, bAt);
                    if (!voices.isEmpty() || !files.isEmpty()) bubble.setMinimumWidth(dp(250));
                }
                if (chat.optBoolean("direct") && !chat.optBoolean("selfChat") && canReply(chat) && isShareCode(item)) {
                    String c = selected, code = item.optString("body");
                    android.widget.Button sharing =
                            MycelUi.button(this, getString(mine ? R.string.direct_details : R.string.direct_review), MycelUi.SECONDARY, () -> {
                                DirectSharing share = new DirectSharing(this, c);
                                if (mine) share.open();
                                else share.preview(code);
                            });
                    LinearLayout.LayoutParams sAt = new LinearLayout.LayoutParams(-2, -2);
                    sAt.topMargin = dp(4);
                    row.addView(sharing, sAt);
                }
            }
            List<JSONObject> reactionList = objects(item.optJSONArray("reactions"));
            if (!item.optBoolean("linkedCopy") && !reactionList.isEmpty()) row.addView(reactions(item, reactionList, mine));
            // The row includes empty space beside the bubble. Leave it available for scrolling.
            View holder = row;
            if (group && !mine) {
                LinearLayout withFace = MycelUi.row(this);
                withFace.setGravity(Gravity.BOTTOM);
                FrameLayout gutter = new FrameLayout(this);
                if (!joinsNext)
                    gutter.addView(
                            MycelUi.avatar(this, item.optString("author"), item.optString("authorName"), 28, null, bg),
                            new FrameLayout.LayoutParams(dp(28), dp(28)));
                LinearLayout.LayoutParams gutterAt = new LinearLayout.LayoutParams(dp(28), dp(28));
                if (!reactionList.isEmpty()) gutterAt.bottomMargin = dp(28);
                withFace.addView(gutter, gutterAt);
                LinearLayout.LayoutParams columnAt = new LinearLayout.LayoutParams(-2, -2);
                columnAt.leftMargin = dp(8);
                withFace.addView(row, columnAt);
                holder = withFace;
            }
            if (item.optString("id").equals(focusMessage)) target = holder;
            LinearLayout.LayoutParams rowAt = new LinearLayout.LayoutParams(-1, -2);
            rowAt.topMargin = newDay ? 0 : dp(joinsPrev ? 2 : 12);
            timeline.addView(holder, rowAt);
        }
        if (later && messages.length() > 0) {
            timeline.addView(
                    MycelUi.button(this, "Newer messages", MycelUi.QUIET,
                            () -> showWindow(messages.optJSONObject(messages.length() - 1).optString("id"), 0, PAGE, null)),
                    centered());
            timeline.addView(MycelUi.button(this, "Latest messages", MycelUi.QUIET, () -> showWindow(null, 30, 30, null)), centered());
        }
        ScrollView viewport = scroll;
        View hit = target;
        focusMessage = null;
        viewport.post(
                () -> {
                    if (chatScroll != viewport) return;
                    if (hit != null) viewport.scrollTo(0, hit.getTop());
                    else if (follow && !later) viewport.fullScroll(View.FOCUS_DOWN);
                    else viewport.scrollTo(0, previousY);
                });
    }

    /** Clickable children own the touch sequence, so they need the bubble's hold action too. */
    private static void addBubbleControl(LinearLayout bubble, View control, View.OnLongClickListener openActions) {
        control.setOnLongClickListener(openActions);
        bubble.addView(control);
    }

    /**
     * Reply quote inside a bubble: inset 4, radius 14, ink at 6 %, padding 8 x 12 with a 2 accent
     * bar and a 10 gap. Name in meta 600 accent ("You"), one line 14/18 ink-2.
     */
    private View bubbleQuote(JSONObject item, boolean mine, int widest) {
        String quoteId = item.optString("replyTo");
        JSONObject quoted = byId(messages, quoteId);
        LinearLayout quote = MycelUi.row(this);
        int stripe = mine ? appearance.ink : appearance.accent;
        quote.setBackground(MycelUi.round(tok(mine ? R.color.mycel_mine_quote_fill : R.color.mycel_quote_fill),
                MycelUi.dimen(this, R.dimen.mycel_r_quote)));
        quote.setPadding(dp(12), dp(8), dp(12), dp(8));
        View barView = new View(this);
        barView.setBackground(MycelUi.round(stripe, dp(1)));
        quote.addView(barView, dp(2), -1);
        LinearLayout words = column();
        words.setPadding(dp(10), 0, 0, 0);
        TextView who =
                tone(quoted == null ? "Reply" : quoted.optBoolean("isMine") ? "You" : quoted.optString("authorName"),
                        MycelUi.Type.META, stripe);
        who.setTypeface(MycelUi.semibold(this));
        words.addView(who);
        TextView said = MycelUi.oneLine(tone(quoted == null ? "Earlier message" : previewText(quoted),
                MycelUi.Type.QUOTE, mine ? appearance.meta : muted));
        said.setMaxWidth(widest - dp(40));
        words.addView(said);
        quote.addView(words);
        quote.setContentDescription("Show the message this replies to");
        quote.setOnClickListener(v -> showWindow(quoteId, 30, 30, quoteId));
        return quote;
    }

    /**
     * Reactions: chips 4 below the bubble, from 8 in on its outer edge, 4 apart. Height 24, radius
     * full, padding 0 x 8, emoji 14, count in badge type. Others': fill with a 1 line-soft ring,
     * count ink-2. Including yours: accent-soft, count accent.
     */
    private View reactions(JSONObject item, List<JSONObject> list, boolean mine) {
        LinearLayout chips = MycelUi.row(this);
        String me = profile == null ? "" : profile.optString("id");
        for (JSONObject reaction : list) {
            String emoji = reaction.optString("emoji");
            JSONArray by = reaction.optJSONArray("by");
            int n = by == null ? 0 : by.length();
            boolean byMe = contains(by, me);
            LinearLayout chip = MycelUi.row(this);
            chip.setPadding(dp(8), 0, dp(8), 0);
            chip.setBackground(
                    byMe
                            ? MycelUi.round(tok(R.color.mycel_accent_soft), dp(12))
                            : MycelUi.round(tok(R.color.mycel_fill), dp(12), Math.max(1, dp(1)), lineSoft));
            TextView e = new TextView(this);
            e.setText(emoji);
            e.setTextSize(14);
            e.setIncludeFontPadding(false);
            chip.addView(e);
            TextView count = MycelUi.tabular(tone(String.valueOf(n), MycelUi.Type.BADGE, byMe ? accent : muted));
            count.setPadding(dp(3), 0, 0, 0);
            chip.addView(count);
            chip.setContentDescription("Reaction " + emoji + ", " + n + (byMe ? ", including yours" : ""));
            if (canReply(chat)) chip.setOnClickListener(v -> react(item, emoji));
            chip.setMinimumHeight(dp(24));
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
            at.rightMargin = dp(4);
            chips.addView(chip, at);
        }
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.topMargin = dp(4);
        if (mine) at.rightMargin = dp(8);
        else at.leftMargin = dp(8);
        chips.setLayoutParams(at);
        return chips;
    }

    /**
     * Photo: edge to edge, radius 18 with run corners, max 240 x 320. The time on a pill at the
     * bottom-right, 8 in: black at 40 %, white bubbleMeta, height 20, padding 0 x 8.
     */
    private View photo(JSONObject file, JSONObject message, float tl, float tr, float br, float bl, boolean withTime) {
        FrameLayout frame = new FrameLayout(this);
        ImageView image = new ImageView(this);
        image.setScaleType(ImageView.ScaleType.CENTER_CROP);
        image.setBackground(MycelUi.corners(tok(R.color.mycel_surface_3), tl, tr, br, bl));
        image.setClipToOutline(true);
        image.setContentDescription("Photo, " + file.optString("name"));
        String path = file.optString("localPath");
        BitmapFactory.Options bounds = new BitmapFactory.Options();
        bounds.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(path, bounds);
        int maxW = dp(240), maxH = dp(320), w = maxW, h = dp(180);
        if (bounds.outWidth > 0 && bounds.outHeight > 0) {
            float scale = Math.min(maxW / (float) bounds.outWidth, maxH / (float) bounds.outHeight);
            w = Math.round(bounds.outWidth * scale);
            h = Math.round(bounds.outHeight * scale);
            if (w < dp(120)) w = dp(120);
        }
        frame.addView(image, new FrameLayout.LayoutParams(w, h));
        if (withTime) {
            TextView pill = MycelUi.tabular(tone(MycelUi.clock(this, message.optLong("sentAt")), MycelUi.Type.BUBBLE_META, Color.WHITE));
            pill.setGravity(Gravity.CENTER);
            pill.setPadding(dp(8), 0, dp(8), 0);
            pill.setBackground(MycelUi.round(tok(R.color.mycel_photo_meta_bg), dp(10)));
            FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(-2, dp(20), Gravity.BOTTOM | Gravity.END);
            at.setMargins(0, 0, dp(8), dp(8));
            frame.addView(pill, at);
        }
        frame.setOnClickListener(v -> {
            if (path.isEmpty()) fileActions(file);
            else showPhoto(Uri.fromFile(new File(path)), false, null);
        });
        frame.setOnLongClickListener(v -> {
            messageActions(message);
            return true;
        });
        Core.worker.execute(
                () -> {
                    BitmapFactory.Options opt = new BitmapFactory.Options();
                    opt.inJustDecodeBounds = true;
                    BitmapFactory.decodeFile(path, opt);
                    opt.inSampleSize = 1;
                    while (Math.max(opt.outWidth, opt.outHeight) / opt.inSampleSize > 1024) opt.inSampleSize *= 2;
                    opt.inJustDecodeBounds = false;
                    Bitmap bmp = BitmapFactory.decodeFile(path, opt);
                    if (bmp != null) runOnUiThread(() -> image.setImageBitmap(bmp));
                });
        return frame;
    }

    /**
     * File: width 260, padding 10. Tile 40, radius 8, white at 60 % on yours (surface-2 on
     * theirs), file glyph 20 accent. Name 15/20 500, middle-truncated; "PDF · 2.4 MB" in meta.
     */
    private View fileBlock(JSONObject f, boolean mine, Runnable open) {
        String ext = f.optString("name");
        int dot = ext.lastIndexOf('.');
        ext = dot > 0 ? ext.substring(dot + 1).toUpperCase(Locale.ROOT) : "File";
        return fileBlockLabel(f, mine, ext + " · " + android.text.format.Formatter.formatShortFileSize(this, f.optLong("size")), open);
    }

    private View fileBlockLabel(JSONObject f, boolean mine, String detail, Runnable open) {
        LinearLayout block = MycelUi.row(this);
        block.setPadding(0, 0, 0, dp(2));
        FrameLayout tile = new FrameLayout(this);
        tile.setBackground(MycelUi.round(mine ? MycelUi.alpha(appearance.ink, 0.16f) : surface, MycelUi.dimen(this, R.dimen.mycel_r_icon)));
        tile.addView(MycelUi.glyph(this, R.drawable.ic_file_lg, 20, mine ? appearance.ink : appearance.accent), new FrameLayout.LayoutParams(dp(20), dp(20), Gravity.CENTER));
        block.addView(tile, dp(40), dp(40));
        LinearLayout words = column();
        words.setPadding(dp(10), 0, 0, 0);
        TextView name = tone(f.optString("name"), MycelUi.Type.PREVIEW, mine ? appearance.ink : ink);
        name.setTypeface(MycelUi.semibold(this));
        name.setSingleLine(true);
        name.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
        name.setMaxWidth(dp(190));
        words.addView(name);
        words.addView(MycelUi.oneLine(tone(detail, MycelUi.Type.META, mine ? appearance.meta : muted)));
        block.addView(words);
        block.setContentDescription(f.optString("name") + ", " + detail);
        block.setOnClickListener(v -> open.run());
        return block;
    }

    private LinearLayout.LayoutParams centered() {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, dp(44));
        at.gravity = Gravity.CENTER_HORIZONTAL;
        at.topMargin = dp(8);
        at.bottomMargin = dp(8);
        return at;
    }

    private void pickFile() {
        pickFile("*/*");
    }

    private void pickFile(String mime) {
        privateMedia = false;
        pickingFor = selected;
        startActivityForResult(
                new Intent(Intent.ACTION_OPEN_DOCUMENT)
                        .setType(mime)
                        .addCategory(Intent.CATEGORY_OPENABLE),
                41);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        com.google.zxing.integration.android.IntentResult scan =
                IntentIntegrator.parseActivityResult(request, result, data);
        if (scan != null) {
            boolean link = scanningLink;
            scanningLink = false;
            if (scan.getContents() != null) {
                if (link) new DeviceLinks(this).preview(scan.getContents());
                else readInvite(scan.getContents());
            }
            return;
        }
        if (request == 62 || request == 63) {
            File captured = request == 63 ? capture : null;
            if (request == 63) capture = null;
            if (result == RESULT_OK && captured != null) showPhoto(Uri.fromFile(captured), true, captured);
            else if (result == RESULT_OK && data != null && data.getData() != null) showPhoto(data.getData(), true, null);
            else if (captured != null) captured.delete();
            return;
        }
        if (request == 57) {
            if (result == RESULT_OK && data != null && data.getData() != null) {
                Uri tree = data.getData();
                submit(
                        () -> new LegacyImport(this, tree).restore(getCacheDir()),
                        r -> {
                            if (r.optBoolean("restartRequired")) restartAfterRestore();
                        });
            }
            return;
        }
        if (request == 55 || request == 56) {
            if (result == RESULT_OK && data != null && data.getData() != null) {
                if (request == 55) exportBackup(data.getData());
                else restoreBackup(data.getData());
            }
            return;
        }
        if (request == 43) {
            File photo = capture;
            String dest = pickingFor;
            capture = null;
            pickingFor = null;
            if (photo != null && result == RESULT_OK && photo.length() > 0 && dest != null)
                prepareMedia(dest, Uri.fromFile(photo), "image/jpeg", photo);
            else if (photo != null) photo.delete();
            return;
        }
        if (request == 42) {
            String path = exportPath;
            exportPath = null;
            if (result == RESULT_OK && data != null && data.getData() != null && path != null) {
                Uri dest = data.getData();
                submit(
                        () -> {
                            try (InputStream in = new FileInputStream(path);
                                    OutputStream out =
                                            getContentResolver().openOutputStream(dest)) {
                                if (out == null)
                                    throw new IOException("Couldn’t open the destination");
                                copy(in, out);
                            }
                            return true;
                        },
                        ignored -> toast("File saved"));
            }
            return;
        }
        if (request == 41
                && result == RESULT_OK
                && data != null
                && data.getData() != null
                && pickingFor != null) {
            Uri file = data.getData();
            if (privateMedia) {
                String dest = pickingFor;
                privateMedia = false;
                pickingFor = null;
                prepareMedia(dest, file, getContentResolver().getType(file), null);
                return;
            }

            try {
                getContentResolver()
                        .takePersistableUriPermission(file, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (SecurityException ignored) {
            }
            setAttachment(pickingFor, file);
            if (pickingFor.equals(selected) && composer != null) composer.setHint("Add a caption");
            toast("File attached");
        }
        pickingFor = null;
    }

    private Object sendContent(String id, String body, Uri uri, String reply) throws Exception {
        JSONObject args = Core.args("id", id, "body", body);
        if (!reply.isEmpty()) args.put("replyTo", reply);
        if (uri == null) return Core.run("send_message", args);
        if ("file".equals(uri.getScheme())) return sendFile(id, args, uri.getPath());
        String name = "Attachment";
        try (Cursor cursor =
                getContentResolver()
                        .query(
                                uri,
                                new String[] {OpenableColumns.DISPLAY_NAME},
                                null,
                                null,
                                null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0))
                name = new File(cursor.getString(0)).getName();
        }
        if (name.isEmpty() || name.equals(".") || name.equals("..")) name = "Attachment";
        File folder = new File(getCacheDir(), UUID.randomUUID().toString());
        if (!folder.mkdir()) throw new IOException("Couldn't prepare the attachment.");
        File staged = new File(folder, name);
        try {
            try (InputStream in = getContentResolver().openInputStream(uri);
                    OutputStream out = new FileOutputStream(staged)) {
                if (in == null) throw new IOException("Couldn't read the attachment.");
                copy(in, out);
            }
            return sendFile(id, args, staged.getPath());
        } finally {
            staged.delete();
            folder.delete();
        }
    }

    private Object sendFile(String id, JSONObject args, String path) throws Exception {
        uploadId = path;
        uploadChat = id;
        try {
            return Core.run("send_message", args.put("attachments", new JSONArray().put(path)));
        } finally {
            uploadId = null;
            uploadChat = null;
        }
    }

    private void send() {
        if (chat == null || !canSendText(chat)) return;
        String id = selected, body = composer.getText().toString();
        Uri file = chat.optBoolean("linkedCopy") ? null : attachment(id);
        String reply = chat.optBoolean("linkedCopy") ? "" : saved("reply", id);
        if (recording || sending || (body.trim().isEmpty() && file == null)) return;
        sending = true;
        submit(
                () -> sendContent(id, body, file, reply),
                value -> {
                    if (Objects.equals(attachment(id), file)) setAttachment(id, null);
                    if (reply.equals(saved("reply", id))) saveText("reply", id, "");
                    if (id.equals(selected) && composer != null) composer.setHint(composerHint());
                    sending = false;
                    if (id.equals(selected)
                            && composer != null
                            && body.contentEquals(composer.getText())) composer.setText("");
                    if (body.equals(saved("draft", id))) saveText("draft", id, "");
                    updateReplyBar();
                    refresh(false);
                });
    }

    private void request(boolean allow) {
        String id = selected;
        submit(
                () ->
                        Core.run(
                                allow ? "allow_replies" : "decline_request",
                                Core.args("id", id, "block", false)),
                value -> select(allow ? id : null));
    }

    /** New chat (SCREENS.md 3): find a person, start a group chat, add by code, find people nearby. */
    private void compose() {
        MycelSheet sheet = new MycelSheet(this, "New chat", "Cancel", null, null);
        LinearLayout contacts = column();
        Consumer<String> draw = q -> drawContacts(sheet, contacts, q);
        LinearLayout.LayoutParams findAt = new LinearLayout.LayoutParams(-1, -2);
        findAt.setMargins(dp(16), 0, dp(16), dp(12));
        sheet.body.addView(searchBox("Find a person", "Find a person", "", draw), findAt);
        sheet.action(R.drawable.ic_users, "New group chat", false, () -> chooseMembers(null));
        sheet.action(R.drawable.ic_scan, getString(R.string.group_join), false,
                () -> new GroupInvitations(this).open(null));
        sheet.action(R.drawable.ic_bookmark, getString(R.string.message_yourself), false,
                () -> command("self_chat", result -> select(((JSONObject) result).optString("id"))));
        sheet.action(R.drawable.ic_qr, "Add someone by code", false, this::share);
        LinearLayout nearby = MycelUi.listRow(this, R.drawable.ic_radio, "Find people nearby", null, new View(this), () -> {
            sheet.dismiss();
            nearbyPanel();
        });
        subtitle(nearby, "On the same Wi\u2011Fi or close by");
        sheet.addRow(nearby);
        sheet.endGroup();
        TextView label = MycelUi.text(this, "Contacts", MycelUi.Type.SECTION_LABEL, faint);
        label.setPadding(dp(16), dp(20), dp(16), dp(8));
        MycelUi.heading(label);
        sheet.body.addView(label);
        sheet.body.addView(contacts, -1, -2);
        draw.accept("");
        sheet.show();
    }

    private void drawContacts(MycelSheet sheet, LinearLayout box, String q) {
        box.removeAllViews();
        String filter = q.trim().toLowerCase(Locale.getDefault());
        List<JSONObject> people = objects(friends);
        people.sort((a, b) -> a.optString("name").compareToIgnoreCase(b.optString("name")));
        int shown = 0;
        for (JSONObject person : people) {
            if (!filter.isEmpty() && !person.optString("name").toLowerCase(Locale.getDefault()).contains(filter)) continue;
            String presence = MycelUi.presenceOf(person);
            boolean waiting = person.optBoolean("awaitingKeys");
            LinearLayout row = personRow(person.optString("id"), person.optString("name"), presence,
                    waiting ? "Waiting to connect" : MycelUi.OFFLINE.equals(presence) ? "" : MycelUi.presenceLabel(presence),
                    waiting ? muted : MycelUi.presenceColor(this, presence));
            row.setOnClickListener(v -> {
                sheet.dismiss();
                startChat(person);
            });
            if (shown++ > 0) {
                View rule = new View(this);
                rule.setBackgroundColor(lineSoft);
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this));
                at.leftMargin = dp(68);
                box.addView(rule, at);
            }
            box.addView(row, -1, -2);
        }
        if (shown == 0) {
            TextView none = tone(people.isEmpty()
                            ? "Add someone with their code, or find them nearby, to start a chat."
                            : "No matches",
                    MycelUi.Type.PREVIEW, muted);
            none.setPadding(dp(16), 0, dp(16), dp(8));
            box.addView(none, -1, -2);
        }
    }

    /** Puts a meta subtitle under a list row's label. */
    private void subtitle(LinearLayout row, String value) {
        int at = row.getChildAt(0) instanceof TextView ? 0 : 1;
        TextView label = (TextView) row.getChildAt(at);
        row.removeViewAt(at);
        label.setPadding(0, 0, 0, 0);
        LinearLayout both = column();
        both.setPadding(0, dp(10), 0, dp(10));
        both.addView(label, new LinearLayout.LayoutParams(-1, -2));
        both.addView(tone(value, MycelUi.Type.META, muted));
        row.addView(both, at, new LinearLayout.LayoutParams(0, -2, 1));
        row.setContentDescription(label.getText() + ", " + value);
    }

    private void openProjectPage(String path) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("https://" + InviteLinks.HOST + path)));
        } catch (android.content.ActivityNotFoundException e) {
            Toast.makeText(this, "Open mycel-chat.com" + path + " in a browser", Toast.LENGTH_LONG).show();
        }
    }

    private void pickAvatar() {
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("image/*")
                .addCategory(Intent.CATEGORY_OPENABLE), 62);
    }

    private void showPhoto(Uri uri, boolean editing, File temporary) {
        submit(() -> {
            try {
                Bitmap bitmap = ProfilePhoto.decodeOriented(this, uri, 2048);
                if (bitmap == null) throw new IOException("Couldn’t open the photo");
                return bitmap;
            } finally {
                if (temporary != null) temporary.delete();
            }
        }, photo -> PhotoPanel.show(this, photo, editing ? this::saveAvatar : null));
    }

    private void saveAvatar(Bitmap crop) {
        submit(() -> {
            File file = null;
            try {
                if (crop != null) file = ProfilePhoto.prepare(this, crop);
                return (JSONObject) Core.run("set_photo", Core.args("path", file == null ? JSONObject.NULL : file.getPath()));
            } finally {
                if (file != null) file.delete();
                if (crop != null) crop.recycle();
            }
        }, person -> {
            profile = person;
            if ("onboarding".equals(page)) welcome(1);
            else settings();
        });
    }

    private void avatarMenu() {
        Map<String, Runnable> actions = new LinkedHashMap<>();
        actions.put("Choose photo", this::pickAvatar);
        actions.put("Take photo", () -> takePhoto(true));
        if (Avatars.photoOf(profile) != null)
            actions.put("Remove photo", () -> new AlertDialog.Builder(this)
                    .setTitle("Remove your photo?").setNegativeButton("Cancel", null)
                    .setPositiveButton("Remove", (dialog, which) -> saveAvatar(null)).show());
        menu("Your photo", actions);
    }

    private void profile() {
        askText("Your name", profile.optString("name"), "Save", value ->
                submit(() -> Core.run("set_name", Core.args("name", value)), saved -> {
                    refresh(false);
                    if ("settings".equals(page)) main.postDelayed(this::settings, 300);
                }));
    }

    // ------------------------------------------------------------------ pages

    /** Settings (SCREENS.md 6), opened from you in the Chats header: list sections on bg (7.11). */
    private void settings() {
        page = "settings";
        shell(bg, DETAIL, getString(R.string.settings_title));
        pageHeader(getString(R.string.settings_title), this::closeSettings);
        LinearLayout body = scrollable(content);
        body.setPadding(dp(16), dp(8), dp(16), dp(32));
        View rule = headRule;
        scroll.setOnScrollChangeListener((v, x, y, ox, oy) -> rule.setVisibility(y > 0 ? View.VISIBLE : View.INVISIBLE));
        String myId = profile == null ? "" : profile.optString("id");
        String myName = profile == null ? "" : profile.optString("name");

        // 1-2. Profile card and your code.
        LinearLayout me = MycelUi.section(this, body, null);
        LinearLayout card = MycelUi.row(this);
        card.setPadding(dp(16), dp(14), dp(16), dp(14));
        FrameLayout face = MycelUi.avatar(this, myId, myName, Avatars.photoOf(profile), 48, null, tok(R.color.mycel_fill));
        face.setContentDescription("Change your photo");
        face.setOnClickListener(view -> avatarMenu());
        card.addView(face, dp(48), dp(48));
        LinearLayout who = column();
        who.setPadding(dp(12), 0, 0, 0);
        who.addView(MycelUi.oneLine(ink(myName, MycelUi.Type.NAME)));
        who.addView(tone("Your name and photo, as your contacts see them", MycelUi.Type.META, muted));
        card.addView(who, weight());
        card.addView(MycelUi.glyph(this, R.drawable.ic_chevron_right, 16, faint), dp(16), dp(16));
        card.setOnClickListener(v -> profile());
        card.setContentDescription(myName + ", your name, as your contacts see it");
        List<View> meRows = new ArrayList<>();
        meRows.add(card);
        meRows.add(MycelUi.listRow(this, R.drawable.ic_qr, "Your code", null, null, this::share));
        MycelUi.divide(this, me, meRows);
        MycelUi.sectionGap(this, body);

        // 3. Privacy.
        LinearLayout privacyGroup = MycelUi.section(this, body, "Privacy");
        MycelUi.Toggle receipts = new MycelUi.Toggle(this, true, on -> change("set_chat_privacy", "readReceipts", on));
        MycelUi.Toggle typing = new MycelUi.Toggle(this, true, on -> change("set_chat_privacy", "typing", on));
        command("chat_privacy", value -> {
            JSONObject s = (JSONObject) value;
            receipts.set(s.optBoolean("readReceipts", true), false);
            typing.set(s.optBoolean("typing", true), false);
        });
        List<View> privacyRows = new ArrayList<>();
        privacyRows.add(MycelUi.listRow(this, R.drawable.ic_check_double, "Read receipts", null, receipts, null));
        privacyRows.add(MycelUi.listRow(this, R.drawable.ic_message_circle_more, "Show when I’m typing", null, typing, null));
        MycelUi.Toggle nearbyName = new MycelUi.Toggle(this, false, on -> {});
        LinearLayout nearbyRow = MycelUi.listRow(this, R.drawable.ic_radio, "Show my name to people nearby", null, nearbyName, null);
        nearbyRow.setEnabled(false);
        java.util.function.Consumer<JSONObject> displayName = result -> {
            boolean visible = result.optBoolean("showNameNearby");
            nearbyName.set(visible, false);
            MycelUi.detail(this, nearbyRow, visible ? "People nearby see your name while Mycel is open." : null);
            nearbyRow.setEnabled(true);
        };
        command("show_name_nearby", value -> displayName.accept((JSONObject) value));
        nearbyRow.setOnClickListener(view -> {
            boolean next = !nearbyName.on();
            nearbyRow.setEnabled(false);
            Core.worker.execute(() -> {
                try {
                    JSONObject saved = (JSONObject) Core.run("set_show_name_nearby", Core.args("showNameNearby", next));
                    runOnUiThread(() -> displayName.accept(saved));
                } catch (Exception error) {
                    runOnUiThread(() -> {
                        nearbyRow.setEnabled(true);
                        toast("Couldn’t update nearby name sharing");
                    });
                }
            });
        });
        privacyRows.add(nearbyRow);
        privacyRows.add(MycelUi.listRow(this, R.drawable.ic_user_x, "Blocked people", null, null, this::blockedContacts));
        MycelUi.divide(this, privacyGroup, privacyRows);
        MycelUi.sectionGap(this, body);

        // 4. Network and the routes Mycel can use right now.
        LinearLayout network = MycelUi.section(this, body, getString(R.string.settings_network));
        FrameLayout segSlot = new FrameLayout(this);
        LinearLayout modeRow = MycelUi.stackedRow(this, R.drawable.ic_globe, getString(R.string.settings_reach), segSlot);
        // Restart Mycel sits directly under the mode, only while the chosen mode is not the running one.
        LinearLayout restartSlot = column();
        View restartRule = new View(this);
        restartRule.setBackgroundColor(tok(R.color.mycel_line_soft));
        LinearLayout.LayoutParams ruleAt = new LinearLayout.LayoutParams(-1, MycelUi.hairPx(this));
        ruleAt.leftMargin = dp(56);
        restartSlot.addView(restartRule, ruleAt);
        LinearLayout restartRow = MycelUi.actionRow(this, R.drawable.ic_rotate_cw, "Restart Mycel", this::restartMycel);
        restartSlot.addView(restartRow, -1, -2);
        restartSlot.setVisibility(View.GONE);
        Consumer<Object> showMode = value -> {
            JSONObject n = (JSONObject) value;
            String running = n.optString("mode"), chosen = n.optString("nextMode", running);
            boolean pending = !chosen.isEmpty() && !chosen.equals(running);
            if (pending)
                MycelUi.detail(this, restartRow,
                        "internet".equals(chosen) ? "To switch to Any network" : "To switch to Local only");
            restartSlot.setVisibility(pending ? View.VISIBLE : View.GONE);
        };
        command("network_status", value -> {
            JSONObject n = (JSONObject) value;
            boolean internet = "internet".equals(n.optString("nextMode", n.optString("mode")));
            segSlot.addView(
                    MycelUi.segmented(this, new String[] {getString(R.string.network_any), getString(R.string.network_local)}, internet ? 0 : 1,
                            i -> command("set_network_mode", showMode, "mode", i == 0 ? "internet" : "lan")),
                    new FrameLayout.LayoutParams(-1, dp(48)));
            showMode.accept(n);
        });
        List<View> netRows = new ArrayList<>();
        netRows.add(modeRow);
        if (NearbyRadios.supported(this)) {
            MycelUi.Toggle[] radio = new MycelUi.Toggle[1];
            radio[0] = new MycelUi.Toggle(this, NearbyRadios.enabled(this), on -> nearbyBluetooth(on, radio[0]));
            netRows.add(MycelUi.listRow(this, R.drawable.ic_bluetooth, getString(R.string.settings_bluetooth), null, radio[0], null));
        }
        if (Build.VERSION.SDK_INT >= 31 && NearbyRadios.supported(this)) {
            sessionRow = MycelUi.listRow(this, R.drawable.ic_clock, getString(R.string.session_title),
                    null, null, () -> NearbySession.review(this));
            netRows.add(sessionRow);
            updateSessionRow();
        }
        netRows.add(MycelUi.listRow(this, R.drawable.ic_radio, getString(R.string.routes_title), null, null, this::routes));
        MycelUi.divide(this, network, netRows);
        network.addView(restartSlot, network.indexOfChild(modeRow) + 1, new LinearLayout.LayoutParams(-1, -2));
        MycelUi.footnote(this, body, getString(Build.VERSION.SDK_INT >= 31 && NearbyRadios.supported(this)
                ? R.string.network_note : R.string.network_note_basic));
        MycelUi.sectionGap(this, body);

        // 5. Delivery. Filled in once the core says what this device can do.
        LinearLayout delivery = column();
        body.addView(delivery, -1, -2);
        loadDelivery(delivery);

        // 6. Notifications.
        LinearLayout alerts = MycelUi.section(this, body, getString(R.string.settings_notifications));
        List<View> alertRows = new ArrayList<>();
        MycelUi.Toggle alertToggle = new MycelUi.Toggle(this, events != null && events.enabled(), this::messageAlerts);
        LinearLayout alertRow = MycelUi.listRow(this, R.drawable.ic_bell, getString(R.string.settings_alerts), null, alertToggle, null);
        alertRows.add(alertRow);
        String[] previews = {getString(R.string.settings_full), getString(R.string.settings_name), getString(R.string.settings_none)};
        alertRows.add(MycelUi.listRow(this, R.drawable.ic_message_circle_more, getString(R.string.settings_previews),
                previews[AlertSettings.show(this).ordinal()], null, () -> {
                    Map<String, Runnable> choices = new LinkedHashMap<>();
                    for (AlertSettings.Show show : AlertSettings.Show.values()) {
                        choices.put(previews[show.ordinal()], () -> {
                            AlertSettings.setShow(this, show);
                            MessageAlerts.withdrawAll(this);
                            settings();
                        });
                    }
                    menu(getString(R.string.settings_previews), choices);
                }));
        alertRows.add(MycelUi.listRow(this, R.drawable.ic_phone_lg, getString(R.string.settings_ring), null,
                new MycelUi.Toggle(this, AlertSettings.ringCalls(this), on -> AlertSettings.setRingCalls(this, on)), null));
        FrameLayout mutedSlot = new FrameLayout(this);
        showMutedCount(mutedSlot);
        alertRows.add(mutedSlot);
        MycelUi.divide(this, alerts, alertRows);
        // Read again whenever Mycel comes back to the front (onResume).
        alertsState = () -> {
            boolean blocked = !systemAlerts();
            alertToggle.set(!blocked && events != null && events.enabled(), false);
            MycelUi.detail(this, alertRow, blocked ? "Turned off in system settings" : null);
        };
        alertsState.run();
        MycelUi.sectionGap(this, body);

        // 7. Appearance.
        LinearLayout look = MycelUi.section(this, body, "Appearance");
        LinearLayout themeRow = MycelUi.stackedRow(this, R.drawable.ic_circle_half, "Theme",
                MycelUi.segmented(this, new String[] {"System", "Light", "Dark"}, themeChoice(this), this::chooseTheme));
        List<View> lookRows = new ArrayList<>();
        lookRows.add(themeRow);
        MycelUi.divide(this, look, lookRows);
        MycelUi.sectionGap(this, body);

        // 8. Devices and backup.
        LinearLayout devices = MycelUi.section(this, body, getString(R.string.settings_devices));
        List<View> deviceRows = new ArrayList<>();
        deviceRows.add(MycelUi.listRow(this, R.drawable.ic_monitor_smartphone, getString(R.string.settings_links), null, null, () -> new DeviceLinks(this).open(chats)));
        deviceRows.add(MycelUi.listRow(this, R.drawable.ic_key, getString(R.string.settings_recovery), null, null, this::recovery));
        deviceRows.add(MycelUi.listRow(this, R.drawable.ic_trash_lg, getString(R.string.erase_title),
                null, null, () -> DeviceReset.review(this)));
        MycelUi.divide(this, devices, deviceRows);
        MycelUi.sectionGap(this, body);

        // 9. About.
        LinearLayout about = MycelUi.section(this, body, "About");
        List<View> aboutRows = new ArrayList<>();
        aboutRows.add(MycelUi.listRow(this, R.drawable.ic_shield, "App privacy", null, null, () -> openProjectPage("/app-privacy/")));
        aboutRows.add(MycelUi.listRow(this, R.drawable.ic_file, "Terms of use", null, null, () -> openProjectPage("/terms/")));
        aboutRows.add(MycelUi.listRow(this, R.drawable.ic_message_circle_more, "Help and report abuse", null, null, () -> openProjectPage("/support/")));
        aboutRows.add(MycelUi.listRow(this, R.drawable.ic_stethoscope, "Diagnostics", null, null, () -> SupportDiagnostics.open(this)));
        MycelUi.divide(this, about, aboutRows);
        LinearLayout footer = column();
        footer.setGravity(Gravity.CENTER_HORIZONTAL);
        footer.setPadding(0, dp(32), 0, 0);
        footer.addView(MycelUi.lockup(this, 24, false), new LinearLayout.LayoutParams(-2, -2));
        String version = "";
        try {
            version = getPackageManager().getPackageInfo(getPackageName(), 0).versionName;
        } catch (Exception ignored) {
        }
        TextView v = tone("Version " + version, MycelUi.Type.META, faint);
        LinearLayout.LayoutParams vAt = new LinearLayout.LayoutParams(-2, -2);
        vAt.topMargin = dp(12);
        footer.addView(v, vAt);
        body.addView(footer, -1, -2);
        updateBack();
    }

    private boolean sessionShown;
    private LinearLayout sessionRow;

    private void updateSessionRow() {
        sessionShown = NearbySession.active();
        if (sessionRow != null && Build.VERSION.SDK_INT >= 31)
            MycelUi.detail(this, sessionRow, NearbySession.summary(this));
    }

    private void routes() {
        command("network_status", result -> {
            JSONObject status = (JSONObject) result;
            MycelSheet info = new MycelSheet(this, getString(R.string.routes_title), getString(android.R.string.ok), null, null);
            boolean internet = "internet".equals(status.optString("mode"));
            info.note(getString(internet ? R.string.network_any : R.string.network_local));
            List<JSONObject> peers = objects(status.optJSONArray("peers"));
            if (peers.isEmpty()) info.note(getString(R.string.routes_empty));
            else {
                for (JSONObject peer : peers) {
                    JSONObject mesh = peer.optJSONObject("mesh");
                    int hops = mesh == null ? 0 : mesh.optInt("hops");
                    String via;
                    if (hops > 0) via = getResources().getQuantityString(R.plurals.route_hops, hops, hops);
                    else if (mesh != null) via = getString(R.string.route_mesh);
                    else if (peer.optJSONArray("available") != null && peer.optJSONArray("available").length() > 0)
                        via = getString(R.string.route_nearby);
                    else via = getString(R.string.route_active);
                    String name = peer.optString("name").trim();
                    if (name.isEmpty()) name = getString(R.string.someone_nearby);
                    info.addRow(MycelUi.listRow(this, R.drawable.ic_radio, name, via, null, null));
                }
                info.endGroup();
            }
            info.note(getString(R.string.routes_background));
            info.note(getString(WakeDelivery.receives() ? (internet && WakeDelivery.enabled(this)
                    ? R.string.wake_available : R.string.wake_off) : R.string.wake_unavailable));
            info.show();
        });
    }

    private void showMutedCount(FrameLayout slot) {
        List<JSONObject> silenced = new ArrayList<>();
        for (JSONObject c : objects(chats))
            if (!c.optBoolean("selfChat") && flag("mute", c)) silenced.add(c);
        slot.removeAllViews();
        slot.addView(MycelUi.listRow(this, R.drawable.ic_bell_off, getString(R.string.muted_title),
                String.valueOf(silenced.size()), null, () -> {
            MycelSheet sheet = new MycelSheet(this, getString(R.string.muted_title), getString(android.R.string.ok), null, null);
            sheet.note(getString(silenced.isEmpty() ? R.string.muted_empty : R.string.muted_hint));
            if (!systemAlerts() || events == null || !events.enabled()) sheet.note(getString(R.string.muted_global));
            for (JSONObject c : silenced) {
                MycelUi.Toggle active = new MycelUi.Toggle(this, !flag("mute", c), on -> {
                    if (flag("mute", c) == on) toggle("mute", c);
                    showMutedCount(slot);
                });
                sheet.addRow(MycelUi.listRow(this, R.drawable.ic_message_circle_more,
                        c.optString("title"), null, active, null));
            }
            sheet.show();
        }), -1, -2);
    }

    private void loadDelivery(LinearLayout slot) {
        submit(() -> new JSONObject[]{
                (JSONObject) Core.run("carrier_status", Core.args()),
                (JSONObject) Core.run("keeper_preferences", Core.args()),
                (JSONObject) Core.run("resource_settings", Core.args()),
                (JSONObject) Core.run("network_status", Core.args())
        }, data -> deliverySection(slot, data[0], data[1], data[2], data[3]));
    }

    // Re-read only this section on success and failure. Never leave an optimistic switch
    // displayed when the core could not save the preference.
    private void updateDelivery(LinearLayout slot, String command, Object... fields) {
        Core.worker.execute(() -> {
            try {
                Core.run(command, Core.args(fields));
            } catch (Exception e) {
                runOnUiThread(() -> { if (!isDestroyed()) alert(getString(R.string.delivery_error), e.getMessage()); });
            } finally {
                runOnUiThread(() -> { if (!isDestroyed() && slot.isAttachedToWindow()) loadDelivery(slot); });
            }
        });
    }

    private String cacheSize(int limit) {
        return limit == 0 ? getString(R.string.cache_off)
                : limit == 1024 ? "1 GiB" : getString(R.string.cache_limit, limit);
    }

    private void chooseCache(LinearLayout slot, JSONObject resources) {
        MycelSheet sheet = new MycelSheet(this, getString(R.string.cache_title), getString(android.R.string.cancel), null, null);
        sheet.note(getString(R.string.cache_note));
        int limit = resources.optInt("cacheMiB");
        for (int size : new int[] {0, 64, 256, 1024}) {
            sheet.action(size == limit ? R.drawable.ic_check : 0, cacheSize(size), false,
                    () -> updateDelivery(slot, "set_resource_settings", "cacheMiB", size));
        }
        sheet.show();
    }

    private void deliverySection(LinearLayout slot, JSONObject carrier, JSONObject keeper,
            JSONObject resources, JSONObject network) {
        if (!"settings".equals(page)) return;
        slot.removeAllViews();
        LinearLayout group = MycelUi.section(this, slot, getString(R.string.delivery_title));
        List<View> rows = new ArrayList<>();
        boolean helping = carrier.optBoolean("enabled");
        if (carrier.optBoolean("available")) {
            MycelUi.Toggle help = new MycelUi.Toggle(this, helping,
                    on -> updateDelivery(slot, "set_carrier", "enabled", on));
            LinearLayout row = MycelUi.listRow(this, R.drawable.ic_arrow_left_right, getString(R.string.delivery_help), null, help, null);
            MycelUi.detail(this, row, getString(R.string.delivery_help_note)).setMaxLines(Integer.MAX_VALUE);
            rows.add(row);
        }
        if (resources.optBoolean("relayAvailable")) {
            MycelUi.Toggle relay = new MycelUi.Toggle(this, resources.optBoolean("relay"),
                    on -> updateDelivery(slot, "set_resource_settings", "relay", on));
            LinearLayout row = MycelUi.listRow(this, R.drawable.ic_radio, getString(R.string.relay_title), null, relay, null);
            MycelUi.detail(this, row, getString(R.string.relay_note)).setMaxLines(Integer.MAX_VALUE);
            rows.add(row);
        }
        if (resources.optBoolean("cacheAvailable")) {
            LinearLayout row = MycelUi.listRow(this, R.drawable.ic_file, getString(R.string.cache_title), null,
                    null, () -> chooseCache(slot, resources));
            MycelUi.detail(this, row, getString(R.string.cache_status,
                    android.text.format.Formatter.formatShortFileSize(this, resources.optLong("usedBytes")),
                    cacheSize(resources.optInt("cacheMiB"))));
            rows.add(row);
        }
        rows.add(MycelUi.listRow(this, R.drawable.ic_server, getString(R.string.settings_delivery_device),
                keeper.optBoolean("enabled") && !keeper.optString("keeperName").isEmpty() ? keeper.optString("keeperName") : getString(R.string.settings_no_device),
                null, () -> new DeliverySettings(this).keeper()));
        boolean online = "internet".equals(network.optString("mode")) && "internet".equals(network.optString("nextMode"));
        if (WakeDelivery.available() && (online || WakeDelivery.enabled(this))) {
            MycelUi.Toggle[] wake = new MycelUi.Toggle[1];
            wake[0] = new MycelUi.Toggle(this, WakeDelivery.enabled(this), on -> {
                if (on && !online) {
                    wake[0].set(false, false);
                    toast(getString(R.string.wake_off));
                } else wakePreference(on, wake[0]);
            });
            LinearLayout wakeRow = MycelUi.listRow(this, R.drawable.ic_moon, getString(
                    WakeDelivery.receives() ? R.string.wake_receive : R.string.wake_send), null, wake[0], null);
            MycelUi.detail(this, wakeRow, online ? getString(R.string.wake_service, WakeDelivery.host())
                    : getString(R.string.wake_off));
            rows.add(wakeRow);
        }
        MycelUi.divide(this, group, rows);
        if (helping && carrier.optInt("heldBundles") > 0) {
            int held = carrier.optInt("heldBundles");
            MycelUi.footnote(this, slot, getResources().getQuantityString(R.plurals.held_messages, held, held));
        }
        MycelUi.sectionGap(this, slot);
    }

    static final String UI_PREFS = "mycel-ui";

    /** 0 system, 1 light, 2 dark. Kept outside the profile so it applies before Mycel opens. */
    static int themeChoice(android.content.Context c) {
        return c.getSharedPreferences(UI_PREFS, MODE_PRIVATE).getInt("theme", 0);
    }

    private void chooseTheme(int choice) {
        if (choice == themeChoice(this)) return;
        getSharedPreferences(UI_PREFS, MODE_PRIVATE).edit().putInt("theme", choice).commit();
        // Let the segmented control finish its move, then rebuild in the new theme.
        main.postDelayed(this::recreate, 180);
    }

    @Override
    protected void attachBaseContext(android.content.Context base) {
        int choice = themeChoice(base);
        if (choice != 0) {
            Configuration c = new Configuration(base.getResources().getConfiguration());
            c.uiMode = (c.uiMode & ~Configuration.UI_MODE_NIGHT_MASK)
                    | (choice == 2 ? Configuration.UI_MODE_NIGHT_YES : Configuration.UI_MODE_NIGHT_NO);
            base = base.createConfigurationContext(c);
        }
        super.attachBaseContext(base);
    }

    /** Turning Bluetooth on says what it shares first; cancelling puts the toggle back. */
    private void nearbyBluetooth(boolean on, MycelUi.Toggle toggle) {
        if (!on) {
            NearbyRadios.set(this, false);
            return;
        }
        boolean[] chosen = {false};
        MycelSheet sheet = new MycelSheet(this, "Nearby Bluetooth", "Cancel", null, null);
        sheet.note(NearbyRadios.disclosure());
        sheet.button("Turn on", MycelUi.PRIMARY, () -> {
            chosen[0] = true;
            NearbyRadios.set(this, true);
        });
        sheet.onClose(() -> {
            if (!chosen[0]) toggle.set(false, false);
        });
        sheet.show();
    }

    /** Chat info (SCREENS.md 5): the person or group, calls, people, this chat, security, then the risky action. */
    private void details() {
        if (chat == null) return;
        page = "details";
        JSONObject item = chat;
        String id = item.optString("id");
        boolean direct = item.optBoolean("direct");
        boolean admin = item.optBoolean("active") && "admin".equals(item.optString("myRole"));
        shell(bg, INFO, "Chat info");
        pageHeader("Chat info", () -> select(selected));
        LinearLayout body = scrollable(content);
        body.setPadding(dp(16), dp(8), dp(16), dp(32));
        View rule = headRule;
        scroll.setOnScrollChangeListener((v, x, y, ox, oy) -> rule.setVisibility(y > 0 ? View.VISIBLE : View.INVISIBLE));

        // 1. Header.
        LinearLayout top = column();
        top.setGravity(Gravity.CENTER_HORIZONTAL);
        String presence = MycelUi.directPresence(item, friends);
        top.addView(MycelUi.chatAvatar(this, item, 96, null, bg), dp(96), dp(96));
        TextView name = ink(item.optString("title"), MycelUi.Type.EMPTY_TITLE);
        name.setGravity(Gravity.CENTER);
        MycelUi.heading(name);
        LinearLayout.LayoutParams nameAt = new LinearLayout.LayoutParams(-2, -2);
        nameAt.topMargin = dp(16);
        top.addView(name, nameAt);
        TextView status = tone(chatSubtitle(item, presence), MycelUi.Type.META,
                direct && presence != null && !MycelUi.OFFLINE.equals(presence) ? MycelUi.presenceColor(this, presence) : muted);
        LinearLayout.LayoutParams statusAt = new LinearLayout.LayoutParams(-2, -2);
        statusAt.topMargin = dp(4);
        top.addView(status, statusAt);

        // 2. Quick actions.
        LinearLayout actions = MycelUi.row(this);
        actions.setGravity(Gravity.CENTER);
        boolean calls = !item.optBoolean("request") && canReply(item) && othersIn(item) > 0;
        if (calls) {
            actions.addView(labelled(MycelUi.ringButton(this, R.drawable.ic_phone_lg, "Audio call", () -> voiceCall(id)), "Audio"));
            actions.addView(labelled(MycelUi.ringButton(this, R.drawable.ic_video_lg, "Video call", () -> videoCall(id)), "Video"));
        }
        actions.addView(labelled(MycelUi.ringButton(this, R.drawable.ic_search_lg, "Search this chat",
                () -> askText("Search this chat", "", "Search", q -> search(id, q))), "Search"));
        LinearLayout.LayoutParams actionsAt = new LinearLayout.LayoutParams(-1, -2);
        actionsAt.topMargin = dp(20);
        top.addView(actions, actionsAt);
        body.addView(top, -1, -2);
        MycelUi.sectionGap(this, body);

        LinearLayout appearanceGroup = MycelUi.section(this, body, getString(R.string.chat_appearance));
        String choice = ChatAppearance.read(prefs, item);
        appearanceGroup.addView(MycelUi.listRow(this, R.drawable.ic_circle_half,
                getString(R.string.chat_color), getString(ChatAppearance.label(choice)), null,
                () -> new ChatColorSheet(this, choice, color -> {
                    ChatAppearance.save(prefs, item, color);
                    select(id);
                }).show()), -1, -2);
        MycelUi.sectionGap(this, body);

        // Appearance and search are local. Copied chats have no authority
        // to change membership or act on the other device's contacts.
        if (item.optBoolean("linkedCopy")) {
            body.addView(tone(getString(canSendText(item) ? R.string.linked_detail : R.string.linked_read),
                    MycelUi.Type.META, muted));
            updateBack();
            return;
        }

        // 3. People, for a group chat.
        if (!direct) {
            List<JSONObject> people = new ArrayList<>();
            for (JSONObject m : objects(item.optJSONArray("members")))
                if (!"keeper".equals(m.optString("role"))) people.add(m);
            people.sort((a, b) -> Boolean.compare(b.optBoolean("isMe"), a.optBoolean("isMe")));
            LinearLayout members = MycelUi.section(this, body, people.size() + " people");
            List<View> rows = new ArrayList<>();
            if (admin && !item.optBoolean("selfChat") && !item.optBoolean("request") && item.optBoolean("canInviteByCode"))
                rows.add(MycelUi.listRow(this, R.drawable.ic_qr, getString(R.string.group_codes),
                        null, null, () -> new GroupInvitations(this).open(id)));
            if (admin && item.optBoolean("canInviteByCode")) rows.add(MycelUi.listRow(this, R.drawable.ic_user_plus, "Add people", null, null, () -> chooseMembers(item)));
            for (int i = 0; i < people.size() && i < 5; i++) rows.add(memberRow(item, people.get(i), admin));
            if (people.size() > 5)
                rows.add(MycelUi.listRow(this, R.drawable.ic_users, "See all people", null, null, () -> members(item)));
            MycelUi.divide(this, members, rows);
            MycelUi.sectionGap(this, body);
        }

        // 4. This chat. Android has no shared media view yet, so there is no "Shared media and files" row.
        LinearLayout prefsGroup = MycelUi.section(this, body, "This chat");
        List<View> prefRows = new ArrayList<>();
        prefRows.add(MycelUi.listRow(this, R.drawable.ic_pin, "Pin to top", null,
                new MycelUi.Toggle(this, flag("pin", item), on -> toggle("pin", item)), null));
        if (!item.optBoolean("selfChat"))
            prefRows.add(MycelUi.listRow(this, R.drawable.ic_bell_off, "Mute notifications", null,
                    new MycelUi.Toggle(this, flag("mute", item), on -> toggle("mute", item)), null));
        prefRows.add(MycelUi.listRow(this, R.drawable.ic_archive, flag("archive", item) ? "Unarchive" : "Archive", null,
                new View(this), () -> {
                    boolean was = flag("archive", item);
                    toggle("archive", item);
                    toast(was ? "Chat unarchived" : "Chat archived");
                }));
        if (!direct && admin) {
            prefRows.add(MycelUi.listRow(this, R.drawable.ic_pencil, "Rename group chat", item.optString("title"), null,
                    () -> askText("Group chat name", item.optString("title"), "Save",
                            n -> command("rename_conversation", ignored -> refresh(true), "id", id, "title", n))));
            prefRows.add(MycelUi.listRow(this, R.drawable.ic_inbox, "Delivery device", null, null,
                    () -> new DeliverySettings(this).addToGroup(id, friends)));
        }
        MycelUi.divide(this, prefsGroup, prefRows);
        MycelUi.sectionGap(this, body);

        // 5. Security, for a one-to-one chat with someone you can reach.
        if (direct && !item.optBoolean("selfChat") && canReply(item)) {
            LinearLayout trust = MycelUi.section(this, body, "Security");
            List<View> rows = new ArrayList<>();
            LinearLayout safety = MycelUi.listRow(this, R.drawable.ic_shield_check, "Safety code", "Not checked", null,
                    () -> verifyFriend(item));
            rows.add(safety);
            JSONObject other = friendMember(item);
            if (other != null)
                command("contact_verification", state -> {
                    if (((JSONObject) state).optBoolean("verified")) {
                        for (int i = 0; i < safety.getChildCount(); i++)
                            if (safety.getChildAt(i) instanceof TextView && "Not checked".contentEquals(((TextView) safety.getChildAt(i)).getText()))
                                ((TextView) safety.getChildAt(i)).setText("Checked");
                    }
                }, "id", other.optString("id"));
            rows.add(MycelUi.listRow(this, R.drawable.ic_link, getString(R.string.direct_share), null, null,
                    () -> new DirectSharing(this, id).open()));
            MycelUi.divide(this, trust, rows);
            MycelUi.sectionGap(this, body);
        }

        // 6. Destructive, last.
        LinearLayout danger = MycelUi.section(this, body, null);
        List<View> dangerRows = new ArrayList<>();
        if (direct && !item.optBoolean("selfChat") && canReply(item)) {
            JSONObject other = friendMember(item);
            String first = firstName(other == null ? item.optString("title") : other.optString("name", item.optString("title")));
            LinearLayout r = MycelUi.listRow(this, 0, "Block " + first, null, new View(this), () -> {
                if (other != null) blockContact(other);
            });
            ((TextView) r.getChildAt(0)).setTextColor(tok(R.color.mycel_danger));
            dangerRows.add(r);
        }
        if (!direct && item.optBoolean("active") && !item.optBoolean("request")) {
            LinearLayout r = MycelUi.listRow(this, 0, "Leave group chat", null, new View(this), () ->
                    confirm("Leave this group chat?", "You will keep earlier messages on this device.", "Leave",
                            () -> command("remove_member", ignored -> select(null), "id", id, "member", profile.optString("id"))));
            ((TextView) r.getChildAt(0)).setTextColor(tok(R.color.mycel_danger));
            dangerRows.add(r);
        }
        if (!dangerRows.isEmpty()) MycelUi.divide(this, danger, dangerRows);
        else body.removeView(danger);
        updateBack();
    }

    /** A group member: name ("You" for you), "Admin" trailing, and for admins a menu to remove them. */
    private LinearLayout memberRow(JSONObject group, JSONObject m, boolean admin) {
        String id = m.optString("id"), name = m.optString("name");
        boolean me = m.optBoolean("isMe");
        JSONObject contact = byId(friends, id);
        String presence = contact == null ? null : MycelUi.presenceOf(contact);
        LinearLayout r = personRow(id, name, presence, "", muted);
        if (me) {
            // Initials stay yours; the label says "You".
            LinearLayout labels = (LinearLayout) r.getChildAt(1);
            ((TextView) labels.getChildAt(0)).setText("You");
            r.setContentDescription("You");
        }
        if ("admin".equals(m.optString("role"))) {
            TextView badge = tone("Admin", MycelUi.Type.PREVIEW, faint);
            r.addView(badge, -2, -2);
            r.setContentDescription((me ? "You" : name) + ", admin");
        }
        if (admin && !me && canReply(group)) {
            r.setOnClickListener(v -> {
                Map<String, Runnable> options = new LinkedHashMap<>();
                options.put("Remove from group chat", () -> confirm("Remove " + name + "?",
                        "They will no longer receive new messages in this group chat.", "Remove",
                        () -> change("remove_member", "id", group.optString("id"), "member", id)));
                menu(name, options);
            });
        } else {
            r.setClickable(false);
            r.setBackground(null);
        }
        return r;
    }

    private View labelled(View button, String label) {
        LinearLayout box = column();
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        box.addView(button, dp(44), dp(44));
        TextView t = tone(label, MycelUi.Type.META, muted);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
        at.topMargin = dp(4);
        box.addView(t, at);
        box.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        LinearLayout.LayoutParams boxAt = new LinearLayout.LayoutParams(dp(76), -2);
        box.setLayoutParams(boxAt);
        return box;
    }

    // ------------------------------------------------------------------ onboarding (black)

    /** No core, network discovery, or system permission prompts until a route is chosen. */
    private void firstConnection() {
        page = "connection";
        shell(Color.BLACK, FULL, getString(R.string.connection_title));
        toolbar.setVisibility(View.GONE);
        LinearLayout center = scrollable(content);
        scroll.setFillViewport(true);
        center.setPadding(dp(24), dp(32), dp(24), dp(28));
        center.setGravity(Gravity.CENTER);
        center.addView(MycelUi.lockup(this, 88, true), new LinearLayout.LayoutParams(-2, -2));
        TextView title = tone(getString(R.string.connection_title), MycelUi.Type.DISPLAY, Color.WHITE);
        title.setGravity(Gravity.CENTER);
        title.setMaxWidth(dp(348));
        MycelUi.heading(title);
        title.setPadding(0, dp(32), 0, dp(24));
        center.addView(title);
        connectionChoice(center, R.drawable.ic_globe, R.string.network_any, R.string.network_any_body, "internet");
        connectionChoice(center, R.drawable.ic_radio, R.string.network_local, R.string.network_local_body, "lan");
        TextView note = tone(getString(R.string.connection_note), MycelUi.Type.META, tok(R.color.mycel_on_black_2));
        note.setGravity(Gravity.CENTER);
        note.setMaxWidth(dp(340));
        note.setPadding(0, dp(12), 0, 0);
        center.addView(note);
    }

    private void connectionChoice(LinearLayout parent, int icon, int label, int body, String mode) {
        LinearLayout row = MycelUi.row(this);
        row.setPadding(dp(18), dp(18), dp(16), dp(18));
        row.setBackground(MycelUi.pressed(
                MycelUi.round(tok(R.color.mycel_on_black_fill), dp(18)),
                MycelUi.round(MycelUi.alpha(Color.WHITE, 0.22f), dp(18))));
        row.addView(MycelUi.glyph(this, icon, 24, Color.WHITE), dp(24), dp(24));
        LinearLayout words = column();
        words.setPadding(dp(14), 0, dp(12), 0);
        words.addView(tone(getString(label), MycelUi.Type.NAME, Color.WHITE));
        TextView detail = tone(getString(body), MycelUi.Type.PREVIEW, tok(R.color.mycel_on_black_2));
        detail.setPadding(0, dp(4), 0, 0);
        words.addView(detail);
        row.addView(words, weight());
        row.addView(MycelUi.glyph(this, R.drawable.ic_chevron_right, 16, Color.WHITE), dp(16), dp(16));
        row.setContentDescription(getString(label) + ". " + getString(body));
        row.setOnClickListener(v -> startProfile(mode));
        MycelUi.focusable(row);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.bottomMargin = dp(12);
        parent.addView(row, at);
    }

    private boolean needsOnboarding() {
        return prefs != null
                && !prefs.getBoolean("onboarded", false)
                && chats.length() == 0
                && friends.length() == 0;
    }

    /**
     * Onboarding on true black (SCREENS.md 1): the bare-mark lockup at 96, the headline and body,
     * an empty name field with its helper, and Continue. The field waits for a tap.
     */
    private void onboarding() {
        page = "onboarding";
        shell(Color.BLACK);
        toolbar.setVisibility(View.GONE);
        lightBars(false);
        int onBlack2 = tok(R.color.mycel_on_black_2);
        LinearLayout center = column();
        center.setGravity(Gravity.CENTER_HORIZONTAL);
        center.setPadding(dp(24), 0, dp(24), dp(24));
        // Hold focus on the column so the keyboard opens only when the field is tapped.
        center.setFocusableInTouchMode(true);
        center.setDescendantFocusability(ViewGroup.FOCUS_BEFORE_DESCENDANTS);
        ScrollView scroller = new ScrollView(this);
        scroller.setFillViewport(true);
        scroller.addView(center);
        content.addView(scroller, new LinearLayout.LayoutParams(-1, 0, 1));
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        center.addView(MycelUi.lockup(this, 96, true), new LinearLayout.LayoutParams(-2, -2));
        TextView headline = tone(getString(R.string.intro_title), MycelUi.Type.DISPLAY, Color.WHITE);
        headline.setGravity(Gravity.CENTER);
        MycelUi.heading(headline);
        headline.setMaxWidth(dp(340));
        LinearLayout.LayoutParams headAt = new LinearLayout.LayoutParams(-2, -2);
        headAt.topMargin = dp(32);
        center.addView(headline, headAt);
        TextView line = tone(getString(R.string.onboarding_intro),
                MycelUi.Type.BODY, onBlack2);
        line.setGravity(Gravity.CENTER);
        line.setMaxWidth(dp(320));
        LinearLayout.LayoutParams lineAt = new LinearLayout.LayoutParams(-2, -2);
        lineAt.topMargin = dp(12);
        center.addView(line, lineAt);
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        EditText name = new EditText(this);
        name.setSingleLine(true);
        name.setMinimumHeight(dp(44));
        name.setHint(getString(R.string.intro_name));
        name.setHintTextColor(onBlack2);
        name.setTextColor(Color.WHITE);
        MycelUi.type(name, MycelUi.Type.BODY);
        name.setBackground(MycelUi.round(tok(R.color.mycel_on_black_fill), dp(22)));
        name.setPadding(dp(20), 0, dp(20), 0);
        name.setContentDescription(getString(R.string.intro_name));
        name.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
        center.addView(name, new LinearLayout.LayoutParams(-1, -2));
        TextView helper = tone(getString(R.string.intro_hint), MycelUi.Type.META, onBlack2);
        LinearLayout.LayoutParams helperAt = new LinearLayout.LayoutParams(-1, -2);
        helperAt.topMargin = dp(8);
        helper.setPadding(dp(4), 0, dp(4), 0);
        center.addView(helper, helperAt);
        String current = profile == null ? "" : profile.optString("name");
        android.widget.Button go = MycelUi.button(this, getString(R.string.intro_continue), MycelUi.PRIMARY, null);
        go.setOnClickListener(v -> {
            String value = name.getText().toString().trim();
            Runnable done = () -> {
                getSystemService(android.view.inputmethod.InputMethodManager.class).hideSoftInputFromWindow(name.getWindowToken(), 0);
                welcome(1);
            };
            if (value.isEmpty()) {
                // The helper line carries the error, so it reads in place rather than in a popup.
                helper.setText(getString(R.string.intro_prompt));
                // On black, error text uses the dark theme's danger in both themes:
                // the light one is too dark to read on black (SCREENS.md §1).
                android.content.res.Configuration night = new android.content.res.Configuration(getResources().getConfiguration());
                night.uiMode = (night.uiMode & ~android.content.res.Configuration.UI_MODE_NIGHT_MASK)
                        | android.content.res.Configuration.UI_MODE_NIGHT_YES;
                helper.setTextColor(MycelUi.color(createConfigurationContext(night), R.color.mycel_danger));
                helper.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
                return;
            }
            if (value.equals(current)) done.run();
            else submit(() -> (JSONObject) Core.run("set_name", Core.args("name", value)), saved -> { profile = saved; done.run(); });
        });
        name.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence t, int a, int b, int c) {}

            public void afterTextChanged(Editable t) {}

            public void onTextChanged(CharSequence t, int a, int b, int c) {
                helper.setText(getString(R.string.intro_hint));
                helper.setTextColor(onBlack2);
            }
        });
        name.setOnEditorActionListener((v, action, e) -> {
            go.performClick();
            return true;
        });
        LinearLayout.LayoutParams goAt = new LinearLayout.LayoutParams(-1, dp(44));
        goAt.topMargin = dp(16);
        center.addView(go, goAt);
        Button restore = MycelUi.button(this, getString(R.string.intro_restore), MycelUi.QUIET, () ->
                startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                        .addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), 56));
        restore.setTextColor(Color.WHITE);
        center.addView(restore);
        center.requestFocus();
        updateBack();
    }

    private void welcome(int step) {
        if (step == 2 && !NearbyRadios.supported(this)) { welcome(3); return; }
        if (step == 4 || (step == 3 && (Build.VERSION.SDK_INT < 33 || systemAlerts()))) {
            prefs.edit().putBoolean("onboarded", true).apply();
            page = null;
            lightBars(!MycelUi.night(this));
            refresh(true);
            return;
        }
        prefs.edit().putInt("welcomeStep", step).apply();
        page = "onboarding";
        shell(Color.BLACK);
        toolbar.setVisibility(View.GONE);
        lightBars(false);
        LinearLayout center = column();
        center.setGravity(Gravity.CENTER_HORIZONTAL);
        center.setPadding(dp(24), dp(24), dp(24), dp(24));
        ScrollView scroller = new ScrollView(this);
        scroller.setFillViewport(true);
        scroller.addView(center);
        content.addView(scroller, new LinearLayout.LayoutParams(-1, 0, 1));
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        if (step == 1) center.addView(MycelUi.avatar(this, profile.optString("id"), profile.optString("name"),
                Avatars.photoOf(profile), 96, null, Color.BLACK), dp(96), dp(96));
        else center.addView(MycelUi.glyph(this, step == 2 ? R.drawable.ic_radio : R.drawable.ic_bell, 56, Color.WHITE));
        TextView title = tone(step == 1 ? getString(R.string.intro_photo) : step == 2 ? getString(R.string.intro_nearby) : getString(R.string.intro_notifications),
                MycelUi.Type.DISPLAY, Color.WHITE);
        title.setGravity(Gravity.CENTER);
        title.setPadding(0, dp(28), 0, dp(12));
        MycelUi.heading(title);
        center.addView(title);
        String text = step == 1 ? getString(R.string.intro_visibility)
                : step == 2 ? getString(R.string.intro_bluetooth)
                        + (Build.VERSION.SDK_INT < 31 ? " " + getString(R.string.intro_permission) : "")
                : getString(R.string.intro_privacy);
        TextView explanation = tone(text, MycelUi.Type.BODY, tok(R.color.mycel_on_black_2));
        explanation.setGravity(Gravity.CENTER);
        center.addView(explanation);
        center.addView(new View(this), new LinearLayout.LayoutParams(1, 0, 1));
        if (step == 1 && Avatars.photoOf(profile) == null) {
            center.addView(MycelUi.button(this, getString(R.string.intro_choose), MycelUi.PRIMARY, this::pickAvatar), -1, dp(48));
            Button camera = MycelUi.button(this, getString(R.string.intro_camera), MycelUi.QUIET, () -> takePhoto(true));
            camera.setTextColor(Color.WHITE);
            center.addView(camera, -1, dp(48));
            Button skip = MycelUi.button(this, getString(R.string.intro_skip), MycelUi.QUIET, () -> welcome(2));
            skip.setTextColor(Color.WHITE);
            center.addView(skip, -1, dp(48));
        } else center.addView(MycelUi.button(this, getString(R.string.intro_continue), MycelUi.PRIMARY, () -> {
            if (step == 1) welcome(2);
            else if (step == 2) {
                NearbyRadios.set(this, true);
                if (NearbyRadios.enabled(this)) welcome(3);
            } else requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS}, 76);
        }), -1, dp(48));
        if (step == 2 || step == 3) {
            Button defer = MycelUi.button(this, getString(R.string.not_now), MycelUi.QUIET, () -> welcome(step + 1));
            defer.setTextColor(Color.WHITE);
            center.addView(defer, -1, dp(48));
        }
        updateBack();
    }

    private void lightBars(boolean light) {
        androidx.core.view.WindowInsetsControllerCompat c =
                new androidx.core.view.WindowInsetsControllerCompat(getWindow(), getWindow().getDecorView());
        c.setAppearanceLightStatusBars(light);
        c.setAppearanceLightNavigationBars(light);
    }

    // ------------------------------------------------------------------ back

    private android.window.OnBackInvokedCallback backCallback;

    /** Whether back stays inside the app, and where it goes. */
    private boolean goBack() {
        if (recording) {
            cancelVoiceInput();
            return true;
        }
        if (editingId != null) {
            stopEditing();
            return true;
        }
        if ("details".equals(page) && selected != null) {
            select(selected);
            return true;
        }
        if ("settings".equals(page)) {
            closeSettings();
            return true;
        }
        if (selected != null && historyAnchor != null) {
            showWindow(null, 30, 30, null);
            return true;
        }
        if (selected != null) {
            select(null);
            return true;
        }
        if (archivedView || requestsView) {
            archivedView = requestsView = false;
            renderInbox();
            return true;
        }
        return false;
    }

    private boolean canGoBack() {
        return recording || editingId != null || "details".equals(page) || "settings".equals(page)
                || selected != null || archivedView || requestsView;
    }

    /** Predictive back (Android 13+): register only while there is somewhere to go back to. */
    private void updateBack() {
        if (android.os.Build.VERSION.SDK_INT < 33) return;
        boolean want = canGoBack();
        if (want && backCallback == null) {
            backCallback = () -> {
                if (!goBack()) finish();
                updateBack();
            };
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback);
        } else if (!want && backCallback != null) {
            getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(backCallback);
            backCallback = null;
        }
    }

    static List<JSONObject> objects(JSONArray array) {
        List<JSONObject> items = new ArrayList<>();
        for (int i = 0; array != null && i < array.length(); i++)
            if (array.optJSONObject(i) != null) items.add(array.optJSONObject(i));
        return items;
    }

    private static boolean contains(JSONArray array, String value) {
        if (value == null) return false;
        for (int i = 0; array != null && i < array.length(); i++)
            if (value.equals(array.optString(i))) return true;
        return false;
    }

    private static JSONObject byId(JSONArray items, String id) {
        for (JSONObject item : objects(items)) if (id.equals(item.optString("id"))) return item;
        return null;
    }

    void command(String name, Consumer<Object> done, Object... fields) {
        submit(() -> Core.run(name, Core.args(fields)), done);
    }

    private void change(String name, Object... fields) {
        command(name, ignored -> refresh(false), fields);
    }

    void toast(String message) {
        MycelUi.toast(this, message, null, null, selected != null && composer != null ? dp(72) : 0);
    }

    void menu(String title, Map<String, Runnable> options) {
        MycelSheet sheet = new MycelSheet(this, title, getString(R.string.share_cancel), null, null);
        for (Map.Entry<String, Runnable> e : options.entrySet()) {
            String label = e.getKey();
            boolean danger = label.startsWith("Delete") || label.startsWith("Block") || label.startsWith("Leave") || label.startsWith("Remove");
            sheet.action(0, label, danger, e.getValue());
        }
        sheet.show();
    }

    /** A confirming sheet repeats the action as its one button. */
    void confirm(String title, String detail, String action, Runnable run) {
        MycelSheet sheet = new MycelSheet(this, title, getString(R.string.share_cancel), null, null);
        if (detail != null && !detail.isEmpty()) sheet.note(detail);
        boolean danger = action.matches("(?i)(delete|block|leave|remove|disable|unlink|decline|restore).*");
        sheet.button(action, danger ? MycelUi.DESTRUCTIVE : MycelUi.PRIMARY, run);
        sheet.show();
    }

    void askText(String title, String initial, String action, Consumer<String> accept) {
        ask(title, initial, action, accept, false);
    }

    void askCode(String title, String initial, String action, Consumer<String> accept) {
        ask(title, initial, action, accept, true);
    }

    private void ask(
            String title, String initial, String action, Consumer<String> accept, boolean code) {
        EditText text = new EditText(this);
        text.setMaxLines(4);
        MycelUi.type(text, code ? MycelUi.Type.CODE : MycelUi.Type.BODY);
        text.setTextColor(ink);
        text.setHintTextColor(faint);
        text.setBackground(MycelUi.round(tok(R.color.mycel_surface_3), MycelUi.dimen(this, R.dimen.mycel_r_field)));
        text.setPadding(dp(16), dp(11), dp(16), dp(11));
        if (code) {
            text.setSingleLine(true);
            text.setInputType(
                    android.text.InputType.TYPE_CLASS_TEXT
                            | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                            | android.text.InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD);
        }
        text.setText(initial);
        text.setSelection(text.length());
        MycelSheet[] sheet = new MycelSheet[1];
        sheet[0] = new MycelSheet(this, title, getString(R.string.share_cancel), action, () -> {
            String value = text.getText().toString().trim();
            if (value.isEmpty()) {
                text.setError(getString(R.string.input_required));
                return;
            }
            sheet[0].dismiss();
            accept.accept(value);
        });
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.setMargins(dp(16), dp(4), dp(16), dp(8));
        sheet[0].body.addView(text, at);
        sheet[0].show();
        text.requestFocus();
        sheet[0].dialog().getWindow().setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE | android.view.WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
    }

    private String saved(String kind, String id) {
        return prefs.getString(kind + "/" + id, "");
    }

    private void saveText(String kind, String id, String value) {
        android.content.SharedPreferences.Editor e = prefs.edit();
        if (value == null || value.isEmpty()) e.remove(kind + "/" + id);
        else e.putString(kind + "/" + id, value);
        if (kind.equals("draft")) e.commit();
        else e.apply();
    }

    private boolean flag(String key, JSONObject item) {
        return prefs.getBoolean(
                key + "/" + item.optString("threadKey", item.optString("id")), false);
    }

    private void toggle(String key, JSONObject item) {
        prefs.edit()
                .putBoolean(
                        key + "/" + item.optString("threadKey", item.optString("id")),
                        !flag(key, item))
                .apply();
        if ("mute".equals(key) && flag(key, item))
            MessageAlerts.withdraw(this, item.optString("threadKey", item.optString("id")), null);
        if (selected == null && (inboxRows != null || listSlot != null)) drawRows();
        else if (key.equals("archive")) select(null);
    }

    private void chatPreferences(JSONObject item) {
        Map<String, Runnable> options = new LinkedHashMap<>();
        options.put(flag("pin", item) ? "Unpin" : "Pin to top", () -> toggle("pin", item));
        if (!item.optBoolean("selfChat"))
            options.put(
                    flag("mute", item) ? "Unmute notifications" : "Mute notifications",
                    () -> toggle("mute", item));
        options.put(flag("archive", item) ? "Unarchive" : "Archive", () -> toggle("archive", item));
        menu(item.optString("title"), options);
    }

    private void chooseMembers(JSONObject group) {
        List<JSONObject> candidates = new ArrayList<>();
        for (JSONObject person : objects(friends))
            if (!person.optBoolean("awaitingKeys")
                    && (group == null
                            || byId(group.optJSONArray("members"), person.optString("id")) == null))
                candidates.add(person);
        if (candidates.isEmpty()) {
            toast("Add someone by their code first");
            return;
        }
        String[] labels = new String[candidates.size()];
        boolean[] picked = new boolean[labels.length];
        for (int i = 0; i < labels.length; i++) labels[i] = candidates.get(i).optString("name");
        AlertDialog dlg =
                new AlertDialog.Builder(this)
                        .setTitle("Choose people")
                        .setMultiChoiceItems(labels, picked, (d, i, on) -> picked[i] = on)
                        .setPositiveButton(group == null ? "Next" : "Add", null)
                        .setNegativeButton("Cancel", null)
                        .create();
        dlg.setOnShowListener(
                ignored ->
                        dlg.getButton(AlertDialog.BUTTON_POSITIVE)
                                .setOnClickListener(
                                        v -> {
                                            JSONArray ids = new JSONArray();
                                            for (int i = 0; i < picked.length; i++)
                                                if (picked[i])
                                                    ids.put(candidates.get(i).optString("id"));
                                            if (ids.length() == 0) {
                                                toast("Choose at least one person");
                                                return;
                                            }
                                            dlg.dismiss();
                                            if (group == null)
                                                askText(
                                                        "Group chat name",
                                                        "",
                                                        "Create",
                                                        n ->
                                                                command(
                                                                        "create_conversation",
                                                                        x ->
                                                                                select(
                                                                                        ((JSONObject)
                                                                                                        x)
                                                                                                .optString(
                                                                                                        "id")),
                                                                        "title",
                                                                        n,
                                                                        "members",
                                                                        ids));
                                            else
                                                change(
                                                        "add_members",
                                                        "id",
                                                        group.optString("id"),
                                                        "members",
                                                        ids);
                                        }));
        dlg.show();
    }

    private void members(JSONObject group) {
        List<JSONObject> members = objects(group.optJSONArray("members"));
        String[] labels = new String[members.size()];
        for (int i = 0; i < labels.length; i++) {
            JSONObject m = members.get(i);
            labels[i] =
                    (m.optBoolean("isMe") ? "You" : m.optString("name"))
                            + ("admin".equals(m.optString("role")) ? " · Admin" : "");
        }
        new AlertDialog.Builder(this)
                .setTitle(members.size() + " people")
                .setItems(
                        labels,
                        (d, i) -> {
                            JSONObject m = members.get(i);
                            if (!canReply(group) || m.optBoolean("isMe")) return;
                            String id = group.optString("id"),
                                    peer = m.optString("id"),
                                    name = m.optString("name");
                            Map<String, Runnable> options = new LinkedHashMap<>();
                            options.put(
                                    "Mention in chat",
                                    () ->
                                            command(
                                                    "mention_text",
                                                    token -> {
                                                        if (!id.equals(selected)
                                                                || composer == null) return;
                                                        Editable draft = composer.getText();
                                                        int a = composer.getSelectionStart(),
                                                                b = composer.getSelectionEnd();
                                                        int start =
                                                                a < 0 || b < 0
                                                                        ? draft.length()
                                                                        : Math.min(a, b);
                                                        int end =
                                                                a < 0 || b < 0
                                                                        ? draft.length()
                                                                        : Math.max(a, b);
                                                        String mention =
                                                                (start > 0
                                                                                        && !Character
                                                                                                .isWhitespace(
                                                                                                        draft
                                                                                                                .charAt(
                                                                                                                        start
                                                                                                                                - 1))
                                                                                ? " "
                                                                                : "")
                                                                        + token
                                                                        + " ";
                                                        draft.replace(start, end, mention);
                                                        composer.setSelection(
                                                                start + mention.length());
                                                        composer.requestFocus();
                                                    },
                                                    "id",
                                                    id,
                                                    "member",
                                                    peer));
                            if ("admin".equals(group.optString("myRole")))
                                options.put(
                                        "Remove from group chat",
                                        () ->
                                                confirm(
                                                        "Remove " + name + "?",
                                                        "They will no longer receive new messages in"
                                                                + " this group chat.",
                                                        "Remove",
                                                        () ->
                                                                change(
                                                                        "remove_member",
                                                                        "id",
                                                                        id,
                                                                        "member",
                                                                        peer)));
                            menu(name, options);
                        })
                .setNegativeButton("Close", null)
                .show();
    }

    private void blockRequest(String id) {
        confirm(
                "Block this sender?",
                "Their message request will be declined.",
                "Block",
                () -> command("decline_request", ignored -> select(null), "id", id, "block", true));
    }

    private void search(String id, String query) {
        command(
                "search_messages",
                result -> {
                    if (!id.equals(selected)) return;
                    List<JSONObject> hits = objects((JSONArray) result);
                    if (hits.isEmpty()) {
                        toast("No matching messages");
                        return;
                    }
                    String[] labels = new String[hits.size()];
                    for (int i = 0; i < labels.length; i++)
                        labels[i] =
                                hits.get(i).optString("authorName")
                                        + " · "
                                        + messageText(hits.get(i));
                    new AlertDialog.Builder(this)
                            .setTitle("Search results")
                            .setItems(
                                    labels,
                                    (d, i) -> {
                                        String message = hits.get(i).optString("id");
                                        showWindow(message, 30, 30, message);
                                    })
                            .setNegativeButton("Close", null)
                            .show();
                },
                "id",
                id,
                "query",
                query,
                "limit",
                100);
    }

    private void showWindow(String anchor, int before, int after, String focus) {
        historyAnchor = anchor;
        historyBefore = before;
        historyAfter = after;
        focusMessage = focus;
        scrollToNewest = anchor == null;
        refresh(false);
    }

    private void messageInfo(JSONObject message) {
        command(
                "message_delivery_details",
                result -> {
                    List<Map<String, String>> rows = new ArrayList<>();
                    for (JSONObject person :
                            objects(((JSONObject) result).optJSONArray("recipients"))) {
                        Map<String, String> row = new HashMap<>();
                        row.put("name", person.optString("name"));
                        String status = person.optString("delivery");
                        row.put("status", "local".equals(status) ? getString(R.string.delivery_queued) : delivery(status));
                        rows.add(row);
                    }
                    AlertDialog.Builder dialog =
                            new AlertDialog.Builder(this)
                                    .setTitle("Message info")
                                    .setPositiveButton("Close", null);
                    if (rows.isEmpty()) dialog.setMessage("No recipient receipts yet");
                    else {
                        ListView list = new ListView(this);
                        list.setAdapter(
                                new SimpleAdapter(
                                        this,
                                        rows,
                                        android.R.layout.simple_list_item_2,
                                        new String[] {"name", "status"},
                                        new int[] {android.R.id.text1, android.R.id.text2}));
                        dialog.setView(list);
                    }
                    dialog.show();
                },
                "id",
                message.optString("conversation", selected),
                "message",
                message.optString("id"));
    }

    private void messageActions(JSONObject msg) {
        String id = selected, mid = msg.optString("id");
        Map<String, Runnable> options = new LinkedHashMap<>();
        if (msg.optBoolean("linkedCopy") || chat.optBoolean("linkedCopy")) {
            if (!msg.optBoolean("deleted") && !msg.optString("body").isEmpty()) {
                options.put(getString(R.string.linked_copy), () ->
                        getSystemService(ClipboardManager.class).setPrimaryClip(
                                ClipData.newPlainText("Message", msg.optString("body"))));
                menu("Message actions", options);
            }
            return;
        }
        if (msg.optBoolean("isMine") && !chat.optBoolean("selfChat")) options.put("Message info", () -> messageInfo(msg));
        if (!msg.optBoolean("deleted")) {
            if (canReply(chat)) {
                options.put(
                        "Reply",
                        () -> {
                            saveText("reply", id, mid);
                            updateReplyBar();
                            if (composer != null) composer.requestFocus();
                        });
                options.put(
                        "React",
                        () ->
                                reactionSheet(msg, reactions));
                if (msg.optBoolean("isMine"))
                    options.put(
                            "Edit",
                            () ->
                                    askText(
                                            "Edit message",
                                            msg.optString("body"),
                                            "Save",
                                            body ->
                                                    change(
                                                            "edit_message",
                                                            "id",
                                                            id,
                                                            "message",
                                                            mid,
                                                            "body",
                                                            body)));
            }
            if (!isShareCode(msg)) options.put("Forward", () -> forward(msg));
            if (!msg.optString("body").isEmpty())
                options.put(
                        "Copy text",
                        () ->
                                getSystemService(ClipboardManager.class)
                                        .setPrimaryClip(
                                                ClipData.newPlainText(
                                                        "Message", msg.optString("body"))));
            if (canReply(chat) && msg.optBoolean("isMine") && !chat.optBoolean("selfChat"))
                options.put(
                        "Delete for everyone",
                        () ->
                                confirm(
                                        "Delete for everyone?",
                                        "This removes the message from the chat.",
                                        "Delete",
                                        () -> change("delete_message", "id", id, "message", mid)));
        }
        options.put(
                "Delete for me",
                () ->
                        confirm(
                                "Delete for me?",
                                "This hides the message on this device.",
                                "Delete",
                                () ->
                                        command(
                                                "delete_message_local",
                                                ignored -> {
                                                    refresh(false);
                                                    MycelUi.toast(this, "Message hidden on this device", "Undo",
                                                            () -> change("restore_message_local", "id", id, "message", mid),
                                                            composer != null ? dp(72) : 0);
                                                },
                                                "id",
                                                id,
                                                "message",
                                                mid)));
        menu("Message actions", options);
    }

    /** Reactions: one row of emoji, 44 each. */
    private void reactionSheet(JSONObject msg, String[] reactions) {
        MycelSheet sheet = new MycelSheet(this, "React", "Cancel", null, null);
        LinearLayout line = MycelUi.row(this);
        line.setGravity(Gravity.CENTER);
        line.setPadding(dp(12), dp(4), dp(12), dp(12));
        for (String emoji : reactions) {
            TextView e = new TextView(this);
            e.setText(emoji);
            e.setTextSize(26);
            e.setGravity(Gravity.CENTER);
            e.setBackground(MycelUi.pressable(this, Color.TRANSPARENT, dp(24)));
            e.setContentDescription("React with " + emoji);
            e.setOnClickListener(v -> {
                sheet.dismiss();
                react(msg, emoji);
            });
            line.addView(e, new LinearLayout.LayoutParams(0, dp(52), 1));
        }
        sheet.body.addView(line, -1, -2);
        sheet.show();
    }

    private void react(JSONObject msg, String emoji) {
        change("toggle_reaction", "id", selected, "message", msg.optString("id"), "emoji", emoji);
    }

    private void forward(JSONObject msg) {
        List<JSONObject> to = new ArrayList<>();
        for (JSONObject c : objects(chats)) if (canReply(c)) to.add(c);
        if (to.isEmpty()) {
            toast("No active chats");
            return;
        }
        String[] labels = new String[to.size()];
        for (int i = 0; i < labels.length; i++) labels[i] = to.get(i).optString("title");
        new AlertDialog.Builder(this)
                .setTitle("Forward to")
                .setItems(
                        labels,
                        (d, i) ->
                                confirm(
                                        "Forward to " + labels[i] + "?",
                                        messageText(msg),
                                        "Forward",
                                        () -> {
                                            String dest = to.get(i).optString("id");
                                            submit(
                                                    () -> {
                                                        JSONArray paths = new JSONArray();
                                                        for (JSONObject f :
                                                                objects(
                                                                        msg.optJSONArray(
                                                                                "attachments")))
                                                            paths.put(
                                                                    f.isNull("localPath")
                                                                            ? Core.run(
                                                                                    "fetch_attachment",
                                                                                    Core.args(
                                                                                            "blob",
                                                                                            f
                                                                                                    .optString(
                                                                                                            "blob")))
                                                                            : f.optString(
                                                                                    "localPath"));
                                                        return Core.run(
                                                                "send_message",
                                                                Core.args(
                                                                        "id",
                                                                        dest,
                                                                        "body",
                                                                        msg.optString("body"),
                                                                        "attachments",
                                                                        paths));
                                                    },
                                                    ignored -> {
                                                        toast("Forwarded");
                                                        refresh(false);
                                                    });
                                        }))
                .setNegativeButton("Cancel", null)
                .show();
    }

    private Uri attachment(String id) {
        String value = saved("attachment", id);
        return value.isEmpty() ? null : Uri.parse(value);
    }

    private void setAttachment(String id, Uri uri) {
        Uri old = attachment(id);
        saveText("attachment", id, uri == null ? "" : uri.toString());
        if (old != null && !old.equals(uri) && "file".equals(old.getScheme())) {
            File f = new File(old.getPath());
            File dir = new File(getFilesDir(), "media-drafts");
            if (dir.equals(f.getParentFile())) f.delete();
        }
        if (old != null
                && !old.equals(uri)
                && "content".equals(old.getScheme())
                && !prefs.getAll().containsValue(old.toString())) {
            try {
                getContentResolver()
                        .releasePersistableUriPermission(
                                old, Intent.FLAG_GRANT_READ_URI_PERMISSION);
            } catch (SecurityException ignored) {
            }
        }
        updateReplyBar();
    }

    private void updateReplyBar() {
        if (quoteSlot == null || selected == null) return;
        quoteSlot.removeAllViews();
        if (chat != null && chat.optBoolean("linkedCopy")) return;
        String reply = saved("reply", selected);
        Uri file = attachment(selected);
        if (editingId != null) {
            JSONObject m = byId(messages, editingId);
            quoteSlot.addView(fieldQuote(R.drawable.ic_pencil, "Editing message", m == null ? "" : messageText(m), this::stopEditing));
        } else if (!reply.isEmpty()) {
            JSONObject quote = byId(messages, reply);
            String who = quote == null ? "a message" : quote.optBoolean("isMine") ? "yourself" : firstName(quote.optString("authorName"));
            quoteSlot.addView(
                    fieldQuote(0, "Replying to " + who, quote == null ? "" : messageText(quote), () -> {
                        saveText("reply", selected, "");
                        updateReplyBar();
                    }));
        }
        if (file != null)
            quoteSlot.addView(
                    fieldQuote(R.drawable.ic_paperclip, "Attachment", fileLabel(file), () -> {
                        setAttachment(selected, null);
                        updateTrailing();
                    }));
        boolean quoted = quoteSlot.getChildCount() > 0;
        if (composer != null)
            composer.setPadding(dp(quoted ? 12 : 16), dp(quoted ? 5 : 9), dp(quoted ? 12 : 16), dp(9));
        updateTrailing();
    }

    static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] chunk = new byte[65536];
        int n;
        while ((n = in.read(chunk)) != -1) out.write(chunk, 0, n);
    }

    private void prepareMedia(String id, Uri uri, String mime, File original) {
        submit(
                () -> {
                    try {
                        return PrivateMedia.prepare(
                                this, uri, mime, new File(getFilesDir(), "media-drafts"));
                    } catch (Exception e) {
                        throw new IOException(
                                "Couldn’t prepare a metadata-free copy. Choose Original file to"
                                        + " share without conversion.",
                                e);
                    } finally {
                        if (original != null) original.delete();
                    }
                },
                file -> {
                    setAttachment(id, Uri.fromFile(file));
                    toast("Sharing copy ready");
                });
    }

    private void attachmentMenu() {
        Map<String, Runnable> options = new LinkedHashMap<>();
        options.put(
                "Photo or video · remove metadata",
                () -> {
                    privateMedia = true;
                    pickingFor = selected;
                    Intent i =
                            new Intent(Intent.ACTION_OPEN_DOCUMENT)
                                    .setType("*/*")
                                    .addCategory(Intent.CATEGORY_OPENABLE)
                                    .putExtra(
                                            Intent.EXTRA_MIME_TYPES,
                                            new String[] {"image/*", "video/*"});
                    startActivityForResult(i, 41);
                });
        options.put("Camera", this::takePhoto);
        options.put(getString(R.string.media_record), this::startRecording);
        options.put("Original file · keep metadata", this::pickFile);
        menu("Attach", options);
    }

    private void fileActions(JSONObject file) {
        String mime = file.optString("mime", "application/octet-stream"),
                path = file.optString("localPath");
        Map<String, Runnable> options = new LinkedHashMap<>();
        if (mime.startsWith("audio/"))
            options.put("Play", () -> playAudio(path, file.optString("name")));
        options.put("Open", () -> shareAttachment(file, true));
        options.put("Share", () -> shareAttachment(file, false));
        options.put(
                "Save a copy",
                () -> {
                    exportPath = path;
                    startActivityForResult(
                            new Intent(Intent.ACTION_CREATE_DOCUMENT)
                                    .addCategory(Intent.CATEGORY_OPENABLE)
                                    .setType(mime)
                                    .putExtra(Intent.EXTRA_TITLE, file.optString("name")),
                            42);
                });
        menu(file.optString("name"), options);
    }

    private android.media.MediaRecorder recorder;
    private android.media.MediaPlayer player;
    private File capture;
    private Runnable permittedAction;

    private void permission(String name, Runnable action) {
        if (checkSelfPermission(name) == android.content.pm.PackageManager.PERMISSION_GRANTED)
            action.run();
        else {
            permittedAction = action;
            requestPermissions(new String[] {name}, 73);
        }
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(request, permissions, results);
        if (request == 76) { welcome(4); return; }
        if (request == NearbyRadios.PERMISSION_REQUEST) {
            NearbyRadios.permissionResult(this);
            if ("onboarding".equals(page)) welcome(3);
            if ("settings".equals(page)) settings();
            return;
        }
        if (request != 73) return;
        Runnable action = permittedAction;
        permittedAction = null;
        if (results.length > 0
                && results[0] == android.content.pm.PackageManager.PERMISSION_GRANTED
                && action != null) action.run();
        else if (permissions.length > 0 && "android.permission.POST_NOTIFICATIONS".equals(permissions[0])) {
            // The toggle settles off and the row explains where alerts are turned on.
            if (alertsState != null) alertsState.run();
        } else toast("Permission wasn’t granted. You can still send text and files.");
    }

    private File mediaDraft(String suffix) throws IOException {
        File dir = new File(getFilesDir(), "media-drafts");
        if (!dir.isDirectory() && !dir.mkdirs())
            throw new IOException("Couldn’t prepare the attachment");
        return File.createTempFile("Mycel-", suffix, dir);
    }

    private void takePhoto() { takePhoto(false); }

    private void takePhoto(boolean avatar) {
        String id = selected;
        permission(
                android.Manifest.permission.CAMERA,
                () -> {
                    try {
                        capture = mediaDraft(".jpg");
                        pickingFor = id;
                        Uri out =
                                androidx.core.content.FileProvider.getUriForFile(
                                        this, getPackageName() + ".camera", capture);
                        Intent shot =
                                new Intent(android.provider.MediaStore.ACTION_IMAGE_CAPTURE)
                                        .putExtra(android.provider.MediaStore.EXTRA_OUTPUT, out);
                        shot.addFlags(
                                Intent.FLAG_GRANT_READ_URI_PERMISSION
                                        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                        shot.setClipData(ClipData.newRawUri("Mycel photo", out));
                        startActivityForResult(shot, avatar ? 63 : 43);
                    } catch (Exception e) {
                        if (capture != null) capture.delete();
                        capture = null;
                        toast("Camera unavailable");
                    }
                });
    }

    private void playAudio(String path, String name) {
        stopPlayer();
        android.media.MediaPlayer p = new android.media.MediaPlayer();
        player = p;
        AlertDialog dialog =
                new AlertDialog.Builder(this)
                        .setTitle(name)
                        .setMessage("Playing voice note")
                        .setPositiveButton("Close", null)
                        .create();
        dialog.setOnDismissListener(d -> stopPlayer());
        try {
            p.setDataSource(path);
            p.setOnPreparedListener(
                    x -> {
                        if (player == x) x.start();
                    });
            p.setOnCompletionListener(x -> dialog.dismiss());
            p.setOnErrorListener(
                    (x, w, e) -> {
                        dialog.dismiss();
                        toast("Couldn’t play this file");
                        return true;
                    });
            dialog.show();
            p.prepareAsync();
        } catch (Exception e) {
            stopPlayer();
            toast("Couldn’t play this file");
        }
    }

    private void stopPlayer() {
        if (player != null) {
            player.release();
            player = null;
        }
    }

    private void recovery() {
        Map<String, Runnable> options = new LinkedHashMap<>();
        options.put(
                "Create encrypted backup",
                () ->
                        startActivityForResult(
                                new Intent(Intent.ACTION_CREATE_DOCUMENT)
                                        .addCategory(Intent.CATEGORY_OPENABLE)
                                        .setType("application/octet-stream")
                                        .putExtra(Intent.EXTRA_TITLE, "Mycel-backup.mycel"),
                                55));
        options.put(
                "Restore a backup",
                () ->
                        startActivityForResult(
                                new Intent(Intent.ACTION_OPEN_DOCUMENT)
                                        .addCategory(Intent.CATEGORY_OPENABLE)
                                        .setType("*/*"),
                                56));
        options.put(
                "Import older Mycel profile",
                () ->
                        confirm(
                                "Import an older profile?",
                                "Choose a complete exported profile folder after closing the old"
                                        + " app. Android keeps other apps’ private folders"
                                        + " inaccessible.",
                                "Choose folder",
                                () ->
                                        startActivityForResult(
                                                new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), 57)));
        menu("Backup and recovery", options);
    }

    private void exportBackup(Uri destination) {
        submit(
                () -> {
                    File
                            dir =
                                    java.nio.file.Files.createTempDirectory(
                                                    getCacheDir().toPath(), "recovery-")
                                            .toFile(),
                            stage = new File(dir, "backup");
                    try {
                        JSONObject exported =
                                (JSONObject)
                                        Core.run(
                                                "export_backup",
                                                Core.args("path", stage.getPath()));
                        try (InputStream in = new FileInputStream(stage);
                                OutputStream out =
                                        getContentResolver().openOutputStream(destination, "wt")) {
                            if (out == null)
                                throw new IOException("Couldn’t open the backup destination");
                            copy(in, out);
                        }
                        return exported.getString("key");
                    } finally {
                        stage.delete();
                        dir.delete();
                    }
                },
                key -> {
                    LinearLayout box = column();
                    pad(box, 20, 12);
                    box.addView(
                            text(
                                    "Keep this key separately. You need it and the encrypted file"
                                            + " to recover your account.",
                                    16,
                                    false));
                    TextView code = text(key, 15, true);
                    code.setTextIsSelectable(true);
                    code.setSaveEnabled(false);
                    pad(code, 0, 12);
                    box.addView(code);
                    AlertDialog d =
                            new AlertDialog.Builder(this)
                                    .setTitle("Recovery key")
                                    .setView(box)
                                    .setPositiveButton("Done", null)
                                    .setNeutralButton("Copy key", null)
                                    .create();
                    d.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
                    d.setOnShowListener(
                            v ->
                                    d.getButton(AlertDialog.BUTTON_NEUTRAL)
                                            .setOnClickListener(
                                                    b -> {
                                                        ClipData data =
                                                                ClipData.newPlainText(
                                                                        "Mycel recovery key", key);
                                                        android.os.PersistableBundle extras =
                                                                new android.os.PersistableBundle();
                                                        extras.putBoolean(
                                                                "android.content.extra.IS_SENSITIVE",
                                                                true);
                                                        data.getDescription().setExtras(extras);
                                                        getSystemService(ClipboardManager.class)
                                                                .setPrimaryClip(data);
                                                        toast("Recovery key copied");
                                                    }));
                    d.show();
                });
    }

    private void restoreBackup(Uri source) {
        EditText key = new EditText(this);
        key.setSingleLine(true);
        key.setSaveEnabled(false);
        key.setHint("Recovery key");
        key.setInputType(
                android.text.InputType.TYPE_CLASS_TEXT
                        | android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
        key.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        AlertDialog dialog =
                new AlertDialog.Builder(this)
                        .setTitle("Restore a backup")
                        .setMessage(
                                "Enter the key saved separately from this file. After restart,"
                                    + " Mycel will use the account and history from this backup.")
                        .setView(key)
                        .setNegativeButton("Cancel", null)
                        .setPositiveButton("Restore", null)
                        .create();
        dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        dialog.setOnShowListener(
                v ->
                        dialog.getButton(AlertDialog.BUTTON_POSITIVE)
                                .setOnClickListener(
                                        b -> {
                                            String value = key.getText().toString().trim();
                                            if (value.isEmpty()) {
                                                key.setError("Enter the recovery key");
                                                return;
                                            }
                                            dialog.dismiss();
                                            submit(
                                                    () -> {
                                                        File stage =
                                                                File.createTempFile(
                                                                        "restore-",
                                                                        ".mycel",
                                                                        getCacheDir());
                                                        try {
                                                            try (InputStream in =
                                                                            getContentResolver()
                                                                                    .openInputStream(
                                                                                            source);
                                                                    OutputStream out =
                                                                            new FileOutputStream(
                                                                                    stage)) {
                                                                if (in == null)
                                                                    throw new IOException(
                                                                            "Couldn’t open the"
                                                                                    + " backup");
                                                                copy(in, out);
                                                            }
                                                            return (JSONObject)
                                                                    Core.run(
                                                                            "restore_backup",
                                                                            Core.args(
                                                                                    "key",
                                                                                    value,
                                                                                    "path",
                                                                                    stage
                                                                                            .getPath()));
                                                        } finally {
                                                            stage.delete();
                                                        }
                                                    },
                                                    r -> {
                                                        if (r.optBoolean("restartRequired"))
                                                            restartAfterRestore();
                                                    });
                                        }));
        dialog.show();
    }

    private void restartAfterRestore() {
        new AlertDialog.Builder(this)
                .setTitle("Profile ready")
                .setMessage("Close Mycel, then open it again to use the restored account.")
                .setCancelable(false)
                .setPositiveButton(
                        "Close Mycel",
                        (d, i) -> {
                            finishAffinity();
                            android.os.Process.killProcess(android.os.Process.myPid());
                        })
                .show();
    }

    private JSONObject friendMember(JSONObject c) {
        for (JSONObject m : objects(c.optJSONArray("members")))
            if (!m.optBoolean("isMe") && !"keeper".equals(m.optString("role"))) return m;
        return null;
    }

    private void verifyFriend(JSONObject c) {
        JSONObject m = friendMember(c);
        if (m == null) return;
        String id = m.optString("id"), name = m.optString("name");
        command(
                "contact_verification",
                result -> {
                    JSONObject state = (JSONObject) result;
                    String code = state.optString("fingerprint");
                    AlertDialog.Builder dialog =
                            new AlertDialog.Builder(this)
                                    .setTitle("Safety code")
                                    .setMessage(
                                            (state.optBoolean("verified")
                                                            ? "Checked on this device.\n\n"
                                                            : "")
                                                    + "Compare this shared code with "
                                                    + name
                                                    + " in person or through a trusted channel."
                                                    + " Both of you should see the same code.\n\n"
                                                    + code.replaceAll("(.{8})(?!$)", "$1 "))
                                    .setNegativeButton("Close", null)
                                    .setNeutralButton(
                                            "Copy",
                                            (d, i) ->
                                                    getSystemService(ClipboardManager.class)
                                                            .setPrimaryClip(
                                                                    ClipData.newPlainText(
                                                                            "Verification code",
                                                                            code)));
                    if (!state.optBoolean("verified"))
                        dialog.setPositiveButton(
                                "Codes match",
                                (d, i) ->
                                        command(
                                                "verify_contact",
                                                v -> toast("Safety code checked"),
                                                "id",
                                                id,
                                                "fingerprint",
                                                code));
                    dialog.show();
                },
                "id",
                id);
    }

    private void blockContact(JSONObject person) {
        confirm(
                "Block " + person.optString("name") + "?",
                "This hides your direct chat, silences direct calls and rejects new invitations."
                        + " Shared groups remain visible. Messages may reappear if you unblock.",
                "Block",
                () ->
                        command(
                                "set_peer_blocked",
                                out -> select(null),
                                "id",
                                person.optString("id"),
                                "block",
                                true));
    }

    /** Blocked people: one row each, "Unblock {name}". */
    private void blockedContacts() {
        command(
                "blocked_contacts",
                out -> {
                    Map<String, Runnable> actions = new LinkedHashMap<>();
                    for (JSONObject person : objects((JSONArray) out)) {
                        String id = person.optString("id"), name = person.optString("name", "Contact");
                        // Names only: two people with the same name get a number, not an id.
                        String label = "Unblock " + name;
                        for (int n = 2; actions.containsKey(label); n++) label = "Unblock " + name + " (" + n + ")";
                        actions.put(label, () -> confirm(
                                "Unblock " + name + "?",
                                "Direct calls and invitations can reach you again. Synchronised direct messages may become"
                                        + " visible.",
                                "Unblock",
                                () -> command("set_peer_blocked", v -> {
                                    refresh(false);
                                    blockedContacts();
                                }, "id", id, "block", false)));
                    }
                    if (actions.isEmpty()) {
                        MycelSheet sheet = new MycelSheet(this, "Blocked people", "Close", null, null);
                        sheet.note("No blocked people");
                        sheet.show();
                    } else menu("Blocked people", actions);
                });
    }

    private void shareAttachment(JSONObject file, boolean open) {
        String mime = file.optString("mime", "application/octet-stream"),
                path = file.optString("localPath");
        String name = new File(file.optString("name", "Attachment")).getName();
        submit(
                () -> {
                    File base = new File(getCacheDir(), "share-files");
                    java.nio.file.Files.createDirectories(base.toPath());
                    File[] previous = base.listFiles();
                    if (previous != null)
                        for (File dir : previous)
                            if (dir.lastModified() < System.currentTimeMillis() - 86400000L) {
                                File[] files = dir.listFiles();
                                if (files != null) for (File f : files) f.delete();
                                dir.delete();
                            }
                    File dir =
                            java.nio.file.Files.createTempDirectory(base.toPath(), "out-").toFile();
                    File staged =
                            new File(
                                    dir,
                                    name.isEmpty() || name.equals(".") || name.equals("..")
                                            ? "Attachment"
                                            : name);
                    try (InputStream in = new FileInputStream(path);
                            OutputStream out = new FileOutputStream(staged)) {
                        copy(in, out);
                    }
                    return androidx.core.content.FileProvider.getUriForFile(
                            this, getPackageName() + ".camera", staged);
                },
                uri -> {
                    Intent i =
                            open
                                    ? new Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime)
                                    : new Intent(Intent.ACTION_SEND)
                                            .setType(mime)
                                            .putExtra(Intent.EXTRA_STREAM, uri);
                    i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    i.setClipData(ClipData.newRawUri("Attachment", uri));
                    try {
                        startActivity(Intent.createChooser(i, null));
                    } catch (android.content.ActivityNotFoundException e) {
                        toast("No compatible app installed");
                    }
                });
    }

    /** Deliver while Mycel is closed (SCREENS.md 6): turning it on always asks; turning it off does not. */
    private void wakePreference(boolean on, MycelUi.Toggle toggle) {
        Consumer<String> done = text -> runOnUiThread(() -> {
            if (!isDestroyed()) toast(text);
        });
        if (!on) {
            WakeDelivery.set(this, false, done);
            return;
        }
        String host = WakeDelivery.host();
        String body = WakeDelivery.receives()
                ? "The wake service at " + host + " can then wake this phone when a contact messages you, and"
                        + " wake your contacts’ phones when you message them. It sees this phone’s push token,"
                        + " device ID and IP address, which contacts may wake it, and when. Wakes reach this"
                        + " phone through Google’s push service. Messages and chat names stay on your devices."
                : "The wake service at " + host + " can then wake your contacts’ phones when you message them."
                        + " It sees this device’s ID and IP address, the contacts you wake, and when. Messages"
                        + " and chat names stay on your devices.";
        boolean[] chosen = {false};
        MycelSheet sheet = new MycelSheet(this, getString(WakeDelivery.receives()
                ? R.string.wake_receive : R.string.wake_send), "Cancel", null, null);
        sheet.note(body);
        sheet.button("Turn on", MycelUi.PRIMARY, () -> {
            chosen[0] = true;
            WakeDelivery.set(this, true, done);
        });
        sheet.onClose(() -> {
            if (!chosen[0]) toggle.set(false, false);
        });
        sheet.show();
    }

    private NativeEvents events;
    private Runnable alertsState;
    private CallScreen callScreen;
    private JSONObject shownCall;
    private String dismissedCall;
    private TextView transientStatus;
    private final Runnable clearStatus =
            () -> {
                if (transientStatus != null) transientStatus.setVisibility(View.GONE);
                if (headerStatus != null && headerStatusText != null) {
                    headerStatus.setText(headerStatusText);
                    headerStatus.setTextColor(muted);
                }
            };

    private void videoPanel(String id) {
        dismissedCall = id;
        if (callScreen != null) callScreen.dismiss();
        startActivity(new Intent(this, VideoCallActivity.class).putExtra("call", id));
    }

    private void callWithPermission(String target, boolean answering) {
        cancelVoiceInput();
        permission(
                android.Manifest.permission.RECORD_AUDIO,
                () ->
                        command(
                                answering ? "accept_call" : "start_call",
                                result -> {
                                    dismissedCall = null;
                                    showCall((JSONObject) result);
                                },
                                answering ? "call" : "conversation",
                                target,
                                "video",
                                false));
    }

    private void callStatus(boolean explicit) {
        command(
                "call_status",
                result -> {
                    List<JSONObject> calls = objects((JSONArray) result);
                    for (JSONObject c : calls)
                        if (!"ended".equals(c.optString("state"))) {
                            if (explicit) dismissedCall = null;
                            showCall(c);
                            return;
                        }
                    if (explicit) toast("No ongoing call");
                });
    }

    /** Incoming and active calls on true black (7.18), as {@link CallScreen}. */
    private void showCall(JSONObject c) {
        String id = c.optString("id"), state = c.optString("state");
        if ("ended".equals(state)) {
            if (shownCall != null && id.equals(shownCall.optString("id"))) {
                if (callScreen != null) callScreen.dismiss();
                callScreen = null;
                shownCall = null;
                toast(endedText(c.optString("endReason")));
            }
            return;
        }
        if (!resumed || id.equals(dismissedCall)) return;
        cancelVoiceInput();
        boolean incoming = "incoming".equals(c.optString("direction")) && "ringing".equals(state);
        boolean joinable = "joinable".equals(state);
        if (shownCall != null
                && id.equals(shownCall.optString("id"))
                && state.equals(shownCall.optString("state"))
                && c.optBoolean("muted") == shownCall.optBoolean("muted")
                && callScreen != null
                && callScreen.showing()) {
            shownCall = c;
            callScreen.setLine(callText(c));
            return;
        }
        if (callScreen != null) callScreen.dismiss();
        shownCall = c;
        String name = c.optBoolean("group") ? c.optString("title", "Group call") : c.optString("peerName", "Call");
        String peer = c.optString("peer", c.optString("conversation", id));
        callScreen =
                new CallScreen(this, id, peer, name, callText(c), incoming || joinable, incoming && CallCenter.isVideo(c),
                        c.optBoolean("muted"), !incoming && !joinable,
                        new CallScreen.Actions() {
                            public void accept() {
                                callWithPermission(id, true);
                            }

                            public void acceptVideo() {
                                permission(
                                        android.Manifest.permission.RECORD_AUDIO,
                                        () -> permission(
                                                android.Manifest.permission.CAMERA,
                                                () -> command("accept_call", result -> videoPanel(id), "call", id, "video", true)));
                            }

                            public void decline() {
                                if (joinable) {
                                    dismissedCall = id;
                                    callScreen.dismiss();
                                } else change("decline_call", "call", id);
                            }

                            public void message() {
                                dismissedCall = id;
                                if (incoming) change("decline_call", "call", id);
                                String chatId = c.optString("conversation");
                                if (!chatId.isEmpty()) select(chatId);
                            }

                            public void end() {
                                change("end_call", "call", id);
                            }

                            public void mute(boolean muted) {
                                command("set_muted", value -> showCall((JSONObject) value), "call", id, "muted", muted);
                            }

                            public void video() {
                                videoPanel(id);
                            }

                            public void minimise() {
                                dismissedCall = id;
                            }
                        });
        callScreen.show();
    }

    /** The call-ended toast, in SCREENS.md section 7's four words. */
    private static String endedText(String reason) {
        switch (reason) {
            case "noAnswer":
                return "No answer";
            case "declined":
            case "remoteDeclined":
                return "Declined";
            case "missed":
                return "Missed call";
            default:
                return "Call ended";
        }
    }

    /** Incoming: the call type, plus "Nearby" when they are. Outgoing: ringing. Active: the timer. */
    private String callText(JSONObject c) {
        String state = c.optString("state");
        int seconds = (int) (c.optLong("durationMs") / 1000);
        if (state.equals("active")) return String.format(Locale.getDefault(), "%d:%02d", seconds / 60, seconds % 60);
        if (state.equals("ringing")) {
            if (!c.optString("direction").equals("incoming")) return "Ringing\u2026";
            String kind = CallCenter.isVideo(c) ? "Video call" : "Audio call";
            JSONObject caller = byId(friends, c.optString("peer"));
            return caller != null && caller.optBoolean("nearby") ? kind + " \u00b7 Nearby" : kind;
        }
        return state.equals("joinable") ? "Group call in progress" : "Connecting\u2026";
    }

    void onNativeEvent(JSONObject event) {
        String type = event.optString("type");
        if (type.equals("callUpdated")) {
            showCall(event.optJSONObject("call"));
            return;
        }
        if (transientStatus == null || selected == null || chat == null) return;
        if (type.equals("typing")
                && (selected.equals(event.optString("conversation"))
                        || contains(
                                chat.optJSONArray("aliases"), event.optString("conversation")))) {
            JSONObject person = byId(chat.optJSONArray("members"), event.optString("peer"));
            if (person != null && !person.optBoolean("isMe"))
                status(person.optString("name") + " is typing…", 3200);
        } else if (type.equals("transferProgress") && event.optLong("total") > 0) {
            String blob = event.optString("id");
            if ("upload".equals(event.optString("direction"))
                    && selected.equals(uploadChat)
                    && blob.equals(uploadId)) {
                status(
                        "Sending attachment · "
                                + Math.round(100.0 * event.optLong("done") / event.optLong("total"))
                                + "%",
                        2400);
                return;
            }
            boolean applies = false;
            for (JSONObject m : objects(messages))
                for (JSONObject f : objects(m.optJSONArray("attachments")))
                    if (blob.equals(f.optString("blob"))) applies = true;
            if (applies)
                status(
                        "Downloading · "
                                + Math.round(100.0 * event.optLong("done") / event.optLong("total"))
                                + "%",
                        2000);
        }
    }

    /** Typing shows in the header status ("Priya is typing…" in accent); transfers as a notice. */
    private void status(String value, int millis) {
        if (value.endsWith("typing…") && headerStatus != null) {
            headerStatus.setText(value);
            headerStatus.setTextColor(accent);
            main.removeCallbacks(clearStatus);
            main.postDelayed(clearStatus, millis);
            return;
        }
        transientStatus.setText(value);
        transientStatus.setVisibility(View.VISIBLE);
        main.removeCallbacks(clearStatus);
        main.postDelayed(clearStatus, millis);
    }

    /** Whether Android lets Mycel post notifications at all. */
    private boolean systemAlerts() {
        return getSystemService(android.app.NotificationManager.class).areNotificationsEnabled();
    }

    /**
     * Message alerts (SCREENS.md 6). The toggle is Mycel's own setting, shown on only while Android
     * also allows notifications. When Android blocks them, turning it on opens Mycel's notification
     * settings instead of the permission prompt.
     */
    private void messageAlerts(boolean on) {
        if (events == null) return;
        if (!on) {
            events.setEnabled(false);
            return;
        }
        boolean asked = getSharedPreferences(UI_PREFS, MODE_PRIVATE).getBoolean("askedNotifications", false);
        if (!systemAlerts() && (android.os.Build.VERSION.SDK_INT < 33 || asked)) {
            events.setEnabled(true);
            if (alertsState != null) alertsState.run();
            startActivity(new Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                    .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, getPackageName()));
            return;
        }
        Runnable enable = () -> {
            events.setEnabled(true);
            if (alertsState != null) alertsState.run();
        };
        if (android.os.Build.VERSION.SDK_INT >= 33) {
            getSharedPreferences(UI_PREFS, MODE_PRIVATE).edit().putBoolean("askedNotifications", true).apply();
            permission(android.Manifest.permission.POST_NOTIFICATIONS, enable);
        } else enable.run();
    }

    /** Restart Mycel (SCREENS.md 6): applies the chosen network mode without quitting the app. */
    private void restartMycel() {
        command("call_status", result -> {
            List<String> live = new ArrayList<>();
            for (JSONObject c : objects((JSONArray) result))
                if (!"ended".equals(c.optString("state"))) live.add(c.optString("id"));
            if (live.isEmpty()) restartNow(live);
            else confirm("Restart Mycel?", "This ends your call.", "Restart", () -> restartNow(live));
        });
    }

    private void restartNow(List<String> calls) {
        NearbySession.end(this);
        ready = false;
        if (callScreen != null) callScreen.dismiss();
        callScreen = null;
        shownCall = null;
        shell(bg);
        pageHeader("Settings", () -> {});
        showLoader();
        submit(() -> {
            for (String call : calls)
                try {
                    Core.run("end_call", Core.args("call", call));
                } catch (Exception ignored) {
                }
            try {
                Core.restart(this);
                return "";
            } catch (Exception e) {
                // Opening failed: Settings comes back and says why, rather than leaving the loader up.
                return e.getMessage() == null ? "Mycel couldn’t start again." : e.getMessage();
            }
        }, failure -> afterLoader(() -> {
            ready = true;
            revision = -1;
            NearbyRadios.restarted();
            if (events != null && resumed) events.foreground(this, selected);
            settings();
            if (!failure.isEmpty()) alert("That didn’t work", failure);
        }));
    }

    @Override
    protected void onDestroy() {
        main.removeCallbacks(clearStatus);
        if (events != null) events.background(this);
        stopPlayer();
        cancelVoiceInput();
        super.onDestroy();
    }

    // ------------------------------------------------------------------ window size classes
    // A-H3 and paper-notes: under 600 dp the screens stack. From 600 dp Chats sits beside the
    // chat (280 to 360 dp); from 840 dp chat info opens as a third column while the chat keeps
    // at least 420 dp, otherwise it takes the chat's place.

    static final int FULL = -1, LIST = 0, DETAIL = 1, INFO = 2;
    private LinearLayout split;
    private final FrameLayout[] panes = new FrameLayout[3];
    private int infoWidthDp = 340;

    private int widthDp() {
        return getResources().getConfiguration().screenWidthDp;
    }

    private boolean wide() {
        return widthDp() >= 600;
    }

    private int listWidthDp() {
        int w = widthDp();
        return w >= 840 ? 360 : Math.max(280, Math.round(w * 0.4f));
    }

    /** Whether chat info can stand beside the chat as a third column. */
    private boolean infoColumn() {
        return widthDp() >= 840 && widthDp() - listWidthDp() - infoWidthDp >= 420;
    }

    /** The split window: Chats, a line-soft edge, the chat, and the info column when open. */
    private void ensureSplit() {
        if (split != null && split.getParent() != null && split.isAttachedToWindow()) return;
        split = MycelUi.row(this);
        split.setGravity(Gravity.FILL_VERTICAL);
        split.setFitsSystemWindows(true);
        split.setBackgroundColor(paper);
        for (int i = 0; i < 3; i++) {
            panes[i] = new FrameLayout(this);
            if (i > 0) {
                View edge = new View(this);
                edge.setBackgroundColor(lineSoft);
                split.addView(edge, new LinearLayout.LayoutParams(MycelUi.hairPx(this), -1));
            }
            LinearLayout.LayoutParams at =
                    i == DETAIL
                            ? new LinearLayout.LayoutParams(0, -1, 1)
                            : new LinearLayout.LayoutParams(dp(i == LIST ? listWidthDp() : infoWidthDp), -1);
            split.addView(panes[i], at);
        }
        // Keyboard navigation moves between the columns as clusters (A-H8).
        panes[LIST].setKeyboardNavigationCluster(true);
        panes[DETAIL].setKeyboardNavigationCluster(true);
        panes[INFO].setKeyboardNavigationCluster(true);
        showInfo(false);
        setContentView(split);
        bars(paper, paper);
        lightBars(!MycelUi.night(this));
    }

    private void showInfo(boolean on) {
        if (split == null) return;
        panes[INFO].setVisibility(on ? View.VISIBLE : View.GONE);
        split.getChildAt(split.indexOfChild(panes[INFO]) - 1).setVisibility(on ? View.VISIBLE : View.GONE);
    }

    /** The empty chat column in a split window before a chat is chosen. */
    private void emptyDetail() {
        if (split == null) return;
        panes[DETAIL].removeAllViews();
        LinearLayout box = column();
        box.setGravity(Gravity.CENTER);
        box.setBackgroundColor(bg);
        TextView t = tone(getString(R.string.choose_a_chat), MycelUi.Type.PREVIEW, muted);
        t.setGravity(Gravity.CENTER);
        box.addView(t, new LinearLayout.LayoutParams(-2, -2));
        panes[DETAIL].addView(box, new FrameLayout.LayoutParams(-1, -1));
        androidx.core.view.ViewCompat.setAccessibilityPaneTitle(panes[DETAIL], getString(R.string.choose_a_chat));
        showInfo(false);
    }

    /** A fresh screen: a header slot over the content, on the screen's ground. */
    private void shell(int ground) {
        shell(ground, FULL, null);
    }

    /**
     * A fresh screen, or in a split window a fresh column. The title names the screen to
     * TalkBack: the window title and the pane title, and focus moves to the screen's heading
     * once it's built (A-C2).
     */
    private void shell(int ground, int pane, String title) {
        boolean inSplit = pane != FULL && wide() && !"onboarding".equals(page);
        root = column();
        root.setBackgroundColor(ground);
        toolbar = MycelUi.row(this);
        toolbar.setBackgroundColor(ground);
        root.addView(toolbar, -1, -2);
        content = column();
        content.setBackgroundColor(ground);
        root.addView(content, new LinearLayout.LayoutParams(-1, 0, 1));
        scroll = null;
        headRule = null;
        screenHeading = null;
        if (!inSplit || pane == LIST) {
            inboxRows = null;
            listSlot = null;
            nearbySlot = null;
            largeTitle = smallTitle = null;
        }
        if (!inSplit || pane != LIST) {
            timeline = null;
            chatScroll = null;
            composer = null;
            quoteSlot = null;
            fieldBox = null;
            leadSlot = trailSlot = null;
            recordLine = null;
            trailingKind = "";
            transientStatus = null;
            headerStatus = null;
            mineBubbles.clear();
            cancelVoiceInput();
            voiceHold = null;
            editingId = null;
        }
        if (title != null) {
            setTitle(title);
            if (Build.VERSION.SDK_INT >= 28) root.setAccessibilityPaneTitle(title);
        }
        if (!inSplit) {
            split = null;
            root.setFitsSystemWindows(true);
            bars(ground, ground);
            lightBars(ground != Color.BLACK && !MycelUi.night(this));
            setContentView(root);
            return;
        }
        ensureSplit();
        if (pane == INFO && !infoColumn()) pane = DETAIL;
        panes[pane].removeAllViews();
        panes[pane].addView(root, new FrameLayout.LayoutParams(-1, -1));
        showInfo(pane == INFO);
        if (pane == DETAIL && !"details".equals(page)) showInfo(false);
    }

    private TextView screenHeading;
    private String announcedTitle;

    /** Moves TalkBack to the screen's heading, once per screen rather than on every refresh. */
    private void landOnHeading() {
        String title = String.valueOf(getTitle());
        if (screenHeading == null || title.equals(announcedTitle)) return;
        announcedTitle = title;
        focusHeading(screenHeading);
    }

    private void closeSettings() {
        page = null;
        if (split != null && selected != null) refresh(true);
        else renderInbox();
    }

    /** After a screen is built: TalkBack lands on its heading. */
    private void focusHeading(View heading) {
        if (heading == null) return;
        heading.post(() -> heading.performAccessibilityAction(
                android.view.accessibility.AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS, null));
    }

    /** Status and navigation bar colours, from the tokens. */
    private void bars(int status, int navigation) {
        Window window = getWindow();
        window.setStatusBarColor(status);
        window.setNavigationBarColor(navigation);
    }

    /** The loader (7.16), 40, centred in the content; it appears after 400 ms of waiting. */
    private void showLoader() {
        showLoader(40);
    }

    private void showLoader(int sizeDp) {
        LinearLayout center = column();
        center.setGravity(Gravity.CENTER);
        loaderView = MycelUi.loader(this, sizeDp);
        center.addView(loaderView, dp(sizeDp), dp(sizeDp));
        content.addView(center, new LinearLayout.LayoutParams(-1, 0, 1));
    }

    /** Runs next once the loader, if it showed, has been up for its 600 ms minimum. */
    private void afterLoader(Runnable next) {
        long shown = MycelUi.loaderShownAt(loaderView);
        long left = shown == 0 ? 0 : MycelTokens.LOADER_MIN_VISIBLE_MS - (SystemClock.uptimeMillis() - shown);
        loaderView = null;
        if (left <= 0) next.run();
        else main.postDelayed(next, left);
    }

    private LinearLayout scrollable(LinearLayout parent) {
        scroll = new ScrollView(this);
        LinearLayout rows = column();
        scroll.addView(rows);
        parent.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        return rows;
    }

    /** A token colour, with increased contrast applied (MycelUi.color). */
    private int tok(int id) {
        return MycelUi.color(this, id);
    }

    private LinearLayout column() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        return box;
    }

    private LinearLayout.LayoutParams weight() {
        return new LinearLayout.LayoutParams(0, -2, 1);
    }

    private TextView text(String value, float size, boolean bold) {
        TextView text = new TextView(this);
        text.setText(value);
        text.setTextSize(size);
        text.setTextColor(ink);
        if (bold) text.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        return text;
    }

    private TextView caption(String value) {
        TextView view = text(value, 12, false);
        view.setTextColor(muted);
        return view;
    }

    /** A quiet pill button (the host's .mx-btn-quiet). */
    private Button button(String label, Runnable click) {
        return MycelUi.button(this, label, MycelUi.SECONDARY, click);
    }

    /** The accent pill for the one main action on a screen. */
    private Button primary(String label, Runnable click) {
        return MycelUi.button(this, label, MycelUi.PRIMARY, click);
    }

    /** Sets full-width layout with an 8 dp gap above, for stacked dialog buttons. */
    private <T extends View> T gap(T view) {
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        at.topMargin = dp(8);
        view.setLayoutParams(at);
        return view;
    }

    /** A flat icon button (the host's .mx-icon-btn). */


    private int dp(int n) {
        return Math.round(getResources().getDisplayMetrics().density * n);
    }

    private void pad(View v, int x, int y) {
        v.setPadding(dp(x), dp(y), dp(x), dp(y));
    }

    private static boolean canReply(JSONObject c) {
        return !c.optBoolean("linkedCopy") && canSendText(c);
    }

    private static boolean canSendText(JSONObject c) {
        String role = c.optString("myRole");
        return c.optBoolean("active")
                && !c.optBoolean("request")
                && ("member".equals(role) || "admin".equals(role));
    }

    private static boolean isShareCode(JSONObject m) {
        return !m.optBoolean("linkedCopy") && m.optString("body").startsWith("MD1-")
                && m.optString("body").matches("MD1-[A-Z2-7]+");
    }

    static String displayBody(android.content.Context context, JSONObject m) {
        if (m.optBoolean("linkedCopy")) return m.optString("body");
        if (isShareCode(m)) return context.getString(R.string.direct_preview);
        return m.isNull("displayBody") ? m.optString("body") : m.optString("displayBody");
    }

    private String messageText(JSONObject m) {
        if (m.optBoolean("deleted")) return "Message deleted";
        StringBuilder text = new StringBuilder(displayBody(this, m));
        JSONArray files = m.optJSONArray("attachments");
        for (int i = 0; files != null && i < files.length(); i++) {
            if (text.length() > 0) text.append('\n');
            text.append(files.optJSONObject(i).optString("name"));
        }
        return text.toString();
    }

    private static String delivery(String d) {
        return d.equals("local")
                ? "Waiting to send"
                : d.isEmpty() ? "" : Character.toUpperCase(d.charAt(0)) + d.substring(1);
    }

    void transferChanged(String error) {
        if (error != null) toast(error);
        if (ready && selected != null && !refreshing) refresh(false);
    }

}
