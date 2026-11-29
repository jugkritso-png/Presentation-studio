package studio.presentation.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

import java.io.File;
import java.security.SecureRandom;
import java.util.Map;

/**
 * เซิร์ฟเวอร์ Presentation Studio ในตัวแอป (โปรแกรม Rust เดียวกับบนคอม build สำหรับ Android)
 * ทำงานเป็น foreground service: ปิดจอหรือสลับแอปแล้วจอ LED / OBS / รีโมต ยังเชื่อมต่อได้
 */
public class ServerService extends Service {
    static final int PORT = 3000;
    static final String EXTRA_PASSWORD = "password";
    private static final String CHANNEL = "server";

    // สถานะให้หน้าเริ่มต้นอ่าน
    static volatile boolean running = false;
    static volatile String error = "";
    static volatile long startedAt = 0;

    private Process process;
    private Helper helper;
    private PowerManager.WakeLock wake;
    private WifiManager.WifiLock wifi;

    /** มีโปรแกรมเซิร์ฟเวอร์ใน APK นี้ไหม */
    static File executable(Context c) {
        return new File(c.getApplicationInfo().nativeLibraryDir, "libpsserver.so");
    }

    static boolean available(Context c) {
        return executable(c).canExecute() || executable(c).exists();
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startForegroundCompat();
        if (process != null) return START_STICKY;
        error = "";
        String password = intent != null ? intent.getStringExtra(EXTRA_PASSWORD) : null;
        try {
            File data = new File(getFilesDir(), "studio");
            //noinspection ResultOfMethodCallIgnored
            data.mkdirs();
            byte[] rnd = new byte[16];
            new SecureRandom().nextBytes(rnd);
            StringBuilder token = new StringBuilder();
            for (byte b : rnd) token.append(String.format("%02x", b));
            helper = new Helper(getFilesDir(), token.toString());
            int helperPort = helper.start();

            ProcessBuilder pb = new ProcessBuilder(executable(this).getPath());
            Map<String, String> env = pb.environment();
            env.put("DATA_DIR", data.getPath());
            env.put("PORT", String.valueOf(PORT));
            env.put("HOST", "0.0.0.0");
            env.put("NO_BROWSER", "1");
            env.put("PS_HELPER", "http://127.0.0.1:" + helperPort + "/" + token);
            env.put("PS_NAME", deviceName());
            env.put("SSL_CERT_DIR", "/system/etc/security/cacerts");
            env.put("TMPDIR", getCacheDir().getPath());
            if (password != null && !password.isEmpty()) env.put("ADMIN_PASSWORD", password);
            else env.remove("ADMIN_PASSWORD");
            pb.directory(data);
            pb.redirectErrorStream(true);
            pb.redirectOutput(new File(getFilesDir(), "server.log"));
            process = pb.start();
            running = true;
            startedAt = System.currentTimeMillis();
            final Process p = process;
            new Thread(() -> {
                try {
                    int code = p.waitFor();
                    if (process == p) {
                        running = false;
                        error = "เซิร์ฟเวอร์หยุดทำงาน (code " + code + ") — ดูรายละเอียดใน server.log";
                        process = null;
                        stopSelf();
                    }
                } catch (InterruptedException ignored) {
                }
            }, "ps-server-wait").start();

            PowerManager pm = (PowerManager) getSystemService(POWER_SERVICE);
            wake = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "presentation-studio:server");
            wake.acquire();
            WifiManager wm = (WifiManager) getApplicationContext().getSystemService(WIFI_SERVICE);
            if (wm != null) {
                wifi = wm.createWifiLock(Build.VERSION.SDK_INT >= 29 ? WifiManager.WIFI_MODE_FULL_LOW_LATENCY : WifiManager.WIFI_MODE_FULL_HIGH_PERF, "presentation-studio:server");
                wifi.acquire();
            }
        } catch (Exception e) {
            running = false;
            error = "เปิดเซิร์ฟเวอร์ไม่สำเร็จ: " + e.getMessage();
            stopSelf();
        }
        return START_STICKY;
    }

    private String deviceName() {
        String n = null;
        try {
            n = android.provider.Settings.Global.getString(getContentResolver(), "device_name");
        } catch (Exception ignored) {
        }
        return n != null && !n.isEmpty() ? n : Build.MANUFACTURER + " " + Build.MODEL;
    }

    private void startForegroundCompat() {
        NotificationManager nm = (NotificationManager) getSystemService(NOTIFICATION_SERVICE);
        nm.createNotificationChannel(new NotificationChannel(CHANNEL, "เซิร์ฟเวอร์ในเครื่อง", NotificationManager.IMPORTANCE_LOW));
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        Notification n = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_launcher_foreground)
                .setContentTitle("Presentation Studio กำลังเป็นเซิร์ฟเวอร์")
                .setContentText("จอและรีโมตในวง Wi-Fi เชื่อมต่อเครื่องนี้ได้ · พอร์ต " + PORT)
                .setContentIntent(open)
                .setOngoing(true)
                .build();
        if (Build.VERSION.SDK_INT >= 34) startForeground(1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
        else startForeground(1, n);
    }

    @Override
    public void onDestroy() {
        running = false;
        Process p = process;
        process = null;
        if (p != null) p.destroy();
        if (helper != null) helper.stop();
        if (wake != null && wake.isHeld()) wake.release();
        if (wifi != null && wifi.isHeld()) wifi.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
