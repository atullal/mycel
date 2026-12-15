package com.atullal.mycel.nativeapp;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.Paint;
import android.graphics.RectF;
import android.graphics.Typeface;
import android.graphics.drawable.AnimatedImageDrawable;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.RippleDrawable;
import android.graphics.drawable.StateListDrawable;
import android.os.Build;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.animation.PathInterpolator;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Calendar;
import java.util.Date;
import java.util.List;
import java.util.Locale;

/**
 * The Paper elements (Mycel · Moodboard, board 09; design/DESIGN.md section 7) as small View
 * factories: the type scale, avatars and presence, badges and pills, buttons, ring buttons, the
 * toggle and segmented control, list sections, the mark tile, the lockup and the loader. Every
 * colour comes from mycel_tokens.xml; derived colours are token colours at an alpha.
 */
final class MycelUi {
    private MycelUi() {}

    static final String NEARBY = "nearby", ONLINE = "online", OFFLINE = "offline";

    // ------------------------------------------------------------------ basics

    /**
     * A token colour. Under Android's increased contrast (UiModeManager contrast at medium or
     * high, API 34+) the generated INCREASED_CONTRAST overrides replace the colours they name.
     */
    static int color(Context c, int id) {
        if (increasedContrast(c)) {
            for (int[] o : MycelTokens.INCREASED_CONTRAST)
                if (o[0] == id) return night(c) ? o[2] : o[1];
        }
        return c.getColor(id);
    }

    /** A token as the light theme defines it: black screens never take dark-theme values. */
    static int light(Context c, int id) {
        return night(c) ? otherTheme(c, id) : color(c, id);
    }

    /** UiModeManager.getContrast(): 0 standard, 0.5 medium, 1 high. Medium and high both apply. */
    static boolean increasedContrast(Context c) {
        if (Build.VERSION.SDK_INT < 34) return false;
        android.app.UiModeManager modes = c.getSystemService(android.app.UiModeManager.class);
        return modes != null && modes.getContrast() >= 0.5f;
    }

    /** A token colour at an alpha (0..1): quote fill, scrims, translucent rings. */
    static int alpha(int color, float a) {
        return (color & 0x00ffffff) | (Math.round(a * 255) << 24);
    }

    static int dp(Context c, float n) {
        return Math.round(c.getResources().getDisplayMetrics().density * n);
    }

    static float dimen(Context c, int id) {
        return c.getResources().getDimension(id);
    }

    static boolean night(Context c) {
        return (c.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
    }

    /** A token as the other theme defines it (the toast's action uses the dark accent). */
    static int otherTheme(Context c, int id) {
        Configuration flipped = new Configuration(c.getResources().getConfiguration());
        flipped.uiMode =
                (flipped.uiMode & ~Configuration.UI_MODE_NIGHT_MASK)
                        | (night(c) ? Configuration.UI_MODE_NIGHT_NO : Configuration.UI_MODE_NIGHT_YES);
        return c.createConfigurationContext(flipped).getColor(id);
    }

    /** Marks a title as a heading for screen readers (API 28+; a no-op on Android 8). */
    static void heading(View v) {
        if (Build.VERSION.SDK_INT >= 28) v.setAccessibilityHeading(true);
    }

    static boolean reducedMotion(Context c) {
        return Settings.Global.getFloat(
                        c.getContentResolver(), Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
                == 0f;
    }

    static final PathInterpolator EASE_ENTER = new PathInterpolator(0.05f, 0.7f, 0.1f, 1f);
    static final PathInterpolator EASE_EXIT = new PathInterpolator(0.3f, 0f, 0.8f, 0.15f);
    static final PathInterpolator EASE_MOVE = new PathInterpolator(0.2f, 0f, 0f, 1f);
    static final int DUR_ENTER = 450, DUR_EXIT = 220, DUR_SWAP = 150, DUR_TOGGLE = 200;

    // ------------------------------------------------------------------ type

    /**
     * The phone column of the type scale (DESIGN.md section 3): sizes and lines from the generated
     * mycel_type_<role> dimens (sp, so they follow the font scale), weight, tracking and family
     * from MycelTokens. Inter is bundled in res/font at its true weights.
     */
    enum Type {
        DISPLAY(MycelTokens.TYPE_DISPLAY, R.dimen.mycel_type_display, R.dimen.mycel_type_display_line),
        EMPTY_TITLE(MycelTokens.TYPE_EMPTY_TITLE, R.dimen.mycel_type_empty_title, R.dimen.mycel_type_empty_title_line),
        CALL_NAME(MycelTokens.TYPE_CALL_NAME, R.dimen.mycel_type_call_name, R.dimen.mycel_type_call_name_line),
        TITLE(MycelTokens.TYPE_TITLE, R.dimen.mycel_type_title, R.dimen.mycel_type_title_line),
        NAME(MycelTokens.TYPE_NAME, R.dimen.mycel_type_name, R.dimen.mycel_type_name_line),
        BODY(MycelTokens.TYPE_BODY, R.dimen.mycel_type_body, R.dimen.mycel_type_body_line),
        PREVIEW(MycelTokens.TYPE_PREVIEW, R.dimen.mycel_type_preview, R.dimen.mycel_type_preview_line),
        QUOTE(MycelTokens.TYPE_QUOTE, R.dimen.mycel_type_quote, R.dimen.mycel_type_quote_line),
        TOAST(MycelTokens.TYPE_TOAST, R.dimen.mycel_type_toast, R.dimen.mycel_type_toast_line),
        TIMER(MycelTokens.TYPE_TIMER, R.dimen.mycel_type_timer, R.dimen.mycel_type_timer_line),
        META(MycelTokens.TYPE_META, R.dimen.mycel_type_meta, R.dimen.mycel_type_meta_line),
        FOOTNOTE(MycelTokens.TYPE_FOOTNOTE, R.dimen.mycel_type_footnote, R.dimen.mycel_type_footnote_line),
        BUBBLE_META(MycelTokens.TYPE_BUBBLE_META, R.dimen.mycel_type_bubble_meta, R.dimen.mycel_type_bubble_meta_line),
        BADGE(MycelTokens.TYPE_BADGE, R.dimen.mycel_type_badge, R.dimen.mycel_type_badge_line),
        SECTION_LABEL(MycelTokens.TYPE_SECTION_LABEL, R.dimen.mycel_type_section_label, R.dimen.mycel_type_section_label_line),
        BUTTON(MycelTokens.TYPE_BUTTON, R.dimen.mycel_type_button, R.dimen.mycel_type_button_line),
        CODE(MycelTokens.TYPE_CODE, R.dimen.mycel_type_code, R.dimen.mycel_type_code_line);

        final int size, line, weight;
        final float tracking;
        final boolean display;

        Type(MycelTokens.TypeStyle style, int size, int line) {
            this.size = size;
            this.line = line;
            this.weight = style.weight;
            this.tracking = style.tracking;
            this.display = "inter_display".equals(style.family);
        }
    }

    private static final android.util.SparseArray<Typeface> faces = new android.util.SparseArray<>();

    /**
     * Inter at a weight, adjusted for Bold Text (Configuration.fontWeightAdjustment, API 31+),
     * then the nearest bundled face: 400, 500, 600 and 700, or Inter Display 600 and 700.
     */
    static Typeface face(Context c, int weight, boolean display) {
        int w = weight;
        if (Build.VERSION.SDK_INT >= 31) {
            int adjust = c.getResources().getConfiguration().fontWeightAdjustment;
            if (adjust != Configuration.FONT_WEIGHT_ADJUSTMENT_UNDEFINED)
                w = Math.max(1, Math.min(1000, w + adjust));
        }
        int res;
        if (display) res = w < 650 ? R.font.inter_display_semibold : R.font.inter_display_bold;
        else if (w < 450) res = R.font.inter_regular;
        else if (w < 550) res = R.font.inter_medium;
        else if (w < 650) res = R.font.inter_semibold;
        else res = R.font.inter_bold;
        synchronized (faces) {
            Typeface t = faces.get(res);
            if (t == null) {
                try {
                    t = c.getResources().getFont(res);
                } catch (android.content.res.Resources.NotFoundException e) {
                    t = Typeface.create(Typeface.SANS_SERIF, w >= 600 ? Typeface.BOLD : Typeface.NORMAL);
                }
                faces.put(res, t);
            }
            return t;
        }
    }

    /** 500, for emphasis inside a role (toast text, a draft label, a sender's name). */
    static Typeface medium(Context c) {
        return face(c, 500, false);
    }

    /** 600, the semibold of names, quote names and day separators. */
    static Typeface semibold(Context c) {
        return face(c, 600, false);
    }

    static Typeface regular(Context c) {
        return face(c, 400, false);
    }

    /** A span that draws its text in one face, on every API level. */
    static final class FaceSpan extends android.text.style.MetricAffectingSpan {
        private final Typeface face;

        FaceSpan(Typeface face) {
            this.face = face;
        }

        @Override
        public void updateDrawState(android.text.TextPaint p) {
            p.setTypeface(face);
        }

        @Override
        public void updateMeasureState(android.text.TextPaint p) {
            p.setTypeface(face);
        }
    }

    static void type(TextView t, Type role) {
        android.content.res.Resources r = t.getResources();
        t.setTextSize(TypedValue.COMPLEX_UNIT_PX, r.getDimension(role.size));
        t.setTypeface(face(t.getContext(), role.weight, role.display));
        t.setLetterSpacing(role.tracking);
        t.setIncludeFontPadding(false);
        // Codes get tabular figures and a slashed zero; timers tabular figures (decision 1).
        if (role == Type.CODE) t.setFontFeatureSettings("tnum, zero");
        else if (role == Type.TIMER) t.setFontFeatureSettings("tnum");
        lineHeightPx(t, r.getDimension(role.line));
    }

    /** Text size of a role in px, for views that draw text themselves. */
    static float size(Context c, Type role) {
        return c.getResources().getDimension(role.size);
    }

    static void lineHeightPx(TextView t, float px) {
        if (Build.VERSION.SDK_INT >= 28) t.setLineHeight(Math.round(px));
        else t.setLineSpacing(px - t.getPaint().getFontMetricsInt(null), 1f);
    }

    static void lineHeight(TextView t, float sp) {
        lineHeightPx(
                t,
                TypedValue.applyDimension(
                        TypedValue.COMPLEX_UNIT_SP, sp, t.getResources().getDisplayMetrics()));
    }

    static TextView text(Context c, CharSequence value, Type role, int color) {
        TextView t = new TextView(c);
        t.setText(value);
        type(t, role);
        t.setTextColor(color);
        return t;
    }

    /** Times, durations, counts and timers use tabular figures. */
    static <T extends TextView> T tabular(T t) {
        t.setFontFeatureSettings("tnum");
        return t;
    }

    static <T extends TextView> T oneLine(T t) {
        t.setSingleLine(true);
        t.setEllipsize(TextUtils.TruncateAt.END);
        return t;
    }

    // ------------------------------------------------------------------ shapes

    static GradientDrawable round(int fill, float radiusPx) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setCornerRadius(radiusPx);
        return d;
    }

    static GradientDrawable round(int fill, float radiusPx, int strokePx, int stroke) {
        GradientDrawable d = round(fill, radiusPx);
        d.setStroke(strokePx, stroke);
        return d;
    }

    /** Corner radii in the order top-left, top-right, bottom-right, bottom-left. */
    static GradientDrawable corners(int fill, float tl, float tr, float br, float bl) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(fill);
        d.setCornerRadii(new float[] {tl, tl, tr, tr, br, br, bl, bl});
        return d;
    }

    static GradientDrawable circle(int fill) {
        GradientDrawable d = new GradientDrawable();
        d.setShape(GradientDrawable.OVAL);
        d.setColor(fill);
        return d;
    }

    static GradientDrawable ring(int fill, int strokePx, int stroke) {
        GradientDrawable d = circle(fill);
        d.setStroke(strokePx, stroke);
        return d;
    }

    /**
     * A flat fill that turns pressed into another fill (no ripple, as the spec's pressed state).
     * Hovered (mouse, ChromeOS and DeX) shows the pressed fill too. Keyboard and D-pad focus adds
     * the 2 dp focus-ring stroke, following the shape's radius (DESIGN.md decision 5 and 10).
     */
    static Drawable pressed(Drawable normal, Drawable down) {
        StateListDrawable s = new StateListDrawable();
        s.addState(new int[] {android.R.attr.state_pressed}, down);
        Drawable ring = focusRing(normal);
        if (ring != null) {
            s.addState(new int[] {android.R.attr.state_focused}, new LayerDrawable(new Drawable[] {normal, ring}));
        }
        s.addState(new int[] {android.R.attr.state_hovered}, down);
        s.addState(new int[] {}, normal);
        s.setExitFadeDuration(120);
        return s;
    }

    private static Context appContext;

    /** Set once at start so drawables made without a context can read tokens. */
    static void init(Context c) {
        appContext = c.getApplicationContext();
    }

    /** A 2 dp focus-ring stroke shaped like the given background, or null if it can't be read. */
    static Drawable focusRing(Drawable shape) {
        if (appContext == null) return null;
        Context c = appContext;
        GradientDrawable ring = new GradientDrawable();
        ring.setColor(Color.TRANSPARENT);
        ring.setStroke(dp(c, 2), color(c, R.color.mycel_focus_ring));
        if (shape instanceof GradientDrawable) {
            GradientDrawable g = (GradientDrawable) shape;
            if (g.getShape() == GradientDrawable.OVAL) ring.setShape(GradientDrawable.OVAL);
            else {
                float[] radii = g.getCornerRadii();
                if (radii != null) ring.setCornerRadii(radii);
                else ring.setCornerRadius(g.getCornerRadius());
            }
        }
        return ring;
    }

    /** Uses Mycel's focus ring in place of the platform's faint default highlight. */
    static void focusable(View v) {
        v.setFocusable(true);
        if (Build.VERSION.SDK_INT >= 26) v.setDefaultFocusHighlightEnabled(false);
    }

    /** A rounded background whose pressed state is surface-2. */
    static Drawable pressable(Context c, int fill, float radiusPx) {
        return pressed(
                round(fill, radiusPx), round(color(c, R.color.mycel_surface_2), radiusPx));
    }

    /** Pressed feedback for content that has its own fill: the platform ripple in surface-3. */
    static Drawable ripple(Context c, Drawable content, float radiusPx) {
        return new RippleDrawable(
                ColorStateList.valueOf(color(c, R.color.mycel_surface_3)),
                content,
                round(Color.WHITE, radiusPx));
    }

    /** A drawn 0 1 2 shadow under a rounded fill (thumb and selected segment). */
    static Drawable lifted(int fill, float radius, int shadow, int offsetPx) {
        GradientDrawable under = round(shadow, radius);
        GradientDrawable top = round(fill, radius);
        LayerDrawable d = new LayerDrawable(new Drawable[] {under, top});
        d.setLayerInset(0, 0, offsetPx, 0, 0);
        d.setLayerInset(1, 0, 0, 0, offsetPx);
        return d;
    }

    static ImageView glyph(Context c, int res, int sizeDp, int tint) {
        ImageView v = new ImageView(c);
        v.setImageResource(res);
        v.setColorFilter(tint);
        v.setScaleType(ImageView.ScaleType.FIT_CENTER);
        v.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        v.setLayoutParams(new ViewGroup.LayoutParams(dp(c, sizeDp), dp(c, sizeDp)));
        return v;
    }

    static LinearLayout row(Context c) {
        LinearLayout l = new LinearLayout(c);
        l.setGravity(Gravity.CENTER_VERTICAL);
        return l;
    }

    static LinearLayout column(Context c) {
        LinearLayout l = new LinearLayout(c);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    static View hairline(Context c, int color) {
        View v = new View(c);
        v.setBackgroundColor(color);
        v.setLayoutParams(new LinearLayout.LayoutParams(-1, hairPx(c)));
        return v;
    }

    /** A "1 px" hairline at phone density: half a dp, never under one pixel. */
    static int hairPx(Context c) {
        return Math.max(1, Math.round(c.getResources().getDisplayMetrics().density * 0.5f));
    }

    // ------------------------------------------------------------------ buttons (7.9)

    static final int PRIMARY = 0, SECONDARY = 1, QUIET = 2, DESTRUCTIVE = 3;

    /** Height 44, radius full, padding 0 x 20 (quiet 0 x 12), label 16/20 600. */
    static Button button(Context c, String label, int kind, Runnable click) {
        Button b = new Button(c);
        b.setText(label);
        b.setAllCaps(false);
        type(b, Type.BUTTON);
        b.setStateListAnimator(null);
        b.setMinHeight(dp(c, 44));
        b.setMinimumHeight(dp(c, 44));
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setGravity(Gravity.CENTER);
        float r = dp(c, 22);
        int surface2 = color(c, R.color.mycel_surface_2);
        int pad = kind == QUIET ? 12 : 20;
        b.setPadding(dp(c, pad), 0, dp(c, pad), 0);
        switch (kind) {
            case PRIMARY:
                b.setTextColor(color(c, R.color.mycel_accent_ink));
                b.setBackground(
                        pressed(
                                round(color(c, R.color.mycel_accent), r),
                                round(color(c, R.color.mycel_accent_hover), r)));
                break;
            case SECONDARY:
                int line = color(c, R.color.mycel_line);
                b.setTextColor(color(c, R.color.mycel_ink));
                b.setBackground(
                        pressed(
                                round(color(c, R.color.mycel_raised), r, dp(c, 1), line),
                                round(surface2, r, dp(c, 1), line)));
                break;
            case DESTRUCTIVE:
                int soft = color(c, R.color.mycel_danger_soft);
                b.setTextColor(color(c, R.color.mycel_danger));
                LayerDrawable down =
                        new LayerDrawable(
                                new Drawable[] {
                                    round(soft, r),
                                    round(alpha(color(c, R.color.mycel_ink), 0.06f), r)
                                });
                b.setBackground(pressed(round(soft, r), down));
                break;
            default:
                b.setTextColor(color(c, R.color.mycel_accent));
                b.setBackground(pressed(round(Color.TRANSPARENT, r), round(surface2, r)));
        }
        if (click != null) b.setOnClickListener(v -> click.run());
        return b;
    }

    /** Disabled: 40 % opacity, no pressed state. */
    static void enable(View v, boolean on) {
        v.setEnabled(on);
        v.setAlpha(on ? 1f : 0.4f);
    }

    /**
     * Ring button (7.7): a 40 circle with a 1 line ring inside, glyph 20 at stroke 1.75 in ink,
     * in a 48 hit area (Android's minimum). The standard icon button inside content.
     */
    static FrameLayout ringButton(Context c, int glyphRes, String label, Runnable click) {
        FrameLayout hit = new FrameLayout(c);
        View ring = new View(c);
        int line = color(c, R.color.mycel_line);
        ring.setBackground(
                pressed(
                        ring(Color.TRANSPARENT, dp(c, 1), line),
                        ring(color(c, R.color.mycel_surface_2), dp(c, 1), line)));
        ring.setDuplicateParentStateEnabled(true);
        hit.addView(ring, new FrameLayout.LayoutParams(dp(c, 40), dp(c, 40), Gravity.CENTER));
        if (glyphRes != 0) {
            ImageView g = glyph(c, glyphRes, 20, color(c, R.color.mycel_ink));
            hit.addView(g, new FrameLayout.LayoutParams(dp(c, 20), dp(c, 20), Gravity.CENTER));
        }
        hit.setContentDescription(label);
        hit.setClickable(true);
        focusable(hit);
        hit.setForeground(focusOnly(c, true));
        if (click != null) hit.setOnClickListener(v -> click.run());
        hit.setLayoutParams(new LinearLayout.LayoutParams(dp(c, 48), dp(c, 48)));
        return hit;
    }

    static FrameLayout profileButton(Context c, String id, String name, String label, Runnable click) {
        FrameLayout button = ringButton(c, 0, label, click);
        int size = dp(c, 28);
        button.addView(avatar(c, id, name, 28, null, color(c, R.color.mycel_surface)),
                new FrameLayout.LayoutParams(size, size, Gravity.CENTER));
        return button;
    }

    static EditText searchInput(Context c, String hint) {
        EditText search = new EditText(c);
        search.setSingleLine(true);
        search.setHint(hint);
        search.setHintTextColor(color(c, R.color.mycel_ink_2));
        search.setTextColor(color(c, R.color.mycel_ink));
        type(search, Type.BODY);
        search.setMinimumHeight(dp(c, 40));
        search.setPadding(dp(c, 14), dp(c, 4), dp(c, 14), dp(c, 4));
        return search;
    }

    /** A bare 40 circle icon button (composer, back), glyph 22, in a 48 hit area. */
    static FrameLayout iconButton(
            Context c, int glyphRes, int glyphDp, int tint, String label, Runnable click) {
        FrameLayout hit = new FrameLayout(c);
        View pad = new View(c);
        pad.setBackground(
                pressed(circle(Color.TRANSPARENT), circle(color(c, R.color.mycel_surface_3))));
        pad.setDuplicateParentStateEnabled(true);
        hit.addView(pad, new FrameLayout.LayoutParams(dp(c, 40), dp(c, 40), Gravity.CENTER));
        ImageView g = glyph(c, glyphRes, glyphDp, tint);
        hit.addView(g, new FrameLayout.LayoutParams(dp(c, glyphDp), dp(c, glyphDp), Gravity.CENTER));
        hit.setContentDescription(label);
        hit.setClickable(true);
        focusable(hit);
        hit.setForeground(focusOnly(c, true));
        if (click != null) hit.setOnClickListener(v -> click.run());
        hit.setLayoutParams(new LinearLayout.LayoutParams(dp(c, 48), dp(c, 48)));
        return hit;
    }

    /**
     * A foreground that is empty until keyboard focus lands, then draws the 2 dp ring: inset to
     * the 40 circle for round buttons, or around the bounds.
     */
    static Drawable focusOnly(Context c, boolean round) {
        StateListDrawable s = new StateListDrawable();
        GradientDrawable ring = new GradientDrawable();
        ring.setColor(Color.TRANSPARENT);
        ring.setStroke(dp(c, 2), color(c, R.color.mycel_focus_ring));
        if (round) ring.setShape(GradientDrawable.OVAL);
        else ring.setCornerRadius(dp(c, 10));
        Drawable shown = round ? new android.graphics.drawable.InsetDrawable(ring, dp(c, 2)) : ring;
        s.addState(new int[] {android.R.attr.state_focused}, shown);
        s.addState(new int[] {}, new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT));
        return s;
    }

    // ------------------------------------------------------------------ toggle and segmented (7.10)

    /**
     * Track 44 x 26, inset 2, thumb 22 with a 0 1 2 ink 20 % shadow. Off: surface-3 with a 1.5
     * toggle-off-ring ring on the track and on the white thumb. On: accent, the thumb white in
     * light and accent-ink in dark (decision 5). In a list row the whole row is the switch.
     */
    static final class Toggle extends View {
        private boolean on;
        private float position;
        private ValueAnimator motion;
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF box = new RectF();
        private java.util.function.Consumer<Boolean> changed;
        private View host;

        Toggle(Context c, boolean on, java.util.function.Consumer<Boolean> changed) {
            super(c);
            this.on = on;
            this.position = on ? 1 : 0;
            this.changed = changed;
            setClickable(true);
            focusable(this);
            setOnClickListener(v -> set(!this.on, true));
            setContentDescription(null);
            setAccessibilityDelegate(switchRole(() -> this.on));
        }

        /**
         * The row becomes the switch: role Switch, checkable, named by its label, one tap target.
         * The track itself leaves the accessibility tree and the focus order.
         */
        void hostedBy(View row) {
            host = row;
            setClickable(false);
            setFocusable(false);
            setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
            row.setOnClickListener(v -> set(!on, true));
            row.setAccessibilityDelegate(switchRole(() -> on));
            focusable(row);
        }

        boolean on() {
            return on;
        }

        void set(boolean value, boolean user) {
            if (value == on) return;
            on = value;
            if (motion != null) motion.cancel();
            if (reducedMotion(getContext())) {
                position = on ? 1 : 0;
                invalidate();
            } else {
                motion = ValueAnimator.ofFloat(position, on ? 1 : 0);
                motion.setDuration(DUR_TOGGLE);
                motion.setInterpolator(EASE_MOVE);
                motion.addUpdateListener(
                        a -> {
                            position = (float) a.getAnimatedValue();
                            invalidate();
                        });
                motion.start();
            }
            View announcer = host != null ? host : this;
            announcer.sendAccessibilityEvent(android.view.accessibility.AccessibilityEvent.TYPE_VIEW_CLICKED);
            if (user && changed != null) changed.accept(on);
        }

        @Override
        protected void onMeasure(int w, int h) {
            setMeasuredDimension(dp(getContext(), 44), dp(getContext(), 26));
        }

        @Override
        protected void onDraw(Canvas canvas) {
            Context c = getContext();
            float w = getWidth(), h = getHeight(), r = h / 2f, inset = dp(c, 2);
            float ringW = dp(c, 1.5f);
            int offTrack = color(c, R.color.mycel_surface_3);
            int onTrack = color(c, R.color.mycel_accent);
            int ringColor = color(c, R.color.mycel_toggle_off_ring);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(blend(offTrack, onTrack, position));
            box.set(0, 0, w, h);
            canvas.drawRoundRect(box, r, r, paint);
            float off = 1 - position;
            if (off > 0) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(ringW);
                paint.setColor(alpha(ringColor, Color.alpha(ringColor) / 255f * off));
                box.set(ringW / 2, ringW / 2, w - ringW / 2, h - ringW / 2);
                canvas.drawRoundRect(box, r - ringW / 2, r - ringW / 2, paint);
            }
            float thumb = h - 2 * inset;
            float x = inset + position * (w - 2 * inset - thumb);
            float cx = x + thumb / 2, cy = inset + thumb / 2;
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(alpha(color(c, R.color.mycel_ink), 0.20f));
            canvas.drawCircle(cx, cy + dp(c, 1), thumb / 2 + dp(c, 0.5f), paint);
            int onThumb = night(c) ? color(c, R.color.mycel_accent_ink) : Color.WHITE;
            paint.setColor(blend(Color.WHITE, onThumb, position));
            canvas.drawCircle(cx, cy, thumb / 2, paint);
            if (off > 0) {
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(ringW);
                paint.setColor(alpha(ringColor, Color.alpha(ringColor) / 255f * off));
                canvas.drawCircle(cx, cy, thumb / 2 - ringW / 2, paint);
            }
        }
    }

    /** Accessibility for a switch: class Switch, checkable, its checked state. */
    static View.AccessibilityDelegate switchRole(java.util.function.BooleanSupplier checked) {
        return new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(
                    View host, android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setClassName(android.widget.Switch.class.getName());
                info.setCheckable(true);
                info.setChecked(checked.getAsBoolean());
            }

            @Override
            public void onInitializeAccessibilityEvent(
                    View host, android.view.accessibility.AccessibilityEvent event) {
                super.onInitializeAccessibilityEvent(host, event);
                event.setClassName(android.widget.Switch.class.getName());
                event.setChecked(checked.getAsBoolean());
            }
        };
    }

    static int blend(int a, int b, float t) {
        int ar = Color.red(a), ag = Color.green(a), ab = Color.blue(a);
        int br = Color.red(b), bg = Color.green(b), bb = Color.blue(b);
        return Color.rgb(
                Math.round(ar + (br - ar) * t),
                Math.round(ag + (bg - ag) * t),
                Math.round(ab + (bb - ab) * t));
    }

    /**
     * Drawn 32 high (a minimum: it grows with the text) inside a 48 touch row: surface-3 track,
     * radius full, inset 2, segments 2 apart; the selected one raised with a hairline shadow (in
     * dark, line on the surface-3 track). Each segment reads as a radio button to TalkBack.
     */
    static LinearLayout segmented(
            Context c, String[] labels, int selected, java.util.function.Consumer<Integer> pick) {
        LinearLayout track = row(c);
        int pad = dp(c, 2), band = dp(c, 8);
        track.setPadding(pad, pad + band, pad, pad + band);
        track.setMinimumHeight(dp(c, 48));
        track.setBackground(new android.graphics.drawable.InsetDrawable(
                round(color(c, R.color.mycel_surface_3), dp(c, 999)), 0, band, 0, band));
        int[] current = {selected};
        List<TextView> items = new ArrayList<>();
        Runnable paint =
                () -> {
                    for (int i = 0; i < items.size(); i++) {
                        TextView t = items.get(i);
                        boolean on = i == current[0];
                        t.setTextColor(color(c, on ? R.color.mycel_ink : R.color.mycel_ink_2));
                        int face = night(c) ? color(c, R.color.mycel_line) : color(c, R.color.mycel_raised);
                        Drawable lift = lifted(face, dp(c, 999), alpha(color(c, R.color.mycel_ink), 0.12f), dp(c, 1));
                        t.setBackground(pressed(on ? lift : round(Color.TRANSPARENT, dp(c, 999)),
                                on ? lift : round(color(c, R.color.mycel_surface_2), dp(c, 999))));
                        t.setSelected(on);
                    }
                };
        for (int i = 0; i < labels.length; i++) {
            TextView t = text(c, labels[i], Type.META, color(c, R.color.mycel_ink_2));
            t.setTypeface(medium(c));
            t.setGravity(Gravity.CENTER);
            t.setPadding(dp(c, 14), dp(c, 6), dp(c, 14), dp(c, 6));
            t.setMinHeight(dp(c, 28));
            int index = i;
            focusable(t);
            t.setOnClickListener(
                    v -> {
                        if (current[0] == index) return;
                        current[0] = index;
                        paint.run();
                        pick.accept(index);
                    });
            int count = labels.length;
            t.setAccessibilityDelegate(new View.AccessibilityDelegate() {
                @Override
                public void onInitializeAccessibilityNodeInfo(View host, android.view.accessibility.AccessibilityNodeInfo info) {
                    super.onInitializeAccessibilityNodeInfo(host, info);
                    info.setClassName(android.widget.RadioButton.class.getName());
                    info.setCheckable(true);
                    info.setChecked(current[0] == index);
                    info.setCollectionItemInfo(android.view.accessibility.AccessibilityNodeInfo.CollectionItemInfo
                            .obtain(0, 1, index, 1, false, current[0] == index));
                }
            });
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(0, -1, 1);
            if (i > 0) at.setMarginStart(dp(c, 2));
            track.addView(t, at);
            items.add(t);
        }
        track.setAccessibilityDelegate(new View.AccessibilityDelegate() {
            @Override
            public void onInitializeAccessibilityNodeInfo(View host, android.view.accessibility.AccessibilityNodeInfo info) {
                super.onInitializeAccessibilityNodeInfo(host, info);
                info.setCollectionInfo(android.view.accessibility.AccessibilityNodeInfo.CollectionInfo
                        .obtain(1, labels.length, false, android.view.accessibility.AccessibilityNodeInfo.CollectionInfo.SELECTION_MODE_SINGLE));
            }
        });
        paint.run();
        return track;
    }

    // ------------------------------------------------------------------ lists (7.11)

    /** A section: label 13/16 600 ink-3, 16 in, 8 above the group on fill (radius 16). */
    static LinearLayout section(Context c, LinearLayout parent, String label) {
        if (label != null) {
            TextView l = text(c, label, Type.SECTION_LABEL, color(c, R.color.mycel_ink_3));
            l.setPadding(dp(c, 16), 0, dp(c, 16), dp(c, 8));
            heading(l);
            parent.addView(l);
        }
        LinearLayout group = column(c);
        // Groups sit on the white ground as grey 1 (DESIGN.md 2, Light grounds); in dark, fill is raised.
        group.setBackground(round(color(c, R.color.mycel_fill), dp(c, 16)));
        group.setClipToOutline(true);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, -2);
        parent.addView(group, at);
        return group;
    }

    static void footnote(Context c, LinearLayout parent, String value) {
        TextView t = text(c, value, Type.FOOTNOTE, color(c, R.color.mycel_ink_3));
        t.setPadding(dp(c, 16), dp(c, 8), dp(c, 16), 0);
        parent.addView(t);
    }

    static void sectionGap(Context c, LinearLayout parent) {
        parent.addView(new View(c), new LinearLayout.LayoutParams(1, dp(c, 24)));
    }

    /** Accessibility text sizes (font scale 1.5 and up): rows stack their trailing controls. */
    static boolean largeText(Context c) {
        return c.getResources().getConfiguration().fontScale >= 1.5f;
    }

    /**
     * A settings row: at least 52 high, padding 0 x 16, gap 12; optional icon tile 28 (an ink-2
     * glyph on fill, decision 10); label body; value preview ink-2; chevron 16 or a trailing view.
     * A toggle makes the whole row the switch, and at accessibility text sizes it drops below the
     * label. Hairlines are added between rows by {@link #divide}.
     */
    static LinearLayout listRow(
            Context c, int iconRes, String label, String value, View trailing, Runnable click) {
        LinearLayout r = row(c);
        r.setMinimumHeight(dp(c, 52));
        r.setPadding(dp(c, 16), 0, dp(c, 16), 0);
        if (iconRes != 0) {
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(c, 28), dp(c, 28));
            at.setMarginEnd(dp(c, 12));
            r.addView(iconTile(c, iconRes), at);
        }
        TextView l = text(c, label, Type.BODY, color(c, R.color.mycel_ink));
        l.setPadding(0, dp(c, 15), 0, dp(c, 15));
        boolean toggle = trailing instanceof Toggle;
        if (toggle && largeText(c)) {
            // The label takes the full width and the switch sits under it (decision 10).
            r.setGravity(Gravity.TOP);
            LinearLayout stack = column(c);
            l.setPadding(0, dp(c, 12), 0, dp(c, 6));
            stack.addView(l, new LinearLayout.LayoutParams(-1, -2));
            LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(-2, -2);
            under.bottomMargin = dp(c, 12);
            stack.addView(trailing, under);
            r.addView(stack, new LinearLayout.LayoutParams(0, -2, 1));
            if (iconRes != 0) ((LinearLayout.LayoutParams) r.getChildAt(0).getLayoutParams()).topMargin = dp(c, 12);
            ((Toggle) trailing).hostedBy(r);
            r.setContentDescription(label);
            r.setTag(iconRes != 0 ? 56 : 16);
            return r;
        }
        r.addView(l, new LinearLayout.LayoutParams(0, -2, 1));
        if (value != null && !value.isEmpty()) {
            TextView v = oneLine(text(c, value, Type.PREVIEW, color(c, R.color.mycel_ink_2)));
            v.setMaxWidth(dp(c, 180));
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
            at.setMarginStart(dp(c, 12));
            r.addView(v, at);
        }
        // A bare View as trailing means "no chevron, nothing trailing" (action rows).
        if (trailing != null && trailing.getClass() != View.class) {
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-2, -2);
            at.setMarginStart(dp(c, 12));
            r.addView(trailing, at);
        } else if (click != null && trailing == null) {
            ImageView chev = glyph(c, R.drawable.ic_chevron_right, 16, color(c, R.color.mycel_ink_3));
            LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(dp(c, 16), dp(c, 16));
            at.setMarginStart(dp(c, 8));
            r.addView(chev, at);
        }
        if (click != null) {
            r.setBackground(
                    pressed(
                            new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT),
                            new android.graphics.drawable.ColorDrawable(
                                    color(c, R.color.mycel_surface_2))));
            r.setOnClickListener(v -> click.run());
            focusable(r);
        }
        if (toggle) ((Toggle) trailing).hostedBy(r);
        r.setTag(iconRes != 0 ? 56 : 16);
        r.setContentDescription(value == null || value.isEmpty() ? label : label + ", " + value);
        return r;
    }

    /** The 28 icon tile of a list row (DESIGN.md 7.11, decision 10): fill, radius 8, glyph 16 ink-2. */
    static FrameLayout iconTile(Context c, int iconRes) {
        FrameLayout tile = new FrameLayout(c);
        tile.setBackground(round(color(c, R.color.mycel_fill), dp(c, 8)));
        tile.addView(
                glyph(c, iconRes, 16, color(c, R.color.mycel_ink_2)),
                new FrameLayout.LayoutParams(dp(c, 16), dp(c, 16), Gravity.CENTER));
        return tile;
    }

    private static TextView rowLabel(LinearLayout row) {
        for (int i = 0; i < row.getChildCount(); i++) {
            View v = row.getChildAt(i);
            if (v instanceof TextView) return (TextView) v;
            if (v instanceof LinearLayout && ((LinearLayout) v).getChildAt(0) instanceof TextView)
                return (TextView) ((LinearLayout) v).getChildAt(0);
        }
        throw new IllegalArgumentException("A list row has a label");
    }

    /**
     * Gives a {@link #listRow} its detail line (7.11): meta, ink-2, 2 below the label, at most 3
     * lines. The row grows with 10 above and below; the tile and toggle stay centred. Pass null to
     * hide it again.
     */
    static TextView detail(Context c, LinearLayout row, String text) {
        TextView label = rowLabel(row);
        LinearLayout stack;
        TextView line;
        if (label.getParent() == row) {
            int at = row.indexOfChild(label);
            row.removeView(label);
            stack = column(c);
            label.setPadding(0, 0, 0, 0);
            stack.addView(label, new LinearLayout.LayoutParams(-1, -2));
            line = text(c, "", Type.META, color(c, R.color.mycel_ink_2));
            line.setMaxLines(3);
            line.setEllipsize(android.text.TextUtils.TruncateAt.END);
            LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(-1, -2);
            under.topMargin = dp(c, 2);
            stack.addView(line, under);
            row.addView(stack, at, new LinearLayout.LayoutParams(0, -2, 1));
        } else {
            stack = (LinearLayout) label.getParent();
            if (stack.getChildAt(1) instanceof TextView) line = (TextView) stack.getChildAt(1);
            else {
                // A stacked toggle row: the line goes between the label and the switch.
                line = text(c, "", Type.META, color(c, R.color.mycel_ink_2));
                stack.addView(line, 1, new LinearLayout.LayoutParams(-1, -2));
            }
        }
        boolean shown = text != null && !text.isEmpty();
        line.setText(shown ? text : "");
        line.setVisibility(shown ? View.VISIBLE : View.GONE);
        if (!(stack.getChildAt(stack.getChildCount() - 1) instanceof Toggle)) stack.setPadding(0, dp(c, shown ? 10 : 15), 0, dp(c, shown ? 10 : 15));
        row.setContentDescription(shown ? label.getText() + ", " + text : label.getText());
        return line;
    }

    /** An action row (7.11): label in accent, no chevron, no trailing control. */
    static LinearLayout actionRow(Context c, int iconRes, String label, Runnable click) {
        LinearLayout r = listRow(c, iconRes, label, null, new View(c), click);
        rowLabel(r).setTextColor(color(c, R.color.mycel_accent));
        return r;
    }

    /** A list row whose control sits under its label, such as a segmented control. */
    static LinearLayout stackedRow(Context c, int iconRes, String label, View control) {
        LinearLayout r = row(c);
        r.setGravity(Gravity.TOP);
        r.setPadding(dp(c, 16), dp(c, 12), dp(c, 16), dp(c, 14));
        LinearLayout.LayoutParams tileAt = new LinearLayout.LayoutParams(dp(c, 28), dp(c, 28));
        tileAt.setMarginEnd(dp(c, 12));
        r.addView(iconTile(c, iconRes), tileAt);
        LinearLayout stack = column(c);
        TextView l = text(c, label, Type.BODY, color(c, R.color.mycel_ink));
        l.setGravity(Gravity.CENTER_VERTICAL);
        l.setMinHeight(dp(c, 28));
        stack.addView(l, new LinearLayout.LayoutParams(-1, -2));
        // The segmented control draws 32 inside its own 48 touch band.
        LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(-1, -2);
        under.topMargin = dp(c, 2);
        stack.addView(control, under);
        r.addView(stack, new LinearLayout.LayoutParams(0, -2, 1));
        r.setTag(56);
        return r;
    }

    /** Adds the rows to a group with line-soft hairlines inset to the label start. */
    static void divide(Context c, LinearLayout group, List<View> rows) {
        for (int i = 0; i < rows.size(); i++) {
            View r = rows.get(i);
            if (i > 0) {
                View rule = new View(c);
                rule.setBackgroundColor(color(c, R.color.mycel_line_soft));
                LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(-1, hairPx(c));
                Object inset = rows.get(i).getTag();
                at.setMarginStart(dp(c, inset instanceof Integer ? (Integer) inset : 16));
                group.addView(rule, at);
            }
            // Pressed is one step darker than what it sits on: fill-pressed inside a group.
            if (r.hasOnClickListeners())
                r.setBackground(
                        pressed(
                                new android.graphics.drawable.ColorDrawable(Color.TRANSPARENT),
                                new android.graphics.drawable.ColorDrawable(
                                        color(c, R.color.mycel_fill_pressed))));
            group.addView(r, new LinearLayout.LayoutParams(-1, -2));
        }
    }

    /** A quiet or secondary button placed on a fill: its pressed state steps to fill-pressed. */
    static android.widget.Button onFill(android.widget.Button b, int kind) {
        Context c = b.getContext();
        float r = dp(c, 22);
        int down = color(c, R.color.mycel_fill_pressed);
        if (kind == SECONDARY) {
            int line = color(c, R.color.mycel_line);
            b.setBackground(pressed(round(color(c, R.color.mycel_raised), r, dp(c, 1), line), round(down, r, dp(c, 1), line)));
        } else if (kind == QUIET) {
            b.setBackground(pressed(round(Color.TRANSPARENT, r), round(down, r)));
        }
        return b;
    }

    // ------------------------------------------------------------------ brand (7.16, 7.17, 9)

    /** The bare mark (7.17): no tile, ring, shadow or bevel, on every ground. */
    static ImageView mark(Context c) {
        ImageView mark = new ImageView(c);
        mark.setImageResource(R.drawable.mycel_mark);
        mark.setScaleType(ImageView.ScaleType.FIT_CENTER);
        mark.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return mark;
    }

    /**
     * The loader (7.16): the tumble rendered from the 3D mark (design/brand/mark-3d/loader), an
     * animated WebP filling the box. The file is picked by pixel size: the smallest of 48, 96 and
     * 192 at or above the box, else 192. Shown after 400 ms of waiting; {@link #loaderShownAt} says
     * when, for the 600 ms minimum. Reduced motion, and Android 8 (no AnimatedImageDrawable): the
     * front frame, still, its opacity 1 to 0.6 and back over 1.6 s.
     */
    static View loader(Context c, int sizeDp) {
        FrameLayout box = new FrameLayout(c);
        int px = dp(c, sizeDp);
        int raw = px <= 48 ? R.raw.mark_loader_48 : px <= 96 ? R.raw.mark_loader_96 : R.raw.mark_loader_192;
        ImageView mark = new ImageView(c);
        mark.setScaleType(ImageView.ScaleType.FIT_CENTER);
        mark.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        Drawable frames = loaderFrames(c, raw);
        if (frames != null) mark.setImageDrawable(frames);
        else mark.setImageResource(R.drawable.mycel_mark);
        boolean still = reducedMotion(c) || Build.VERSION.SDK_INT < 28 || frames == null;
        box.addView(mark, new FrameLayout.LayoutParams(px, px, Gravity.CENTER));
        play(mark, frames, still);
        box.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        box.setContentDescription("Loading");
        box.setVisibility(View.INVISIBLE);
        box.postDelayed(
                () -> {
                    box.setTag(R.id.mycel_loader_shown, SystemClock.uptimeMillis());
                    box.setVisibility(View.VISIBLE);
                },
                MycelTokens.LOADER_SHOW_AFTER_MS);
        return box;
    }

    /** When the loader became visible (uptime ms), or 0 if it is not showing yet. */
    static long loaderShownAt(View loader) {
        Object at = loader == null ? null : loader.getTag(R.id.mycel_loader_shown);
        return at instanceof Long && loader.isAttachedToWindow() ? (Long) at : 0;
    }

    /** The animated WebP from API 28, its first frame below that; null if it won't decode. */
    private static Drawable loaderFrames(Context c, int raw) {
        try {
            if (Build.VERSION.SDK_INT >= 28)
                return ImageDecoder.decodeDrawable(ImageDecoder.createSource(c.getResources(), raw));
            Bitmap first = BitmapFactory.decodeResource(c.getResources(), raw);
            return first == null ? null : new BitmapDrawable(c.getResources(), first);
        } catch (Exception e) {
            return null;
        }
    }

    /**
     * Runs while attached. The still pulse is driven by the frame clock, not an animator, so it
     * still moves when the animator duration scale is 0 (Remove animations).
     */
    private static void play(ImageView mark, Drawable frames, boolean still) {
        Runnable[] pulse = new Runnable[1];
        long[] from = new long[1];
        pulse[0] =
                () -> {
                    float t = ((SystemClock.uptimeMillis() - from[0]) % MycelTokens.LOADER_REDUCED_MS)
                            / (float) MycelTokens.LOADER_REDUCED_MS;
                    mark.setAlpha(0.8f + 0.2f * (float) Math.cos(2 * Math.PI * t));
                    mark.postOnAnimation(pulse[0]);
                };
        mark.addOnAttachStateChangeListener(
                new View.OnAttachStateChangeListener() {
                    @Override
                    public void onViewAttachedToWindow(View v) {
                        if (still) {
                            from[0] = SystemClock.uptimeMillis();
                            mark.postOnAnimation(pulse[0]);
                        } else if (Build.VERSION.SDK_INT >= 28 && frames instanceof AnimatedImageDrawable) {
                            ((AnimatedImageDrawable) frames).setRepeatCount(AnimatedImageDrawable.REPEAT_INFINITE);
                            ((AnimatedImageDrawable) frames).start();
                        }
                    }

                    @Override
                    public void onViewDetachedFromWindow(View v) {
                        mark.removeCallbacks(pulse[0]);
                        if (Build.VERSION.SDK_INT >= 28 && frames instanceof AnimatedImageDrawable)
                            ((AnimatedImageDrawable) frames).stop();
                    }
                });
    }

    /**
     * The lockup (section 9), H the height of the mark: the bare mark and the outlined wordmark,
     * black on light grounds, white on black and on the dark theme's grounds. No tile. Gap 0.28 H;
     * the wordmark's cap height is centred on the mark.
     */
    static LinearLayout lockup(Context c, int hDp, boolean onBlack) {
        LinearLayout l = new LinearLayout(c);
        l.setOrientation(LinearLayout.HORIZONTAL);
        // A vertical LinearLayout may allocate the full row to its child.
        l.setGravity(Gravity.TOP | Gravity.CENTER_HORIZONTAL);
        int h = dp(c, hDp);
        l.addView(mark(c), new LinearLayout.LayoutParams(h, h));
        // design/brand/wordmark_*.xml: the frame is H tall with the cap height centred.
        ImageView word = new ImageView(c);
        word.setImageResource(
                onBlack || night(c) ? R.drawable.mycel_wordmark_white : R.drawable.mycel_wordmark_black);
        word.setScaleType(ImageView.ScaleType.FIT_XY);
        LinearLayout.LayoutParams at = new LinearLayout.LayoutParams(Math.round(1.49607f * h), h);
        at.leftMargin = Math.round(0.28f * h);
        l.addView(word, at);
        l.setContentDescription("Mycel");
        l.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        return l;
    }

    // ------------------------------------------------------------------ presence

    /** "nearby", "online" or "offline", as the host's presenceOf. */
    static String presenceOf(JSONObject contact) {
        if (contact == null) return null;
        return contact.optBoolean("nearby")
                ? NEARBY
                : contact.optBoolean("online") ? ONLINE : OFFLINE;
    }

    static String presenceLabel(String presence) {
        if (NEARBY.equals(presence)) return "Nearby";
        if (ONLINE.equals(presence)) return "Online";
        if (OFFLINE.equals(presence)) return "Not reachable";
        return "";
    }

    /** Ochre for nearby, sea-glass for online, ink-2 otherwise. */
    static int presenceColor(Context c, String presence) {
        if (NEARBY.equals(presence)) return color(c, R.color.mycel_nearby);
        if (ONLINE.equals(presence)) return color(c, R.color.mycel_online);
        return color(c, R.color.mycel_ink_2);
    }

    /** The other person in a direct chat (never you, never a delivery device). */
    static JSONObject otherMember(JSONObject conversation) {
        JSONArray members = conversation.optJSONArray("members");
        for (int i = 0; members != null && i < members.length(); i++) {
            JSONObject m = members.optJSONObject(i);
            if (m != null && !m.optBoolean("isMe") && !"keeper".equals(m.optString("role")))
                return m;
        }
        return null;
    }

    /** Only a direct chat with a contact has a presence. */
    static String directPresence(JSONObject conversation, JSONArray contacts) {
        if (!conversation.optBoolean("direct")) return null;
        JSONObject other = otherMember(conversation);
        if (other == null) return null;
        String id = other.optString("id");
        for (int i = 0; contacts != null && i < contacts.length(); i++) {
            JSONObject c = contacts.optJSONObject(i);
            if (c != null && id.equals(c.optString("id"))) return presenceOf(c);
        }
        return null;
    }

    // ------------------------------------------------------------------ tones and initials

    /** Strong tones (avatars) and their pale tints (group bubbles), from the generated tokens. */
    static int tone(Context c, String id) {
        return color(c, MycelTokens.TONE_COLORS[MycelTokens.toneIndex(id == null ? "" : id)]);
    }

    static int tint(Context c, String id) {
        return color(c, MycelTokens.TINT_COLORS[MycelTokens.toneIndex(id == null ? "" : id)]);
    }

    /** Initials ink by tone, in the order of MycelTokens.TONE_NAMES: 4.6:1 on its tint. */
    private static final int[] AVATAR_INK = {
        R.color.mycel_avatar_ink_mint,
        R.color.mycel_avatar_ink_slate,
        R.color.mycel_avatar_ink_olive,
        R.color.mycel_avatar_ink_plum,
        R.color.mycel_avatar_ink_clay,
        R.color.mycel_avatar_ink_tide,
    };

    static int avatarInk(Context c, String id) {
        return color(c, AVATAR_INK[MycelTokens.toneIndex(id == null ? "" : id)]);
    }

    /**
     * Up to two initials, as tokens.json's rule, counted in grapheme clusters so an emoji or a
     * CJK character stays whole ("王小" for 王小明, "🌿" for "🌿 Seed swap"). Arabic initials
     * are kept apart with a zero-width non-joiner so the letters don't join.
     */
    static String initials(String name) {
        String n = name == null ? "" : name.trim();
        List<String> words = new ArrayList<>();
        for (String w : n.replaceAll("\\([^)]*\\)", " ").split("[\\s\\u00A0\\u2000-\\u200A\\u202F\\u205F\\u3000]+"))
            if (!w.isEmpty()) words.add(w);
        List<String> lettered = new ArrayList<>();
        for (String w : words) if (Character.isLetter(w.codePointAt(0))) lettered.add(w);
        List<String> parts = lettered.isEmpty() ? words : lettered;
        if (parts.isEmpty()) {
            for (String w : n.split("\\s+")) if (!w.isEmpty()) parts.add(w);
            if (parts.isEmpty()) return "?";
        }
        String first, second;
        if (parts.size() == 1) {
            List<String> g = graphemes(parts.get(0));
            first = g.get(0);
            second = g.size() > 1 && Character.isLetter(g.get(1).codePointAt(0)) ? g.get(1) : "";
        } else {
            first = graphemes(parts.get(0)).get(0);
            second = graphemes(parts.get(parts.size() - 1)).get(0);
        }
        boolean arabic = Character.UnicodeScript.of(first.codePointAt(0)) == Character.UnicodeScript.ARABIC;
        return (first + (arabic && !second.isEmpty() ? "\u200C" : "") + second).toUpperCase(Locale.getDefault());
    }

    private static List<String> graphemes(String word) {
        List<String> out = new ArrayList<>();
        android.icu.text.BreakIterator it = android.icu.text.BreakIterator.getCharacterInstance();
        it.setText(word);
        int start = it.first();
        for (int end = it.next(); end != android.icu.text.BreakIterator.DONE && out.size() < 2; start = end, end = it.next())
            out.add(word.substring(start, end));
        if (out.isEmpty()) out.add(word);
        return out;
    }

    // ------------------------------------------------------------------ avatars (7.2)

    /**
     * Initials size by avatar, fixed (not scaled with the font): 24 to 11, 28 to 11, 32 to 13,
     * 40 to 16, 48 to 18, 64 to 24, 96 to 36. Never under 11 (decision 3).
     */
    static float initialsSize(int size) {
        switch (size) {
            case 24:
            case 28:
                return 11;
            case 32:
                return 13;
            case 40:
                return 16;
            case 48:
                return 18;
            case 64:
                return 24;
            case 96:
                return 36;
            default:
                return Math.max(11, size * 0.375f);
        }
    }

    /** The pale tint circle with its 1 avatar-edge ring inside. */
    static Drawable tintCircle(Context c, String id) {
        return ring(tint(c, id), Math.max(1, dp(c, 1)), color(c, R.color.mycel_avatar_edge));
    }

    /** Initials in avatar-ink, semibold, on the person's pale tint with the edge (decision 3). */
    static TextView face(Context c, String id, String name, int sizeDp, boolean letters) {
        TextView face = new TextView(c);
        if (letters) face.setText(initials(name));
        face.setGravity(Gravity.CENTER);
        face.setTextColor(avatarInk(c, id));
        face.setTypeface(semibold(c));
        face.setIncludeFontPadding(false);
        face.setMaxLines(1);
        face.setTextSize(TypedValue.COMPLEX_UNIT_DIP, initialsSize(sizeDp));
        face.setBackground(tintCircle(c, id));
        return face;
    }

    /**
     * A face with a photo, if there is one: the photo fills the circle and keeps the edge ring on
     * top, so a white photo still has an edge; until it loads, the initials show.
     */
    static FrameLayout photoFace(Context c, String id, String name, JSONObject photo, int sizeDp, boolean letters) {
        FrameLayout box = new FrameLayout(c);
        int px = dp(c, sizeDp);
        box.addView(face(c, id, name, sizeDp, letters), new FrameLayout.LayoutParams(px, px));
        if (photo != null) {
            ImageView image = new ImageView(c);
            image.setScaleType(ImageView.ScaleType.CENTER_CROP);
            image.setOutlineProvider(new android.view.ViewOutlineProvider() {
                @Override
                public void getOutline(View v, android.graphics.Outline o) {
                    o.setOval(0, 0, v.getWidth(), v.getHeight());
                }
            });
            image.setClipToOutline(true);
            image.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
            Bitmap ready = Avatars.cached(photo, px);
            if (ready != null) image.setImageBitmap(ready);
            else {
                image.setVisibility(View.INVISIBLE);
                Avatars.load(c, photo, px, b -> {
                    image.setImageBitmap(b);
                    image.setVisibility(View.VISIBLE);
                });
            }
            box.addView(image, new FrameLayout.LayoutParams(px, px));
            View edge = new View(c);
            edge.setBackground(ring(Color.TRANSPARENT, Math.max(1, dp(c, 1)), color(c, R.color.mycel_avatar_edge)));
            box.addView(edge, new FrameLayout.LayoutParams(px, px));
        }
        box.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return box;
    }

    /**
     * Presence (decision 4): online is a solid dot; nearby a dot with a white centre 0.33 x the
     * dot. Both sit in a 2 ring of the ground colour.
     */
    static Drawable presenceDot(Context c, String presence, int ground) {
        int ringPx = dp(c, 2);
        int fill = presenceColor(c, presence);
        boolean hollow = NEARBY.equals(presence);
        return new Drawable() {
            private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);

            @Override
            public void draw(Canvas canvas) {
                android.graphics.Rect b = getBounds();
                float cx = b.exactCenterX(), cy = b.exactCenterY();
                float outer = Math.min(b.width(), b.height()) / 2f, inner = outer - ringPx;
                p.setColor(ground);
                canvas.drawCircle(cx, cy, outer, p);
                p.setColor(fill);
                canvas.drawCircle(cx, cy, inner, p);
                if (hollow) {
                    p.setColor(Color.WHITE);
                    canvas.drawCircle(cx, cy, inner * 0.33f, p);
                }
            }

            @Override
            public void setAlpha(int alpha) {
                p.setAlpha(alpha);
            }

            @Override
            public void setColorFilter(android.graphics.ColorFilter filter) {
                p.setColorFilter(filter);
            }

            @Override
            public int getOpacity() {
                return android.graphics.PixelFormat.TRANSLUCENT;
            }
        };
    }

    /**
     * A person: their photo or initials, with a presence dot of 0.25 x the avatar and a 2 ring in
     * the ground colour, its ring box at the bottom-end corner. No dot on 24 or 96 avatars.
     */
    static FrameLayout avatar(
            Context c, String id, String name, int sizeDp, String presence, int ground) {
        return avatar(c, id, name, null, sizeDp, presence, ground);
    }

    static FrameLayout avatar(
            Context c, String id, String name, JSONObject photo, int sizeDp, String presence, int ground) {
        FrameLayout box = new FrameLayout(c);
        box.setClipChildren(false);
        box.addView(
                photoFace(c, id, name, photo, sizeDp, true),
                new FrameLayout.LayoutParams(dp(c, sizeDp), dp(c, sizeDp)));
        if ((NEARBY.equals(presence) || ONLINE.equals(presence)) && sizeDp > 24 && sizeDp < 96) {
            View dot = new View(c);
            int ringPx = dp(c, 2);
            int inner = Math.round(dp(c, sizeDp) * 0.25f);
            dot.setBackground(presenceDot(c, presence, ground));
            FrameLayout.LayoutParams at = new FrameLayout.LayoutParams(inner + ringPx * 2, inner + ringPx * 2);
            at.gravity = Gravity.BOTTOM | Gravity.END;
            at.setMarginEnd(-ringPx);
            at.bottomMargin = -ringPx;
            box.addView(dot, at);
        }
        box.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return box;
    }

    /** Someone nearby who hides their name: a pale fill circle with a person glyph. */
    static FrameLayout neutralAvatar(Context c, int sizeDp) {
        FrameLayout box = new FrameLayout(c);
        View face = new View(c);
        face.setBackground(ring(color(c, R.color.mycel_fill), Math.max(1, dp(c, 1)), color(c, R.color.mycel_avatar_edge)));
        box.addView(face, new FrameLayout.LayoutParams(dp(c, sizeDp), dp(c, sizeDp)));
        int g = Math.round(sizeDp * 0.45f);
        box.addView(glyph(c, R.drawable.ic_user_lg, g, color(c, R.color.mycel_ink_2)),
                new FrameLayout.LayoutParams(dp(c, g), dp(c, g), Gravity.CENTER));
        box.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return box;
    }

    private static JSONObject memberById(JSONArray members, String id) {
        for (int i = 0; members != null && i < members.length(); i++) {
            JSONObject m = members.optJSONObject(i);
            if (m != null && id.equals(m.optString("id"))) return m;
        }
        return null;
    }

    /**
     * A chat's avatar: the other person in a direct chat; for a group chat two circles of 0.625 x
     * the slot showing the two most recent senders, the back one top-end and the front one
     * bottom-start with a 2 ring in the ground colour. Below 48 the back circle drops its initials.
     */
    static View chatAvatar(Context c, JSONObject chat, int sizeDp, String presence, int ground) {
        if (chat.optBoolean("selfChat")) {
            ImageView bookmark = glyph(c, R.drawable.ic_bookmark, sizeDp, color(c, R.color.mycel_accent));
            int inset = dp(c, sizeDp * 0.23f);
            bookmark.setPadding(inset, inset, inset, inset);
            bookmark.setBackground(circle(color(c, R.color.mycel_accent_soft)));
            return bookmark;
        }
        List<JSONObject> people = new ArrayList<>();
        JSONArray members = chat.optJSONArray("members");
        JSONObject last = chat.optJSONObject("lastMessage");
        if (last != null && !last.optBoolean("isMine") && !chat.optBoolean("direct")) {
            JSONObject known = memberById(members, last.optString("author"));
            JSONObject m = new JSONObject();
            try {
                m.put("id", last.optString("author")).put("name", last.optString("authorName"));
                if (known != null && Avatars.photoOf(known) != null) m.put("photo", Avatars.photoOf(known));
            } catch (Exception ignored) {
            }
            people.add(m);
        }
        for (int i = 0; members != null && i < members.length(); i++) {
            JSONObject m = members.optJSONObject(i);
            if (m == null || m.optBoolean("isMe") || "keeper".equals(m.optString("role"))) continue;
            boolean seen = false;
            for (JSONObject p : people) if (p.optString("id").equals(m.optString("id"))) seen = true;
            if (!seen) people.add(m);
        }
        if (chat.optBoolean("direct") && !people.isEmpty())
            return avatar(
                    c,
                    people.get(0).optString("id"),
                    people.get(0).optString("name"),
                    Avatars.photoOf(people.get(0)),
                    sizeDp,
                    presence,
                    ground);
        if (people.size() < 2)
            return avatar(c, chat.optString("id"), chat.optString("title"), sizeDp, null, ground);
        int small = Math.round(sizeDp * 0.625f);
        FrameLayout cluster = new FrameLayout(c);
        JSONObject back = people.get(1), front = people.get(0);
        cluster.addView(
                photoFace(c, back.optString("id"), back.optString("name"), Avatars.photoOf(back), small, sizeDp >= 48),
                new FrameLayout.LayoutParams(dp(c, small), dp(c, small), Gravity.TOP | Gravity.END));
        // The front circle sits in a 2 ring of the ground so it reads in front of the back one.
        int ringPx = dp(c, 2);
        FrameLayout frontBox = new FrameLayout(c);
        frontBox.setBackground(circle(ground));
        frontBox.addView(photoFace(c, front.optString("id"), front.optString("name"), Avatars.photoOf(front), small, true),
                new FrameLayout.LayoutParams(dp(c, small), dp(c, small), Gravity.CENTER));
        FrameLayout.LayoutParams at =
                new FrameLayout.LayoutParams(
                        dp(c, small) + ringPx * 2, dp(c, small) + ringPx * 2, Gravity.BOTTOM | Gravity.START);
        at.setMarginStart(-ringPx);
        at.bottomMargin = -ringPx;
        cluster.addView(frontBox, at);
        cluster.setClipChildren(false);
        cluster.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        return cluster;
    }

    /**
     * The Read mark (decision 4): a disc of r 11 in the 24 grid with both ticks of the double
     * check cut out of it at stroke 2.2, round caps, so Read differs from Delivered by shape.
     */
    static final class ReadMark extends Drawable {
        private final Paint fill = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint cut = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final android.graphics.Path ticks = new android.graphics.Path();

        ReadMark(int color) {
            fill.setColor(color);
            cut.setStyle(Paint.Style.STROKE);
            cut.setStrokeCap(Paint.Cap.ROUND);
            cut.setStrokeJoin(Paint.Join.ROUND);
            cut.setStrokeWidth(2.2f);
            cut.setXfermode(new android.graphics.PorterDuffXfermode(android.graphics.PorterDuff.Mode.CLEAR));
            ticks.moveTo(15.5f, 8.5f);
            ticks.lineTo(9f, 15f);
            ticks.lineTo(6f, 12f);
            ticks.moveTo(19f, 10.5f);
            ticks.lineTo(14.5f, 15f);
            ticks.lineTo(13.7f, 14.2f);
        }

        @Override
        public void draw(Canvas canvas) {
            android.graphics.Rect b = getBounds();
            float scale = Math.min(b.width(), b.height()) / 24f;
            int layer = canvas.saveLayer(b.left, b.top, b.right, b.bottom, null);
            canvas.translate(b.left, b.top);
            canvas.scale(scale, scale);
            // Delivery ticks keep the same direction in RTL layouts.
            canvas.drawCircle(12, 12, 11, fill);
            canvas.drawPath(ticks, cut);
            canvas.restoreToCount(layer);
        }

        @Override
        public void setAlpha(int alpha) {
            fill.setAlpha(alpha);
        }

        @Override
        public void setColorFilter(android.graphics.ColorFilter filter) {
            fill.setColorFilter(filter);
        }

        @Override
        public int getOpacity() {
            return android.graphics.PixelFormat.TRANSLUCENT;
        }

        @Override
        public int getIntrinsicWidth() {
            return -1;
        }
    }

    // ------------------------------------------------------------------ badges and pills

    /** Height 20, min width 20, radius full, padding 0 x 6, badge type, tabular. */
    static TextView badge(Context c, String value, int fill, int ink) {
        TextView badge = tabular(text(c, value, Type.BADGE, ink));
        badge.setGravity(Gravity.CENTER);
        badge.setMinWidth(dp(c, 20));
        badge.setMinimumWidth(dp(c, 20));
        badge.setMinHeight(dp(c, 20));
        badge.setPadding(dp(c, 6), 0, dp(c, 6), 0);
        badge.setBackground(round(fill, dp(c, 10)));
        return badge;
    }

    /** "Request" pill: height 20, padding 0 x 8, fill with ink-2 badge text (Paper 08). */
    static TextView pill(Context c, String value) {
        TextView p = badge(c, value, color(c, R.color.mycel_fill), color(c, R.color.mycel_ink_2));
        p.setPadding(dp(c, 8), 0, dp(c, 8), 0);
        return p;
    }

    static String count(int n, int max) {
        return n > max ? max + "+" : String.valueOf(n);
    }

    // ------------------------------------------------------------------ toast (7.15)

    /**
     * Ink pill, at least 44 high, padding 0 x 18 (0 x 6 x 0 x 18 with an action), toast type
     * in accent-ink; the action in the other theme's accent with a 48 target; shadow-pop.
     * Centred, 12 above bottomPx. It stays for the system's recommended time (longer with an
     * action or under accessibility timeouts), and never leaves while it has focus. A new toast
     * replaces the old.
     */
    static void toast(Activity a, String message, String action, Runnable run, int bottomPx) {
        FrameLayout host = a.findViewById(android.R.id.content);
        if (host == null) return;
        View old = host.findViewWithTag("mycel-toast");
        if (old != null) host.removeView(old);
        LinearLayout pill = row(a);
        pill.setTag("mycel-toast");
        pill.setBackground(round(color(a, R.color.mycel_ink), dp(a, 22)));
        pill.setElevation(dp(a, 12));
        pill.setMinimumHeight(dp(a, 44));
        pill.setPadding(dp(a, 18), 0, dp(a, action == null ? 18 : 6), 0);
        TextView words = text(a, message, Type.TOAST, color(a, R.color.mycel_accent_ink));
        words.setMaxLines(largeText(a) ? 4 : 2);
        words.setEllipsize(TextUtils.TruncateAt.END);
        words.setPadding(0, dp(a, 12), 0, dp(a, 12));
        pill.addView(words, new LinearLayout.LayoutParams(0, -2, 1));
        if (action != null) {
            TextView act = text(a, action, Type.TOAST, otherTheme(a, R.color.mycel_accent));
            act.setGravity(Gravity.CENTER);
            act.setMinHeight(dp(a, 48));
            act.setMinWidth(dp(a, 48));
            act.setPadding(dp(a, 12), 0, dp(a, 12), 0);
            focusable(act);
            act.setForeground(focusOnly(a, false));
            act.setOnClickListener(
                    v -> {
                        host.removeView(pill);
                        if (run != null) run.run();
                    });
            pill.addView(act);
        }
        FrameLayout.LayoutParams at =
                new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        at.bottomMargin = bottomPx + dp(a, 12);
        at.leftMargin = at.rightMargin = dp(a, 16);
        pill.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        host.addView(pill, at);
        pill.setAlpha(0f);
        pill.setTranslationY(dp(a, 12));
        pill.animate().alpha(1f).translationY(0).setDuration(DUR_ENTER).setInterpolator(EASE_ENTER);
        int flags = android.view.accessibility.AccessibilityManager.FLAG_CONTENT_TEXT;
        if (action != null) flags |= android.view.accessibility.AccessibilityManager.FLAG_CONTENT_CONTROLS;
        int base = action == null ? 4000 : 6000;
        android.view.accessibility.AccessibilityManager am =
                a.getSystemService(android.view.accessibility.AccessibilityManager.class);
        int wait = Build.VERSION.SDK_INT >= 29 && am != null ? am.getRecommendedTimeoutMillis(base, flags) : base;
        Runnable[] leave = new Runnable[1];
        leave[0] =
                () -> {
                    if (pill.getParent() == null) return;
                    if (pill.hasFocus() || pill.isAccessibilityFocused() || (action != null && pill.getChildAt(1).isAccessibilityFocused())) {
                        pill.postDelayed(leave[0], 1000);
                        return;
                    }
                    pill.animate()
                            .alpha(0f)
                            .setDuration(DUR_EXIT)
                            .setInterpolator(EASE_EXIT)
                            .withEndAction(() -> host.removeView(pill));
                };
        pill.postDelayed(leave[0], wait);
    }

    // ------------------------------------------------------------------ dates

    private static long startOfDay(long t) {
        Calendar day = Calendar.getInstance();
        day.setTimeInMillis(t);
        day.set(Calendar.HOUR_OF_DAY, 0);
        day.set(Calendar.MINUTE, 0);
        day.set(Calendar.SECOND, 0);
        day.set(Calendar.MILLISECOND, 0);
        return day.getTimeInMillis();
    }

    private static long daysAgo(long today, int n) {
        Calendar day = Calendar.getInstance();
        day.setTimeInMillis(today);
        day.add(Calendar.DAY_OF_YEAR, -n);
        return day.getTimeInMillis();
    }

    static boolean sameDay(long a, long b) {
        return startOfDay(a) == startOfDay(b);
    }

    static String clock(Context c, long t) {
        return android.text.format.DateFormat.getTimeFormat(c).format(new Date(t));
    }

    /** The time in a chat row: the clock today, then "Yesterday", the weekday, the date. */
    static String listTime(Context c, long t) {
        long today = startOfDay(System.currentTimeMillis());
        if (t >= today) return clock(c, t);
        if (t >= daysAgo(today, 1)) return "Yesterday";
        if (t >= daysAgo(today, 6))
            return new java.text.SimpleDateFormat("EEE", Locale.getDefault()).format(new Date(t));
        return android.text.format.DateFormat.format(
                        android.text.format.DateFormat.getBestDateTimePattern(
                                Locale.getDefault(), "dMMM"),
                        t)
                .toString();
    }

    /**
     * The day separator (7.5): "Today", "Yesterday", the weekday within the last week, then
     * "3 December", with the year once it is not the current year.
     */
    static String dayLabel(long t) {
        long now = System.currentTimeMillis(), today = startOfDay(now);
        if (t >= today) return "Today";
        if (t >= daysAgo(today, 1)) return "Yesterday";
        if (t >= daysAgo(today, 6))
            return new java.text.SimpleDateFormat("EEEE", Locale.getDefault()).format(new Date(t));
        Calendar then = Calendar.getInstance(), current = Calendar.getInstance();
        then.setTimeInMillis(t);
        current.setTimeInMillis(now);
        String skeleton = then.get(Calendar.YEAR) == current.get(Calendar.YEAR) ? "dMMMM" : "dMMMMy";
        return android.text.format.DateFormat.format(
                        android.text.format.DateFormat.getBestDateTimePattern(
                                Locale.getDefault(), skeleton),
                        t)
                .toString();
    }

    static String duration(long ms) {
        long s = Math.max(0, Math.round(ms / 1000.0));
        return String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60);
    }
}
