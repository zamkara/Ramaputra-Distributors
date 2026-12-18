package id.co.ramaputra.dms;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.DownloadManager;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.PowerManager;
import android.provider.MediaStore;
import android.provider.Settings;
import android.util.Base64;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Toast;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

public final class MainActivity extends Activity {
    private static final String HOME = BuildConfig.HOME;
    private static final String HOST = BuildConfig.HOST;
    private static final String FAMILY = familyOf(HOST); // the apps beside the website
    private static final int REQ_FILE = 1;
    private static final int REQ_GEO = 2;
    private static final int REQ_PUSH = 3;
    private static final String OFFLINE_HTML =
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>"
            + "<style>:root{color-scheme:light dark;--bg:#fff;--fg:#171717;--btn-bg:#171717;--btn-fg:#fff}"
            + "@media(prefers-color-scheme:dark){:root{--bg:#171717;--fg:#e6e6e6;--btn-bg:#e6e6e6;--btn-fg:#171717}}"
            + "body{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--fg);"
            + "font:15px/1.5 system-ui,sans-serif;text-align:center;padding:24px}"
            + "button{margin-top:16px;padding:10px 20px;border:0;border-radius:8px;font:inherit;font-weight:500;"
            + "background:var(--btn-bg);color:var(--btn-fg);cursor:pointer;-webkit-tap-highlight-color:transparent;"
            + "outline:none}button:active{opacity:.8}</style>"
            + "<div><strong>Unable to connect</strong><p>Check your internet connection and try again.</p>"
            + "<button onclick=\"location.replace('" + HOME + "')\">Reload</button></div>";

    private WebView webView;
    private View statusBackdrop;
    private View navigationBackdrop;
    private int statusColor = Color.rgb(23, 23, 23);
    private int navigationColor = statusColor;
    private String barScript;
    private ValueCallback<Uri[]> fileCallback;
    private String geoOrigin;
    private GeolocationPermissions.Callback geoCallback;
    /** The page's connect calls waiting for the system's permission dialog. */
    private final List<Long> pushWaiting = new ArrayList<>();
    private boolean pushPrompting;

    @SuppressLint({"SetJavaScriptEnabled", "JavascriptInterface"})
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if ((getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                != Configuration.UI_MODE_NIGHT_YES) {
            statusColor = Color.WHITE;
            navigationColor = Color.WHITE;
        }
        if (Build.VERSION.SDK_INT >= 29) getWindow().setNavigationBarContrastEnforced(false);

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(statusColor);
        webView = new WebView(this);
        webView.setBackgroundColor(statusColor);
        root.addView(webView, new FrameLayout.LayoutParams(-1, -1));
        statusBackdrop = new View(this);
        navigationBackdrop = new View(this);
        root.addView(statusBackdrop, new FrameLayout.LayoutParams(-1, 0, Gravity.TOP));
        root.addView(navigationBackdrop, new FrameLayout.LayoutParams(-1, 0, Gravity.BOTTOM));
        setContentView(root);

        if (Build.VERSION.SDK_INT >= 35) {
            root.setOnApplyWindowInsetsListener((view, insets) -> {
                int top = insets.getInsets(WindowInsets.Type.statusBars()).top;
                int bottom = insets.getInsets(WindowInsets.Type.navigationBars()).bottom;
                int keyboard = insets.getInsets(WindowInsets.Type.ime()).bottom;
                FrameLayout.LayoutParams page = (FrameLayout.LayoutParams) webView.getLayoutParams();
                page.topMargin = top;
                page.bottomMargin = Math.max(bottom, keyboard);
                webView.setLayoutParams(page);
                FrameLayout.LayoutParams status = (FrameLayout.LayoutParams) statusBackdrop.getLayoutParams();
                status.height = top;
                statusBackdrop.setLayoutParams(status);
                FrameLayout.LayoutParams navigation = (FrameLayout.LayoutParams) navigationBackdrop.getLayoutParams();
                navigation.height = bottom;
                navigationBackdrop.setLayoutParams(navigation);
                return insets;
            });
            root.requestApplyInsets();
        }
        applyBarColors();

        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setGeolocationEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        webView.addJavascriptInterface(new SystemBarsBridge(), "AndroidSystemBars");
        webView.addJavascriptInterface(new DownloadBridge(), "AndroidDownload");
        webView.addJavascriptInterface(new PushBridge(), "NativePush");
        webView.addJavascriptInterface(new ShareBridge(), "NativeShare");
        try (InputStream input = getAssets().open("system-bars.js")) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            byte[] chunk = new byte[4096];
            int count;
            while ((count = input.read(chunk)) != -1) bytes.write(chunk, 0, count);
            barScript = new String(bytes.toByteArray(), StandardCharsets.UTF_8);
        } catch (Exception ignored) {
            barScript = null;
        }
        webView.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                if (isFirstParty(uri) || isInApp(uri) || inFamily(FAMILY, uri.getScheme(), uri.getHost(), uri.getPort())) return false;
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, uri));
                } catch (ActivityNotFoundException ignored) {
                    // Ignore unsupported schemes.
                }
                return true;
            }

            @Override public void onPageCommitVisible(WebView view, String url) {
                injectBarScript(view, url);
            }

            @Override public void onPageFinished(WebView view, String url) {
                injectBarScript(view, url);
            }

            @Override public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (request.isForMainFrame()) {
                    int base = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                            == Configuration.UI_MODE_NIGHT_YES ? Color.rgb(23, 23, 23) : Color.WHITE;
                    statusColor = base;
                    navigationColor = base;
                    applyBarColors();
                    view.loadDataWithBaseURL(HOME, OFFLINE_HTML, "text/html", "utf-8", null);
                }
            }

            @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                if (view == webView) {
                    webView = null;
                    view.destroy();
                    recreate();
                    return true;
                }
                return false;
            }
        });
        webView.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(
                    WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (fileCallback != null) fileCallback.onReceiveValue(null);
                fileCallback = callback;
                try {
                    Intent pick = params.createIntent();
                    if (params.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE) {
                        pick.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
                    }
                    startActivityForResult(pick, REQ_FILE);
                    return true;
                } catch (ActivityNotFoundException ignored) {
                    fileCallback = null;
                    return false;
                }
            }

            @Override public void onGeolocationPermissionsShowPrompt(
                    String origin, GeolocationPermissions.Callback callback) {
                if (!isFirstParty(Uri.parse(origin))) {
                    callback.invoke(origin, false, false);
                    return;
                }
                if (hasLocationPermission()) {
                    callback.invoke(origin, true, false);
                    return;
                }
                if (geoCallback != null) geoCallback.invoke(geoOrigin, false, false);
                geoOrigin = origin;
                geoCallback = callback;
                requestPermissions(new String[]{
                        Manifest.permission.ACCESS_FINE_LOCATION,
                        Manifest.permission.ACCESS_COARSE_LOCATION
                }, REQ_GEO);
            }
        });
        webView.setDownloadListener((url, userAgent, contentDisposition, mimeType, contentLength) -> {
            String fileName = URLUtil.guessFileName(url, contentDisposition, mimeType);
            if (url.startsWith("blob:")) {
                String js = "fetch(" + JSONObject.quote(url) + ").then(r=>r.blob()).then(b=>{"
                        + "const fr=new FileReader();"
                        + "fr.onloadend=()=>AndroidDownload.save(fr.result,"
                        + JSONObject.quote(fileName) + "," + JSONObject.quote(mimeType != null ? mimeType : "") + ");"
                        + "fr.readAsDataURL(b);});";
                webView.evaluateJavascript(js, null);
                return;
            }
            if (url.startsWith("data:")) {
                saveDataUrl(url, fileName, mimeType);
                return;
            }
            if (!url.startsWith("https://") && !url.startsWith("http://")) return;
            DownloadManager dm = (DownloadManager) getSystemService(DOWNLOAD_SERVICE);
            if (dm == null) return;
            DownloadManager.Request req = new DownloadManager.Request(Uri.parse(url));
            String cookie = CookieManager.getInstance().getCookie(url);
            if (cookie != null) req.addRequestHeader("Cookie", cookie);
            if (userAgent != null) req.addRequestHeader("User-Agent", userAgent);
            req.setMimeType(mimeType);
            req.setTitle(fileName);
            req.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
            req.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, fileName);
            dm.enqueue(req);
        });
        String tapped = state == null ? opened(getIntent()) : null;
        if (tapped != null) webView.loadUrl(tapped);
        else if (state == null || webView.restoreState(state) == null) webView.loadUrl(HOME);
        askForNotifications();
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                    () -> { if (webView != null && webView.canGoBack()) webView.goBack(); else finish(); }
            );
        }
    }

    private boolean hasLocationPermission() {
        return checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED
                || checkSelfPermission(Manifest.permission.ACCESS_COARSE_LOCATION) == PackageManager.PERMISSION_GRANTED;
    }

    @Override protected void onActivityResult(int req, int res, Intent data) {
        if (req == REQ_FILE && fileCallback != null) {
            fileCallback.onReceiveValue(pickedFiles(res, data));
            fileCallback = null;
            return;
        }
        super.onActivityResult(req, res, data);
    }

    /**
     * The files the picker answered. An input that takes several gets them in the clip data, which
     * parseResult does not read: without this it receives nothing.
     */
    private static Uri[] pickedFiles(int res, Intent data) {
        ClipData clip = res == RESULT_OK && data != null ? data.getClipData() : null;
        if (clip == null || clip.getItemCount() == 0) {
            return WebChromeClient.FileChooserParams.parseResult(res, data);
        }
        Uri[] files = new Uri[clip.getItemCount()];
        for (int i = 0; i < files.length; i++) files[i] = clip.getItemAt(i).getUri();
        return files;
    }

    /** A notification tapped, or a link opened, while the app is running (singleTop). */
    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        String tapped = opened(intent);
        if (tapped != null && webView != null) webView.loadUrl(tapped);
    }

    @Override public void onRequestPermissionsResult(int req, String[] permissions, int[] results) {
        if (req == REQ_PUSH) {
            pushPrompting = false;
            for (long request : pushWaiting) answerPush(request);
            pushWaiting.clear();
            return;
        }
        if (req == REQ_GEO && geoCallback != null) {
            geoCallback.invoke(geoOrigin, hasLocationPermission(), false);
            geoOrigin = null;
            geoCallback = null;
            return;
        }
        super.onRequestPermissionsResult(req, permissions, results);
    }

    private boolean isFirstParty(Uri uri) {
        return uri != null && "https".equals(uri.getScheme()) && HOST.equals(uri.getHost());
    }

    // family:begin (tests/FamilyCheck.java runs these two as they are)
    /**
     * The apps beside the website (the ones its Home lists) live under the website's own domain, one label up from its
     * host, and open in the app with none of the bridges and permissions only the website's own host has. That domain:
     * the host less its first label; null under four labels, as dropping one could leave a public suffix and keep every
     * site under it in the app.
     */
    static String familyOf(String host) {
        int dots = 0;
        for (int i = 0; i < host.length(); i++) if (host.charAt(i) == '.') dots++;
        return dots >= 3 ? host.substring(host.indexOf('.') + 1).toLowerCase(Locale.ROOT) : null;
    }

    /** Whether this page is the family's own: https on the default port, at the domain or under it. */
    static boolean inFamily(String family, String scheme, String host, int port) {
        return family != null && host != null && "https".equals(scheme) && (port == -1 || port == 443)
                && (host.equals(family) || host.endsWith("." + family));
    }
    // family:end

    /**
     * An address opened in the app, not the browser (RPD_IN_APP_URLS, such as the HRMS sign-in): its host, and its
     * path or one below it. The website's bridges stay the website's (onWebsite).
     */
    private static boolean isInApp(Uri uri) {
        if (uri == null || !"https".equals(uri.getScheme()) || uri.getHost() == null || uri.getPort() != -1) return false;
        String path = uri.getPath() == null ? "" : uri.getPath();
        for (String entry : BuildConfig.IN_APP) {
            int slash = entry.indexOf('/');
            String host = slash < 0 ? entry : entry.substring(0, slash);
            String prefix = slash < 0 ? "" : entry.substring(slash);
            if (host.equals(uri.getHost()) && (prefix.isEmpty() || path.equals(prefix) || path.startsWith(prefix + "/"))) return true;
        }
        return false;
    }

    /** The page an intent opens: a tapped notification's, or a link to the website or an in-app address. */
    private String opened(Intent intent) {
        String tapped = Push.page(intent);
        if (tapped != null) return tapped;
        Uri link = intent == null || !Intent.ACTION_VIEW.equals(intent.getAction()) ? null : intent.getData();
        return link != null && (isFirstParty(link) || isInApp(link)) ? link.toString() : null;
    }

    /** Whether a bridge's message comes while the website itself is shown. */
    private boolean onWebsite() {
        String url = webView == null ? null : webView.getUrl();
        return url != null && isFirstParty(Uri.parse(url));
    }

    private void injectBarScript(WebView view, String url) {
        if (barScript != null && url != null && isFirstParty(Uri.parse(url))) {
            view.evaluateJavascript(barScript, null);
        }
    }

    @SuppressWarnings("deprecation")
    private void applyBarColors() {
        if (Build.VERSION.SDK_INT < 35) {
            getWindow().setStatusBarColor(statusColor);
            getWindow().setNavigationBarColor(navigationColor);
        }
        statusBackdrop.setBackgroundColor(statusColor);
        navigationBackdrop.setBackgroundColor(navigationColor);
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                int appearance = 0;
                if (isLight(statusColor)) appearance |= WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS;
                if (isLight(navigationColor)) appearance |= WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                controller.setSystemBarsAppearance(
                        appearance,
                        WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                );
            }
        } else {
            int flags = getWindow().getDecorView().getSystemUiVisibility();
            flags &= ~(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
            if (isLight(statusColor)) flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
            if (isLight(navigationColor)) flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
            getWindow().getDecorView().setSystemUiVisibility(flags);
        }
    }

    private boolean isLight(int color) {
        return (0.2126 * Color.red(color) + 0.7152 * Color.green(color) + 0.0722 * Color.blue(color)) >= 128;
    }

    private final class SystemBarsBridge {
        @JavascriptInterface public void postMessage(String message) {
            runOnUiThread(() -> {
                if (!onWebsite()) return;
                try {
                    JSONObject colors = new JSONObject(message);
                    statusColor = Color.parseColor(colors.getString("status"));
                    navigationColor = Color.parseColor(colors.getString("navigation"));
                    applyBarColors();
                } catch (Exception ignored) {
                    // Keep the last valid colors while the page changes.
                }
            });
        }
    }

    private final class DownloadBridge {
        @JavascriptInterface public void save(String dataUrl, String fileName, String mimeType) {
            runOnUiThread(() -> {
                if (!onWebsite()) return;
                saveDataUrl(dataUrl, fileName, mimeType);
            });
        }
    }

    /** The website's share: the WebView has no navigator.share, so the system's own share sheet. */
    private final class ShareBridge {
        @JavascriptInterface public void postMessage(String message) {
            runOnUiThread(() -> {
                if (!onWebsite()) return;
                try {
                    JSONObject shared = new JSONObject(message);
                    String title = shared.getString("title");
                    Intent send = new Intent(Intent.ACTION_SEND)
                            .setType("text/plain")
                            .putExtra(Intent.EXTRA_SUBJECT, title)
                            .putExtra(Intent.EXTRA_TEXT, title + "\n" + shared.getString("url"));
                    startActivity(Intent.createChooser(send, null));
                } catch (Exception ignored) {
                    // An unreadable message, or no app to share with.
                }
            });
        }
    }

    /** The system's own permission dialog, once, as soon as the app opens (Android 13 and later). */
    private void askForNotifications() {
        Push.createChannel(this);
        if (Build.VERSION.SDK_INT < 33 || Push.asked(this)
                || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) {
            return;
        }
        Push.markAsked(this);
        pushPrompting = true;
        requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, REQ_PUSH);
    }

    /** The website's side (its app/composables/usePush.ts): connect once signed in, keep the device token, disconnect. */
    private final class PushBridge {
        @JavascriptInterface public void postMessage(String message) {
            runOnUiThread(() -> {
                if (!onWebsite()) return;
                try {
                    handlePush(new JSONObject(message));
                } catch (Exception ignored) {
                    // An unreadable message asks for nothing.
                }
            });
        }
    }

    private void handlePush(JSONObject message) throws org.json.JSONException {
        switch (message.getString("action")) {
            case "connect":
                if (pushPrompting) pushWaiting.add(message.getLong("request"));
                else answerPush(message.getLong("request"));
                break;
            case "save":
                Push.save(this, message.getLong("account"), message.getString("token"), message.getLong("latestId"));
                break;
            case "disconnect":
                Push.clear(this);
                break;
            case "status":
                answerPush(message.getLong("request"));
                break;
            case "settings":
                startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                        .putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()));
                break;
            case "test":
                Push.test(this, message.getString("title"), message.getString("body"));
                break;
            case "update-check":
                answerUpdate(message.getLong("request"), false);
                break;
            case "update-install":
                answerUpdate(message.getLong("request"), true);
                break;
            case "app":
                // The app's own settings page: unused-app pausing and battery use are both there.
                startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.fromParts("package", getPackageName(), null)));
                break;
            default:
                break;
        }
    }

    /** The website's update dialog (app/composables/useAppUpdate.ts) asks; the work is off the main thread (Update.java). */
    private void answerUpdate(long request, boolean install) {
        new Thread(() -> {
            JSONObject update = install ? Update.install(getApplicationContext()) : Update.check();
            runOnUiThread(() -> {
                if (webView == null) return;
                try {
                    JSONObject answer = new JSONObject().put("request", request).put("update", update);
                    webView.evaluateJavascript(
                            "window.dispatchEvent(new CustomEvent('rpd-push',{detail:" + answer + "}))", null);
                } catch (org.json.JSONException ignored) {
                    // These values always serialise.
                }
            });
        }, "update").start();
    }

    private void answerPush(long request) {
        if (webView == null) return;
        try {
            JSONObject answer = new JSONObject()
                    .put("request", request)
                    .put("permission", Push.allowed(this) ? "granted" : "denied")
                    .put("installationId", Push.installationId(this))
                    // This app answers "status", "settings" and "test" (an older one answers none of them).
                    .put("tools", true)
                    // A WebView page cannot ask whether the location is allowed.
                    .put("location", hasLocationPermission() ? "granted" : "prompt")
                    // What lets the periodic notification check run: no battery limit, and no pausing while unused.
                    .put("battery", getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(getPackageName())
                            ? "free" : "limited");
            if (Build.VERSION.SDK_INT >= 30) {
                answer.put("pause", getPackageManager().isAutoRevokeWhitelisted() ? "off" : "on");
            }
            webView.evaluateJavascript(
                    "window.dispatchEvent(new CustomEvent('rpd-push',{detail:" + answer + "}))", null);
        } catch (org.json.JSONException ignored) {
            // These values always serialise.
        }
    }

    private void saveDataUrl(String dataUrl, String rawName, String mimeType) {
        if (dataUrl == null) return;
        int comma = dataUrl.indexOf(',');
        if (comma < 0) return;
        String meta = dataUrl.substring(0, comma);
        String payload = dataUrl.substring(comma + 1);
        String safeName = (rawName == null || rawName.isEmpty() ? "download" : rawName)
                .replace('/', '_').replace('\\', '_');
        String resolvedMime = (mimeType != null && !mimeType.isEmpty()) ? mimeType : "application/octet-stream";
        new Thread(() -> {
            try {
                byte[] bytes = meta.contains(";base64")
                        ? Base64.decode(payload, Base64.DEFAULT)
                        : Uri.decode(payload).getBytes(StandardCharsets.UTF_8);
                if (Build.VERSION.SDK_INT >= 29) {
                    ContentValues values = new ContentValues();
                    values.put(MediaStore.Downloads.DISPLAY_NAME, safeName);
                    values.put(MediaStore.Downloads.MIME_TYPE, resolvedMime);
                    values.put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS);
                    Uri uri = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
                    if (uri == null) return;
                    try (OutputStream out = getContentResolver().openOutputStream(uri)) {
                        if (out != null) out.write(bytes);
                    }
                } else {
                    File dir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS);
                    if (dir == null) return;
                    try (OutputStream out = new FileOutputStream(new File(dir, safeName))) {
                        out.write(bytes);
                    }
                }
                runOnUiThread(() -> Toast.makeText(this, "Saved: " + safeName, Toast.LENGTH_SHORT).show());
            } catch (Exception ignored) {
                runOnUiThread(() -> Toast.makeText(this, "Failed to save file", Toast.LENGTH_SHORT).show());
            }
        }).start();
    }

    @Override protected void onResume() {
        super.onResume();
        if (webView != null) webView.onResume();
    }

    @Override protected void onPause() {
        CookieManager.getInstance().flush();
        if (webView != null) webView.onPause();
        super.onPause();
    }

    @SuppressWarnings("deprecation")
    @Override public void onBackPressed() {
        if (webView != null && webView.canGoBack()) webView.goBack();
        else super.onBackPressed();
    }

    @Override protected void onSaveInstanceState(Bundle out) {
        if (webView != null) webView.saveState(out);
        super.onSaveInstanceState(out);
    }

    @Override protected void onDestroy() {
        if (fileCallback != null) {
            fileCallback.onReceiveValue(null);
            fileCallback = null;
        }
        if (geoCallback != null) {
            geoCallback.invoke(geoOrigin, false, false);
            geoOrigin = null;
            geoCallback = null;
        }
        if (webView != null) {
            webView.removeJavascriptInterface("AndroidSystemBars");
            webView.removeJavascriptInterface("AndroidDownload");
            webView.removeJavascriptInterface("NativePush");
            webView.removeJavascriptInterface("NativeShare");
            webView.destroy();
            webView = null;
        }
        super.onDestroy();
    }
}
