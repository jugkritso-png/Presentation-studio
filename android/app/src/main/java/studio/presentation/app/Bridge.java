package studio.presentation.app;

import android.content.Intent;
import android.webkit.JavascriptInterface;
import android.webkit.WebView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InterfaceAddress;
import java.net.NetworkInterface;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * ให้หน้าเริ่มต้น (assets/start.html) เรียกความสามารถของแอป: ค้นหาเซิร์ฟเวอร์ในวง Wi-Fi และเปิด/ปิดเซิร์ฟเวอร์ในเครื่อง
 * ทุกเมธอดใช้ได้เฉพาะตอนหน้าที่เปิดอยู่คือหน้าเริ่มต้นในแอป (หน้าเว็บอื่นเรียกไม่ได้)
 */
final class Bridge {
    static final int DISCOVERY_PORT = 38200;
    private final MainActivity activity;
    private final WebView web;

    Bridge(MainActivity activity, WebView web) {
        this.activity = activity;
        this.web = web;
    }

    private boolean trusted() {
        String u = activity.currentUrl;
        return u != null && u.startsWith("file:///android_asset/");
    }

    private void js(String code) {
        activity.runOnUiThread(() -> { if (trusted()) web.evaluateJavascript(code, null); });
    }

    /** ค้นหาเซิร์ฟเวอร์ (~1.5 วินาที) แล้วเรียก window.psFound([...]) */
    @JavascriptInterface
    public void discover() {
        if (!trusted()) return;
        new Thread(() -> {
            Map<String, JSONObject> found = new LinkedHashMap<>();
            try (DatagramSocket s = new DatagramSocket()) {
                s.setBroadcast(true);
                s.setSoTimeout(250);
                byte[] q = "PS-DISCOVER".getBytes(StandardCharsets.US_ASCII);
                List<InetAddress> targets = broadcastAddresses();
                long end = System.currentTimeMillis() + 1500;
                int round = 0;
                while (System.currentTimeMillis() < end) {
                    if (round++ % 3 == 0) { // ถามซ้ำเผื่อแพ็กเก็ตหาย
                        for (InetAddress a : targets) {
                            try { s.send(new DatagramPacket(q, q.length, a, DISCOVERY_PORT)); } catch (Exception ignored) { }
                        }
                    }
                    byte[] buf = new byte[1024];
                    DatagramPacket p = new DatagramPacket(buf, buf.length);
                    try {
                        s.receive(p);
                    } catch (SocketTimeoutException e) {
                        continue;
                    }
                    try {
                        JSONObject o = new JSONObject(new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8));
                        if (!"presentation-studio".equals(o.optString("app"))) continue;
                        String ip = p.getAddress().getHostAddress();
                        int port = o.optInt("port", 3000);
                        boolean self = ServerService.running && isLocal(p.getAddress());
                        o.put("ip", ip).put("url", "http://" + ip + ":" + port).put("self", self);
                        found.put(ip + ":" + port, o);
                    } catch (Exception ignored) {
                    }
                }
            } catch (Exception ignored) {
            }
            JSONArray arr = new JSONArray(found.values());
            js("window.psFound && window.psFound(" + arr + ")");
        }, "ps-discover").start();
    }

    private static List<InetAddress> broadcastAddresses() {
        List<InetAddress> out = new ArrayList<>();
        try {
            for (NetworkInterface ni : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!ni.isUp() || ni.isLoopback()) continue;
                for (InterfaceAddress ia : ni.getInterfaceAddresses()) {
                    if (ia.getBroadcast() != null) out.add(ia.getBroadcast());
                }
            }
            out.add(InetAddress.getByName("255.255.255.255"));
            out.add(InetAddress.getByName("127.0.0.1")); // เซิร์ฟเวอร์ในเครื่องนี้เอง
        } catch (Exception ignored) {
        }
        return out;
    }

    private static boolean isLocal(InetAddress a) {
        if (a.isLoopbackAddress()) return true;
        for (String ip : localIps()) if (ip.equals(a.getHostAddress())) return true;
        return false;
    }

    static List<String> localIps() {
        List<String> out = new ArrayList<>();
        try {
            for (NetworkInterface ni : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!ni.isUp() || ni.isLoopback()) continue;
                for (InetAddress a : Collections.list(ni.getInetAddresses())) {
                    if (a instanceof Inet4Address) out.add(a.getHostAddress());
                }
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    /** สถานะเซิร์ฟเวอร์ในเครื่อง เป็น JSON */
    @JavascriptInterface
    public String serverStatus() {
        if (!trusted()) return "{}";
        try {
            JSONArray ips = new JSONArray();
            for (String ip : localIps()) ips.put(ip);
            return new JSONObject()
                    .put("available", ServerService.available(activity))
                    .put("running", ServerService.running)
                    .put("error", ServerService.error)
                    .put("port", ServerService.PORT)
                    .put("addresses", ips)
                    .toString();
        } catch (Exception e) {
            return "{}";
        }
    }

    @JavascriptInterface
    public void startServer(String password) {
        if (!trusted()) return;
        activity.runOnUiThread(() -> {
            activity.askNotificationPermission();
            Intent i = new Intent(activity, ServerService.class);
            i.putExtra(ServerService.EXTRA_PASSWORD, password == null ? "" : password);
            activity.startForegroundService(i);
        });
    }

    @JavascriptInterface
    public void stopServer() {
        if (!trusted()) return;
        activity.runOnUiThread(() -> activity.stopService(new Intent(activity, ServerService.class)));
    }
}
