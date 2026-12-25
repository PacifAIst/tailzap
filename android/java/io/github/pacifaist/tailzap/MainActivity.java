// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

package io.github.pacifaist.tailzap;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.PictureInPictureParams;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Insets;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.PersistableBundle;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.Settings;
import android.util.Base64;
import android.util.Rational;
import android.view.View;
import android.view.ViewGroup.LayoutParams;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Toast;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;

/**
 * The whole app: a window that shows the page of tailzap, and lets it use what a phone has.
 *
 * <p>The page believes that it comes from the server that introduces the two people. But every file of
 * it comes from inside the app, and nothing else gets in. Only the handshake goes to the server.
 */
@SuppressWarnings("deprecation") // Android 10 and 11 only know the old names of some things.
public final class MainActivity extends Activity {
    /** Where the page lives until someone has chosen a server. Nobody can ever own this address. */
    private static final String NOWHERE = "tailzap.invalid";

    private static final String SERVER = "server";
    private static final int DEVICES = 1;
    private static final int FILES = 2;

    /** What the microphone and the camera are used for. The page has the same numbers, in phone.rs. */
    private static final int NOTHING = 0;
    private static final int CALL = 2;

    private Site site;
    private Saver saver;
    private Sound sound;
    private FrameLayout frame;
    private WebView page;
    /** The server whose page is shown. The browser's own threads read it too. */
    private volatile String shown = NOWHERE;
    private int busy = NOTHING;
    /** Whether the person looks at something else. */
    private boolean away;
    /** The page waits for an answer about the camera, or for files. */
    private PermissionRequest asking;
    private ValueCallback<Uri[]> choosing;
    /** A film from the chat that fills the screen, and how to go back from it. */
    private View film;
    private WebChromeClient.CustomViewCallback filmEnds;
    /** Whether the person wants to see the call without the bars of the phone. */
    private boolean full;
    /** Tells the page how high the bars of the phone are. */
    private String bars = "";
    /** Ends the call. The note about the running call has a button for it. */
    static Runnable hangUp;
    private final Runnable end = new Runnable() {
        @Override
        public void run() {
            tell("document.querySelector('#end').click()");
        }
    };

    // ---- The window -------------------------------------------------------------------------------

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        useWholeScreen(getWindow());
        frame = new FrameLayout(this);
        frame.setBackgroundColor(getColor(R.color.field));
        frame.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override
            public WindowInsets onApplyWindowInsets(View view, WindowInsets insets) {
                makeRoom(insets);
                return Build.VERSION.SDK_INT >= 30 ? WindowInsets.CONSUMED : insets.consumeSystemWindowInsets();
            }
        });
        setContentView(frame);
        if (Build.VERSION.SDK_INT >= 33) {
            OnBackInvokedCallback back = new OnBackInvokedCallback() {
                @Override
                public void onBackInvoked() {
                    back();
                }
            };
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, back);
        }
        saver = new Saver(getContentResolver());
        Shelf.clear(this);
        sound = new Sound(this, new Sound.Listener() {
            @Override
            public void changed(int way, int stream) {
                setVolumeControlStream(stream);
                tell("dispatchEvent(new CustomEvent('tailzap-sound', { detail: " + way + " }))");
            }
        });
        hangUp = end;
        try {
            site = new Site(new Site.Files() {
                @Override
                public InputStream open(String name) throws IOException {
                    return getAssets().open("web/" + name);
                }
            });
            page = browser();
        } catch (IOException | RuntimeException error) {
            // Android is just updating the part that shows pages, or someone has switched it off.
            Toast.makeText(this, Words.get(this, R.string.no_browser), Toast.LENGTH_LONG).show();
            finish();
            return;
        }
        frame.addView(page, LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
        if (!open(getIntent())) show(server(), null);
    }

    private static void useWholeScreen(Window window) {
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
        } else {
            window.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        }
    }

    /** Hides the bars of the phone, or shows them again. With `wide`, the phone has to be held sideways. */
    private void fill(boolean all, boolean wide) {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController bars = getWindow().getInsetsController();
            if (bars != null) {
                bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                if (all) bars.hide(WindowInsets.Type.systemBars());
                else bars.show(WindowInsets.Type.systemBars());
            }
        } else {
            int hidden = View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | (all ? hidden : 0));
        }
        setRequestedOrientation(all && wide ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
    }

    /** The page goes on behind the bars of the phone, but its buttons stay away from them. */
    private void makeRoom(WindowInsets insets) {
        int left, top, right, bottom, keyboard;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets all = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            left = all.left;
            top = all.top;
            right = all.right;
            bottom = all.bottom;
            keyboard = insets.getInsets(WindowInsets.Type.ime()).bottom;
        } else {
            left = insets.getSystemWindowInsetLeft();
            top = insets.getSystemWindowInsetTop();
            right = insets.getSystemWindowInsetRight();
            bottom = insets.getStableInsetBottom();
            keyboard = Math.max(0, insets.getSystemWindowInsetBottom() - bottom);
            if (keyboard > 0) keyboard += bottom;
        }
        // The keyboard makes the page smaller, instead of covering the line that someone writes.
        frame.setPadding(left, 0, right, keyboard);
        if (keyboard > 0) bottom = 0;
        float scale = getResources().getDisplayMetrics().density;
        bars = String.format(Locale.ROOT, "{ const { style } = document.documentElement;"
                + " style.setProperty('--bar-top', '%.1fpx'); style.setProperty('--bar-bottom', '%.1fpx'); }",
                top / scale, bottom / scale);
        tell(bars);
    }

    /** Runs a line of JavaScript in the page. */
    private void tell(String script) {
        if (page != null) page.evaluateJavascript(script, null);
    }

    @Override
    protected void onStart() {
        super.onStart();
        away = false;
    }

    @Override
    protected void onStop() {
        super.onStop();
        away = true;
    }

    @Override
    protected void onDestroy() {
        if (hangUp == end) hangUp = null;
        if (sound != null) sound.stop();
        frame.removeAllViews();
        if (page != null) page.destroy();
        page = null;
        stopService(new Intent(this, CallService.class));
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        back();
    }

    /** The page closes what is open. If there is no page that listens, the app goes to the background. */
    private void back() {
        if (page == null) {
            finish();
            return;
        }
        if (film != null) {
            filmEnds.onCustomViewHidden();
            return;
        }
        String ask = "(dispatchEvent(new Event('tailzap-back')), document.body.dataset.stage)";
        page.evaluateJavascript(ask, new ValueCallback<String>() {
            @Override
            public void onReceiveValue(String stage) {
                if (stage == null || stage.equals("null") || stage.contains("old") || stage.contains("loading")) {
                    moveTaskToBack(true);
                }
            }
        });
    }

    // ---- A small window during a call ---------------------------------------------------------------

    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        if (busy == CALL && choosing == null && asking == null) shrink();
    }

    private boolean shrink() {
        if (!getPackageManager().hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) return false;
        try {
            return enterPictureInPictureMode(
                    new PictureInPictureParams.Builder().setAspectRatio(new Rational(9, 16)).build());
        } catch (IllegalStateException notAllowed) {
            return false;
        }
    }

    @Override
    public void onPictureInPictureModeChanged(boolean small, Configuration configuration) {
        super.onPictureInPictureModeChanged(small, configuration);
        // Someone has closed the small window. Nobody should be seen or heard after that.
        if (!small && away) end.run();
    }

    // ---- Links --------------------------------------------------------------------------------------

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        open(intent);
    }

    /** Opens the link that another app has handed over. Returns whether there was one. */
    private boolean open(Intent intent) {
        if (intent == null || page == null) return false;
        // Android shows the app again after a long time, with the link of a call that is long over.
        if ((intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return false;
        boolean shared = Intent.ACTION_SEND.equals(intent.getAction());
        Link link = Link.find(shared ? intent.getStringExtra(Intent.EXTRA_TEXT) : intent.getDataString());
        if (link == null) {
            if (shared) Toast.makeText(this, Words.get(this, R.string.no_link), Toast.LENGTH_LONG).show();
            return false;
        }
        open(link);
        return true;
    }

    private void open(Link link) {
        // The first link also says which server to use from now on.
        if (server().isEmpty()) keep(link.server);
        show(link.server, link.secret);
    }

    private void show(String server, String secret) {
        shown = server.isEmpty() ? NOWHERE : server;
        page.loadUrl(Link.address(shown, secret));
    }

    /** The chosen server, or nothing. */
    private String server() {
        return getPreferences(MODE_PRIVATE).getString(SERVER, getString(R.string.server));
    }

    private void keep(String server) {
        getPreferences(MODE_PRIVATE).edit().putString(SERVER, server).apply();
    }

    private boolean isOurs(Uri address) {
        return "https".equals(address.getScheme()) && shown.equals(address.getAuthority());
    }

    /** Opens another page, in the person's browser. */
    private void leaveTo(Uri address) {
        if (!"https".equals(address.getScheme()) && !"http".equals(address.getScheme())) return;
        go(new Intent(Intent.ACTION_VIEW, address).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    private void go(Intent intent) {
        try {
            startActivity(intent);
        } catch (ActivityNotFoundException nobody) {
            Toast.makeText(this, Words.get(this, R.string.no_app), Toast.LENGTH_LONG).show();
        }
    }

    // ---- The page -----------------------------------------------------------------------------------

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    private WebView browser() {
        WebView browser = new WebView(this);
        browser.setBackgroundColor(getColor(R.color.field));
        browser.setOverScrollMode(View.OVER_SCROLL_NEVER);
        WebSettings settings = browser.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setSupportMultipleWindows(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setGeolocationEnabled(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        // Large letters, but not so large that a button leaves the screen.
        settings.setTextZoom(Math.min(settings.getTextZoom(), 120));
        browser.setWebViewClient(new Guard());
        browser.setWebChromeClient(new Helper());
        browser.addJavascriptInterface(new Phone(), "tailzapApp");
        WebView.setWebContentsDebuggingEnabled((getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0);
        return browser;
    }

    /** Decides what gets into the page, and what the page may open. */
    private final class Guard extends WebViewClient {
        /**
         * Every file comes from inside the app. Nothing else gets in, not even from the server. There is one
         * exception: our page may ask for the small picture of a film on YouTube. It treats what comes as a
         * picture and as nothing else, and the server can't show a page of its own there.
         */
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            Uri address = request.getUrl();
            boolean ours = isOurs(address) && "GET".equals(request.getMethod());
            if (ours && !request.isForMainFrame() && Site.isFilm(address.getPath())) return null;
            String name = ours ? Site.name(address.getPath()) : null;
            InputStream file = site.open(name);
            if (file == null) {
                return new WebResourceResponse("text/plain", "utf-8", 404, "Not Found",
                        Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
            }
            String kind = Site.kind(name);
            return new WebResourceResponse(kind, Site.isText(kind) ? "utf-8" : null, 200, "OK", site.headers, file);
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            if (isOurs(request.getUrl()) && Site.isPage(request.getUrl().getPath())) return false;
            leaveTo(request.getUrl());
            return true;
        }

        @Override
        public void onPageFinished(WebView view, String address) {
            tell(bars);
        }

        /** The page has crashed, or Android needed its memory. A new one takes its place. */
        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            use(NOTHING);
            frame.removeView(view);
            view.destroy();
            page = browser();
            frame.addView(page, LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
            show(server(), null);
            return true;
        }
    }

    /** Asks the person when the page needs something. */
    private final class Helper extends WebChromeClient {
        @Override
        public void onPermissionRequest(PermissionRequest request) {
            List<String> missing = new ArrayList<>();
            boolean fine = isOurs(request.getOrigin());
            for (String device : request.getResources()) {
                String permission = permission(device);
                if (permission == null) fine = false;
                else if (!isAllowed(permission)) missing.add(permission);
            }
            if (!fine) {
                request.deny();
            } else if (missing.isEmpty()) {
                request.grant(request.getResources());
            } else {
                asking = request;
                requestPermissions(missing.toArray(new String[0]), DEVICES);
            }
        }

        @Override
        public void onPermissionRequestCanceled(PermissionRequest request) {
            asking = null;
        }

        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> answer, FileChooserParams wish) {
            if (choosing != null) choosing.onReceiveValue(null);
            choosing = answer;
            // The page asks for one picture of a QR code, or for any files to send.
            String[] kinds = wish.getAcceptTypes();
            boolean picture = kinds != null && kinds.length == 1 && "image/*".equals(kinds[0]);
            Intent intent = new Intent(Intent.ACTION_GET_CONTENT)
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(picture ? "image/*" : "*/*")
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, wish.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
            try {
                startActivityForResult(intent, FILES);
                return true;
            } catch (ActivityNotFoundException nobody) {
                choosing = null;
                return false;
            }
        }

        /** Someone wants to see a film from the chat on the whole screen. */
        @Override
        public void onShowCustomView(View view, CustomViewCallback ends) {
            if (film != null) {
                ends.onCustomViewHidden();
                return;
            }
            film = view;
            filmEnds = ends;
            view.setBackgroundColor(0xff000000);
            frame.addView(view, LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
            fill(true, false);
        }

        @Override
        public void onHideCustomView() {
            frame.removeView(film);
            film = null;
            filmEnds = null;
            fill(full, false);
        }

        /** Without this, Android shows a grey triangle in place of a picture that is still to come. */
        @Override
        public Bitmap getDefaultVideoPoster() {
            return Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888);
        }
    }

    private static String permission(String device) {
        switch (device) {
            case PermissionRequest.RESOURCE_VIDEO_CAPTURE: return Manifest.permission.CAMERA;
            case PermissionRequest.RESOURCE_AUDIO_CAPTURE: return Manifest.permission.RECORD_AUDIO;
            default: return null;
        }
    }

    private boolean isAllowed(String permission) {
        return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        PermissionRequest request = asking;
        asking = null;
        if (code != DEVICES || request == null) return;
        for (String device : request.getResources()) {
            if (!isAllowed(permission(device))) {
                request.deny();
                return;
            }
        }
        request.grant(request.getResources());
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (code != FILES || choosing == null) return;
        List<Uri> files = new ArrayList<>();
        if (result == RESULT_OK && data != null) {
            ClipData many = data.getClipData();
            for (int at = 0; many != null && at < many.getItemCount(); at++) files.add(many.getItemAt(at).getUri());
            if (many == null && data.getData() != null) files.add(data.getData());
        }
        choosing.onReceiveValue(files.isEmpty() ? null : files.toArray(new Uri[0]));
        choosing = null;
    }

    /** While someone waits or talks, the screen stays on, and the app goes on in the background. */
    private void use(int now) {
        boolean theyCame = now == CALL && busy != CALL && away;
        busy = now;
        Intent service = new Intent(this, CallService.class).putExtra(CallService.TOGETHER, now == CALL);
        if (now == NOTHING) {
            getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            stopService(service);
        } else {
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            try {
                startService(service);
            } catch (IllegalStateException tooLate) {
                // The app is in the background already. Then the call only goes on while it can be seen.
            }
        }
        if (now == CALL) {
            sound.start();
        } else {
            sound.stop();
            setVolumeControlStream(AudioManager.USE_DEFAULT_STREAM_TYPE);
        }
        if (theyCame) call(R.string.they_came);
    }

    /** Someone wants this person, who may look at something else. */
    private void call(int words) {
        Vibrator motor = getSystemService(Vibrator.class);
        if (motor != null) motor.vibrate(VibrationEffect.createWaveform(new long[] {0, 70, 60, 110, 60, 200}, -1));
        if (away) Toast.makeText(this, Words.get(this, words), Toast.LENGTH_LONG).show();
    }

    /**
     * What the page may ask of the phone. It is the object "tailzapApp" there. Android calls all of this
     * on a thread of its own, so most of it has to be handed over to the window's thread.
     */
    private final class Phone {
        @JavascriptInterface
        public String server() {
            return MainActivity.this.server();
        }

        /** Returns false if what the person has typed is not an address. */
        @JavascriptInterface
        public boolean useServer(String typed) {
            final String server = Link.server(typed);
            if (server == null) return false;
            keep(server);
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    show(server, null);
                }
            });
            return true;
        }

        /** The language that the person has chosen, on whatever server's page that was. */
        @JavascriptInterface
        public String language() {
            return Words.language(MainActivity.this);
        }

        @JavascriptInterface
        public void speak(String language) {
            Words.speak(MainActivity.this, language);
        }

        /** Opens a link that the person has pasted. Returns false if there is none in it. */
        @JavascriptInterface
        public boolean open(String text) {
            final Link link = Link.find(text);
            if (link == null) return false;
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    MainActivity.this.open(link);
                }
            });
            return true;
        }

        @JavascriptInterface
        public void share(String text) {
            Intent message = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text);
            goLater(Intent.createChooser(message, null));
        }

        /** Where the person can allow the camera after having said no. */
        @JavascriptInterface
        public void permissions() {
            Uri us = Uri.fromParts("package", getPackageName(), null);
            goLater(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, us));
        }

        private void goLater(final Intent intent) {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    go(intent);
                }
            });
        }

        /** Shares the picture of a QR code, or copies it. */
        @JavascriptInterface
        public boolean qr(String base64, boolean share) {
            Uri picture;
            try {
                picture = Shelf.put(MainActivity.this, Base64.decode(base64, Base64.DEFAULT));
            } catch (IOException | IllegalArgumentException failed) {
                return false;
            }
            ClipData clip = ClipData.newUri(getContentResolver(), "tailzap", picture);
            if (share) {
                Intent message = new Intent(Intent.ACTION_SEND).setType("image/png")
                        .putExtra(Intent.EXTRA_STREAM, picture).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                message.setClipData(clip);
                goLater(Intent.createChooser(message, null));
            } else {
                copy(clip);
            }
            return true;
        }

        @JavascriptInterface
        public void copy(String text) {
            copy(ClipData.newPlainText("tailzap", text));
        }

        private void copy(final ClipData clip) {
            if (Build.VERSION.SDK_INT >= 33) {
                // The link holds a secret, so Android should not show it on the screen.
                PersistableBundle extras = new PersistableBundle();
                extras.putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true);
                clip.getDescription().setExtras(extras);
            }
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    getSystemService(ClipboardManager.class).setPrimaryClip(clip);
                }
            });
        }

        /** What the person has copied. Android tells them that this app has looked. */
        @JavascriptInterface
        public String paste() {
            FutureTask<String> look = new FutureTask<>(new Callable<String>() {
                @Override
                public String call() {
                    ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
                    if (clip == null || clip.getItemCount() == 0) return "";
                    CharSequence text = clip.getItemAt(0).coerceToText(MainActivity.this);
                    return text == null ? "" : text.toString();
                }
            });
            runOnUiThread(look);
            try {
                return look.get(2, TimeUnit.SECONDS);
            } catch (InterruptedException | ExecutionException | TimeoutException failed) {
                return "";
            }
        }

        /** Uses the whole screen for the call, or stops that. */
        @JavascriptInterface
        public void full(final boolean on, final boolean wide) {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    full = on;
                    fill(on, wide);
                }
            });
        }

        /** Lets the other person's voice come out somewhere else. */
        @JavascriptInterface
        public void speaker() {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    sound.next();
                }
            });
        }

        /** See the numbers at the top. */
        @JavascriptInterface
        public void busy(final int now) {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    use(now);
                }
            });
        }

        @JavascriptInterface
        public void zap() {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    call(R.string.zapped);
                }
            });
        }

        /** The person wants to go away from here: a call becomes small, everything else disappears. */
        @JavascriptInterface
        public void shrink() {
            runOnUiThread(new Runnable() {
                @Override
                public void run() {
                    if (busy != CALL || !MainActivity.this.shrink()) moveTaskToBack(true);
                }
            });
        }

        /** Starts to save a file. Returns its number, or -1 if that is not possible. */
        @JavascriptInterface
        public int begin(String name, double size) {
            return saver.begin(name, false);
        }

        /** The same for a picture that belongs to the other pictures of the phone. */
        @JavascriptInterface
        public int picture(String name) {
            return saver.begin(name, true);
        }

        @JavascriptInterface
        public boolean write(int file, String base64) {
            return saver.write(file, base64);
        }

        @JavascriptInterface
        public boolean end(int file) {
            return saver.end(file);
        }
    }
}
