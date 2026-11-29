package studio.presentation.app;

import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.pdf.PdfRenderer;
import android.media.MediaMetadataRetriever;
import android.os.ParcelFileDescriptor;

import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;

/**
 * ตัวช่วยแปลงไฟล์ให้เซิร์ฟเวอร์ในแอป (แทน pdftoppm / ffmpeg ที่ไม่มีบน Android)
 * รับเฉพาะจาก 127.0.0.1 และต้องมีโทเคนในพาธ: POST /<token>/pdf | /poster | /probe
 * ไฟล์เข้า/ออกต้องอยู่ในโฟลเดอร์ข้อมูลของแอปเท่านั้น
 */
final class Helper {
    private final File root;
    private final String token;
    private ServerSocket server;

    Helper(File root, String token) {
        this.root = root;
        this.token = token;
    }

    /** เปิดพอร์ตสุ่มบน 127.0.0.1 คืนหมายเลขพอร์ต */
    int start() throws IOException {
        server = new ServerSocket(0, 8, InetAddress.getByName("127.0.0.1"));
        Thread t = new Thread(() -> {
            while (!server.isClosed()) {
                try {
                    Socket s = server.accept();
                    new Thread(() -> handle(s), "ps-helper-req").start();
                } catch (IOException e) {
                    return;
                }
            }
        }, "ps-helper");
        t.setDaemon(true);
        t.start();
        return server.getLocalPort();
    }

    void stop() {
        try {
            if (server != null) server.close();
        } catch (IOException ignored) {
        }
    }

    private void handle(Socket s) {
        try (Socket sock = s) {
            InputStream in = sock.getInputStream();
            BufferedReader r = new BufferedReader(new InputStreamReader(in, StandardCharsets.UTF_8));
            String line = r.readLine();
            if (line == null) return;
            String[] parts = line.split(" ");
            int len = 0;
            String h;
            while ((h = r.readLine()) != null && !h.isEmpty()) {
                if (h.toLowerCase().startsWith("content-length:")) len = Integer.parseInt(h.substring(15).trim());
            }
            if (len > 65536) len = 65536;
            char[] buf = new char[len];
            int got = 0;
            while (got < len) {
                int n = r.read(buf, got, len - got);
                if (n < 0) break;
                got += n;
            }
            String path = parts.length > 1 ? parts[1] : "";
            String prefix = "/" + token + "/";
            JSONObject res;
            int code = 200;
            if (!"POST".equals(parts[0]) || !path.startsWith(prefix)) {
                code = 403;
                res = new JSONObject().put("error", "forbidden");
            } else {
                JSONObject body = new JSONObject(new String(buf, 0, got));
                try {
                    res = run(path.substring(prefix.length()), body);
                } catch (Exception e) {
                    code = 500;
                    res = new JSONObject().put("error", String.valueOf(e.getMessage()));
                }
            }
            byte[] out = res.toString().getBytes(StandardCharsets.UTF_8);
            OutputStream os = sock.getOutputStream();
            os.write(("HTTP/1.1 " + code + " OK\r\nContent-Type: application/json\r\nContent-Length: " + out.length
                    + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.UTF_8));
            os.write(out);
            os.flush();
        } catch (Exception ignored) {
        }
    }

    /** พาธต้องอยู่ในโฟลเดอร์ข้อมูลของแอป */
    private File inside(String p) throws IOException {
        File f = new File(p).getCanonicalFile();
        String base = root.getCanonicalPath() + File.separator;
        if (!f.getPath().startsWith(base)) throw new IOException("path outside app data");
        return f;
    }

    private JSONObject run(String op, JSONObject b) throws Exception {
        switch (op) {
            case "pdf": return pdf(inside(b.getString("input")), inside(b.getString("out")), b.optInt("width", 1920), b.optInt("thumbWidth", 400));
            case "poster": return poster(inside(b.getString("input")), inside(b.getString("out")), b.optInt("width", 1920), b.optInt("thumbWidth", 400), b.optDouble("at", 0));
            case "probe": return probe(inside(b.getString("input")));
            default: throw new IOException("unknown op " + op);
        }
    }

    private static void save(Bitmap bmp, File f, Bitmap.CompressFormat fmt, int q) throws IOException {
        try (FileOutputStream os = new FileOutputStream(f)) {
            bmp.compress(fmt, q, os);
        }
    }

    private static Bitmap scaled(Bitmap src, int w) {
        int h = Math.max(1, Math.round(src.getHeight() * (w / (float) src.getWidth())));
        return Bitmap.createScaledBitmap(src, w, h, true);
    }

    /** PDF → slide-N.png + thumb-N.jpg (PdfRenderer ของระบบ) */
    private static JSONObject pdf(File input, File out, int width, int thumbWidth) throws Exception {
        int pages;
        try (ParcelFileDescriptor fd = ParcelFileDescriptor.open(input, ParcelFileDescriptor.MODE_READ_ONLY);
             PdfRenderer pdf = new PdfRenderer(fd)) {
            pages = pdf.getPageCount();
            for (int i = 0; i < pages; i++) {
                try (PdfRenderer.Page page = pdf.openPage(i)) {
                    int w = Math.min(width, 3840);
                    int h = Math.max(1, Math.round(page.getHeight() * (w / (float) page.getWidth())));
                    Bitmap bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888);
                    bmp.eraseColor(Color.WHITE);
                    page.render(bmp, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
                    save(bmp, new File(out, "slide-" + (i + 1) + ".png"), Bitmap.CompressFormat.PNG, 100);
                    Bitmap th = scaled(bmp, thumbWidth);
                    save(th, new File(out, "thumb-" + (i + 1) + ".jpg"), Bitmap.CompressFormat.JPEG, 80);
                    th.recycle();
                    bmp.recycle();
                }
            }
        }
        return new JSONObject().put("pages", pages);
    }

    /** ภาพปกของวิดีโอ → slide-1.png + thumb-1.jpg */
    private static JSONObject poster(File input, File out, int width, int thumbWidth, double at) throws Exception {
        MediaMetadataRetriever m = new MediaMetadataRetriever();
        try {
            m.setDataSource(input.getPath());
            Bitmap frame = m.getFrameAtTime((long) (at * 1_000_000), MediaMetadataRetriever.OPTION_CLOSEST_SYNC);
            if (frame == null) frame = m.getFrameAtTime(0);
            if (frame == null) throw new IOException("อ่านภาพจากวิดีโอไม่ได้");
            Bitmap full = scaled(frame, Math.min(width, frame.getWidth() * 2));
            save(full, new File(out, "slide-1.png"), Bitmap.CompressFormat.PNG, 100);
            save(scaled(frame, thumbWidth), new File(out, "thumb-1.jpg"), Bitmap.CompressFormat.JPEG, 80);
            return new JSONObject().put("ok", true);
        } finally {
            m.release();
        }
    }

    private static JSONObject probe(File input) throws Exception {
        MediaMetadataRetriever m = new MediaMetadataRetriever();
        try {
            m.setDataSource(input.getPath());
            String d = m.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION);
            JSONObject o = new JSONObject();
            if (d != null) o.put("duration", Long.parseLong(d) / 1000.0);
            return o;
        } finally {
            m.release();
        }
    }
}
