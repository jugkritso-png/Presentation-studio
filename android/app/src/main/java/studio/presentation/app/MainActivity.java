package studio.presentation.app;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.graphics.Bitmap;
import android.os.Build;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

/**
 * Presentation Studio สำหรับ Android
 *
 * แอปนี้เชื่อมกับเซิร์ฟเวอร์ Presentation Studio ในสตูดิโอ (หรือเว็บเดโม) แล้วใช้เป็น
 * - หน้าควบคุม (มือถือ / แท็บเล็ต)
 * - จอแสดงผล LED / Stream (กล่อง Android TV, แท็บเล็ต) แบบเต็มจอและไม่ดับจอ
 * หน้าแรกเป็นหน้าเลือกเซิร์ฟเวอร์ (assets/start.html)
 */
public class MainActivity extends Activity {
    private static final String START_URL = "file:///android_asset/start.html";
    private static final int FILE_REQUEST = 41;

    private WebView web;
    private ValueCallback<Uri[]> fileCallback;
    /** หน้าที่เปิดอยู่ (ให้ Bridge ตรวจว่าเรียกจากหน้าเริ่มต้นของแอปเท่านั้น) */
    volatile String currentUrl = START_URL;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // จอ LED / Stream ต้องไม่ดับเอง
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        getWindow().setStatusBarColor(Color.parseColor("#11141A"));
        getWindow().setNavigationBarColor(Color.parseColor("#11141A"));

        web = new WebView(this);
        web.setBackgroundColor(Color.parseColor("#090B0F"));
        setContentView(web);

        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setDatabaseEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false); // วิดีโอเล่นพร้อมทุกจอได้โดยไม่ต้องแตะ
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_ALWAYS_ALLOW);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        s.setAllowFileAccess(false);
        s.setUserAgentString(s.getUserAgentString() + " PresentationStudioApp/2.1");

        CookieManager cookies = CookieManager.getInstance();
        cookies.setAcceptCookie(true);
        cookies.setAcceptThirdPartyCookies(web, true);

        web.addJavascriptInterface(new Bridge(this, web), "PSApp");

        web.setWebViewClient(new WebViewClient() {
            @Override
            public void onPageStarted(WebView view, String url, Bitmap favicon) {
                currentUrl = url;
            }

            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest req) {
                Uri u = req.getUrl();
                String scheme = u.getScheme() == null ? "" : u.getScheme();
                if (scheme.equals("http") || scheme.equals("https") || scheme.equals("file")) return false;
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, u));
                } catch (Exception ignored) {
                    // ไม่มีแอปเปิดลิงก์นี้
                }
                return true;
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                currentUrl = url;
                applyFullscreen(url);
            }
        });

        web.setWebChromeClient(new WebChromeClient() {
            // อัปโหลดไฟล์ PPTX / PDF / วิดีโอจากเครื่อง
            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (fileCallback != null) fileCallback.onReceiveValue(null);
                fileCallback = callback;
                Intent pick = new Intent(Intent.ACTION_GET_CONTENT);
                pick.addCategory(Intent.CATEGORY_OPENABLE);
                pick.setType("*/*");
                pick.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, params.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
                try {
                    startActivityForResult(Intent.createChooser(pick, "เลือกไฟล์"), FILE_REQUEST);
                } catch (Exception e) {
                    fileCallback = null;
                    return false;
                }
                return true;
            }
        });

        if (savedInstanceState != null) web.restoreState(savedInstanceState);
        else web.loadUrl(START_URL);
    }

    /** Android 13+: ขออนุญาตแจ้งเตือน (แสดงว่าเซิร์ฟเวอร์กำลังทำงาน) */
    void askNotificationPermission() {
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, 7);
        }
    }

    /** หน้าจอ output (LED / Stream) = เต็มจอ ซ่อนแถบระบบ, หน้าอื่นแสดงแถบตามปกติ */
    private void applyFullscreen(String url) {
        boolean output = url != null && (url.contains("/output/") || url.contains("output.html")
                || url.contains("/presenter") || url.contains("presenter.html"));
        WindowInsetsController c = getWindow().getInsetsController();
        if (c == null) {
            int flags = output
                    ? View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                    : View.SYSTEM_UI_FLAG_VISIBLE;
            getWindow().getDecorView().setSystemUiVisibility(flags);
            return;
        }
        if (output) {
            c.hide(WindowInsets.Type.statusBars() | WindowInsets.Type.navigationBars());
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
        } else {
            c.show(WindowInsets.Type.statusBars() | WindowInsets.Type.navigationBars());
        }
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != FILE_REQUEST || fileCallback == null) return;
        Uri[] result = null;
        if (resultCode == RESULT_OK && data != null) {
            if (data.getClipData() != null) {
                int n = data.getClipData().getItemCount();
                result = new Uri[n];
                for (int i = 0; i < n; i++) result[i] = data.getClipData().getItemAt(i).getUri();
            } else if (data.getData() != null) {
                result = new Uri[] { data.getData() };
            }
        }
        fileCallback.onReceiveValue(result);
        fileCallback = null;
    }

    /** ปุ่มย้อนกลับ: ย้อนหน้าเว็บ ถ้าย้อนไม่ได้แล้วกลับหน้าเลือกเซิร์ฟเวอร์ */
    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_BACK) {
            if (web.canGoBack()) {
                web.goBack();
                return true;
            }
            String url = web.getUrl();
            if (url != null && !url.startsWith(START_URL)) {
                web.loadUrl(START_URL);
                return true;
            }
        }
        return super.onKeyDown(keyCode, event);
    }

    @Override
    protected void onSaveInstanceState(Bundle out) {
        super.onSaveInstanceState(out);
        web.saveState(out);
    }

    @Override
    protected void onResume() {
        super.onResume();
        web.onResume();
        applyFullscreen(web.getUrl());
    }

    @Override
    protected void onPause() {
        web.onPause();
        super.onPause();
    }
}
