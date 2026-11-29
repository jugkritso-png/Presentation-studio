//! แปลงไฟล์ PPT/PPTX/ODP/PDF เป็นภาพสไลด์ (PNG) + ภาพย่อ (JPEG)
//!
//!   PPT/PPTX/ODP/KEY ──(LibreOffice headless)──▶ PDF ──(pdftoppm)──▶ PNG ต่อหน้า

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;

use crate::model::VideoInfo;

pub const OFFICE_EXT: &[&str] = &["ppt", "pptx", "pps", "ppsx", "pptm", "odp", "key"];
pub const PDF_EXT: &[&str] = &["pdf"];
pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp"];
pub const VIDEO_EXT: &[&str] = &["mp4", "m4v", "webm", "mov", "mkv", "avi", "wmv", "mpg", "mpeg"];
/// ชนิดที่เบราว์เซอร์เล่นได้ตรง ๆ ไม่ต้องแปลง
const WEB_VIDEO_EXT: &[&str] = &["mp4", "m4v", "webm"];
/// PPTX แบบ zip ที่อ่านวิดีโอได้
const ZIP_OFFICE_EXT: &[&str] = &["pptx", "ppsx", "pptm"];

pub fn accepted_ext() -> Vec<String> {
    OFFICE_EXT.iter().chain(PDF_EXT).chain(IMAGE_EXT).chain(VIDEO_EXT).map(|e| format!(".{e}")).collect()
}

pub fn is_accepted(ext: &str) -> bool {
    OFFICE_EXT.contains(&ext) || PDF_EXT.contains(&ext) || IMAGE_EXT.contains(&ext) || VIDEO_EXT.contains(&ext)
}

pub struct ConvertResult {
    pub pages: u32,
    pub width: u32,
    pub height: u32,
    pub slide_ext: String,
    pub thumb_ext: String,
    pub videos: Vec<VideoInfo>,
    pub warnings: Vec<String>,
    /// โน้ตผู้พูดต่อหน้า (ว่างถ้าไม่มี)
    pub notes: Vec<String>,
}

pub struct Converter {
    pub soffice: Option<PathBuf>,
    pub pdftoppm: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub ytdlp: Option<PathBuf>,
    /// ตัวช่วยแปลงไฟล์ของระบบ (แอป Android: PDF → ภาพด้วย PdfRenderer, ภาพปก/ความยาววิดีโอ)
    /// ใช้แทน pdftoppm / ffmpeg เมื่อไม่มี — กำหนดด้วย `PS_HELPER=http://127.0.0.1:<port>`
    pub helper: Option<String>,
    http: reqwest::Client,
    /// LibreOffice ทำงานพร้อมกันหลาย instance ไม่ได้ดี จึงแปลงทีละไฟล์
    office_lock: Mutex<()>,
}

/// ข้อความเมื่อเปิดไฟล์ PowerPoint บนเครื่องที่ไม่มี LibreOffice แต่มีตัวช่วย (Android)
const NEED_PDF: &str = "เครื่องนี้เปิด PowerPoint ตรง ๆ ไม่ได้ — ส่งออกเป็น PDF ก่อน (PowerPoint: ไฟล์ › ส่งออก › PDF) แล้วอัปโหลดไฟล์ PDF";

impl Converter {
    pub fn detect() -> Self {
        let soffice = std::env::var_os("SOFFICE_PATH").map(PathBuf::from).or_else(|| {
            find_binary(
                &["soffice", "libreoffice"],
                &[
                    r"C:\Program Files\LibreOffice\program\soffice.exe",
                    "/Applications/LibreOffice.app/Contents/MacOS/soffice",
                ],
            )
        });
        let pdftoppm = std::env::var_os("PDFTOPPM_PATH")
            .map(PathBuf::from)
            .or_else(|| find_binary(&["pdftoppm"], &[]));
        let ffmpeg = std::env::var_os("FFMPEG_PATH").map(PathBuf::from).or_else(|| find_binary(&["ffmpeg"], &[]));
        let ffprobe = std::env::var_os("FFPROBE_PATH").map(PathBuf::from).or_else(|| find_binary(&["ffprobe"], &[]));
        let ytdlp = std::env::var_os("YTDLP_PATH").map(PathBuf::from).or_else(|| find_binary(&["yt-dlp"], &[]));
        let helper = std::env::var("PS_HELPER")
            .ok()
            .map(|u| u.trim_end_matches('/').to_string())
            .filter(|u| u.starts_with("http://127.0.0.1:") || u.starts_with("http://localhost:"));
        let http = reqwest::Client::builder().no_proxy().build().unwrap_or_default();
        Self { soffice, pdftoppm, ffmpeg, ffprobe, ytdlp, helper, http, office_lock: Mutex::new(()) }
    }

    /// เรียกตัวช่วยของระบบ (เฉพาะ localhost) คืนผลเป็น JSON
    async fn helper_call(&self, op: &str, body: serde_json::Value, limit: Duration) -> Result<serde_json::Value, String> {
        let base = self.helper.as_ref().ok_or("ไม่มีตัวช่วยแปลงไฟล์")?;
        let res = self
            .http
            .post(format!("{base}/{op}"))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_string())
            .timeout(limit)
            .send()
            .await
            .map_err(|e| format!("ตัวช่วยแปลงไฟล์ไม่ตอบ: {e}"))?;
        let ok = res.status().is_success();
        let bytes = res.bytes().await.map_err(|e| format!("ตัวช่วยแปลงไฟล์ตอบไม่ครบ: {e}"))?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("ตัวช่วยแปลงไฟล์ตอบผิดรูปแบบ: {e}"))?;
        if !ok {
            return Err(v.get("error").and_then(|e| e.as_str()).unwrap_or("ตัวช่วยแปลงไฟล์ทำงานไม่สำเร็จ").to_string());
        }
        Ok(v)
    }

    /// แปลง PDF ได้ไหม (pdftoppm หรือ ตัวช่วยของระบบ)
    pub fn can_pdf(&self) -> bool {
        self.pdftoppm.is_some() || self.helper.is_some()
    }

    /// เปิดไฟล์วิดีโอได้ไหม (ffmpeg หรือ ตัวช่วยของระบบ: เฉพาะ mp4/webm)
    pub fn can_video(&self) -> bool {
        self.ffmpeg.is_some() || self.helper.is_some()
    }

    pub async fn convert(&self, input: &Path, work_dir: &Path, width: u32) -> Result<ConvertResult, String> {
        let ext = input
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let slides = work_dir.join("slides");
        tokio::fs::create_dir_all(&slides).await.map_err(|e| e.to_string())?;

        if IMAGE_EXT.contains(&ext.as_str()) {
            let out_ext = if ext == "jpeg" { ".jpg".to_string() } else { format!(".{ext}") };
            for prefix in ["slide", "thumb"] {
                tokio::fs::copy(input, slides.join(format!("{prefix}-1{out_ext}")))
                    .await
                    .map_err(|e| e.to_string())?;
            }
            return Ok(ConvertResult {
                pages: 1, width: 0, height: 0, slide_ext: out_ext.clone(), thumb_ext: out_ext,
                videos: vec![], warnings: vec![], notes: vec![],
            });
        }

        if VIDEO_EXT.contains(&ext.as_str()) {
            return self.standalone_video(input, &slides, width).await;
        }

        let pdf = if PDF_EXT.contains(&ext.as_str()) {
            input.to_path_buf()
        } else if OFFICE_EXT.contains(&ext.as_str()) {
            let _guard = self.office_lock.lock().await;
            self.office_to_pdf(input, work_dir).await?
        } else {
            return Err(format!("ไม่รองรับไฟล์ชนิด .{ext}"));
        };

        let pages = self.pdf_to_images(&pdf, &slides, width, 400).await?;
        if pages == 0 {
            return Err("ไม่พบหน้าในเอกสาร".into());
        }
        let (w, h) = png_size(&slides.join("slide-1.png")).await.unwrap_or((0, 0));

        // วิดีโอที่ฝังใน PPTX
        let mut videos = Vec::new();
        let mut warnings = Vec::new();
        let mut notes = Vec::new();
        if ZIP_OFFICE_EXT.contains(&ext.as_str()) {
            let (src, dir) = (input.to_path_buf(), slides.clone());
            let found = tokio::task::spawn_blocking(move || crate::pptx::extract_videos(&src, &dir))
                .await
                .map_err(|e| e.to_string())?;
            match found {
                Ok((found, warns, found_notes)) => {
                    warnings.extend(warns);
                    notes = found_notes;
                    notes.truncate(pages as usize);
                    let mut prepared: Vec<(PathBuf, String, Option<f64>)> = Vec::new();
                    for f in found.into_iter().filter(|f| f.slide <= pages) {
                        // ไฟล์เดียวกันใช้หลายที่ แปลงครั้งเดียว
                        let ready = match prepared.iter().find(|(p, _, _)| *p == f.path) {
                            Some((_, file, dur)) => Some((file.clone(), *dur)),
                            None => match self.prepare_video(&f.path, &slides, prepared.len() + 1).await {
                                Ok((file, dur)) => {
                                    prepared.push((f.path.clone(), file.clone(), dur));
                                    Some((file, dur))
                                }
                                Err(e) => {
                                    warnings.push(format!("สไลด์ {}: วิดีโอ \"{}\" {e}", f.slide, f.name));
                                    None
                                }
                            },
                        };
                        if let Some((file, duration)) = ready {
                            videos.push(VideoInfo {
                                id: format!("v{}", videos.len() + 1),
                                slide: f.slide,
                                file,
                                name: f.name,
                                x: f.x, y: f.y, w: f.w, h: f.h,
                                autoplay: f.autoplay,
                                looped: f.looped,
                                muted: f.muted,
                                volume: f.volume,
                                duration,
                            });
                        }
                    }
                    for (p, _, _) in &prepared {
                        if p.exists() { let _ = tokio::fs::remove_file(p).await; }
                    }
                }
                Err(e) => warnings.push(format!("อ่านวิดีโอในไฟล์ไม่ได้: {e}")),
            }
        }
        Ok(ConvertResult { pages, width: w, height: h, slide_ext: ".png".into(), thumb_ext: ".jpg".into(), videos, warnings, notes })
    }

    /// ไฟล์วิดีโอเดี่ยว: 1 สไลด์ = วิดีโอเต็มจอ, ภาพปกจากเฟรมแรก ๆ
    async fn standalone_video(&self, input: &Path, slides: &Path, width: u32) -> Result<ConvertResult, String> {
        if self.ffmpeg.is_none() && self.helper.is_none() {
            return Err("ไฟล์วิดีโอต้องใช้ ffmpeg — ติดตั้ง ffmpeg หรือกำหนด FFMPEG_PATH".into());
        }
        let ext = input.extension().and_then(|e| e.to_str()).unwrap_or("bin").to_ascii_lowercase();
        let raw = slides.join(format!("raw-video-1.{ext}"));
        tokio::fs::copy(input, &raw).await.map_err(|e| e.to_string())?;
        let (file, duration) = self.prepare_video(&raw, slides, 1).await?;
        if raw.exists() { let _ = tokio::fs::remove_file(&raw).await; }
        let video = slides.join(&file);
        // ภาพปก: เฟรมที่ 0.5 วินาที (คลิปสั้นมากใช้เฟรมแรก)
        let seek = if duration.unwrap_or(1.0) > 1.0 { "0.5" } else { "0" };
        if let Some(ffmpeg) = self.ffmpeg.as_ref() {
            for (out, w) in [("slide-1.png", width), ("thumb-1.jpg", 400)] {
                let mut cmd = Command::new(ffmpeg);
                cmd.args(["-y", "-v", "error", "-ss", seek, "-i"]).arg(&video)
                    .args(["-frames:v", "1", "-vf", &format!("scale={w}:-2")]).arg(slides.join(out));
                run(cmd, Duration::from_secs(120)).await?;
            }
        } else {
            let body = serde_json::json!({ "input": video, "out": slides, "width": width, "thumbWidth": 400, "at": seek.parse::<f64>().unwrap_or(0.0) });
            self.helper_call("poster", body, Duration::from_secs(120)).await?;
        }
        let (w, h) = png_size(&slides.join("slide-1.png")).await.unwrap_or((0, 0));
        let name = input.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        Ok(ConvertResult {
            pages: 1, width: w, height: h, slide_ext: ".png".into(), thumb_ext: ".jpg".into(),
            videos: vec![VideoInfo {
                id: "v1".into(), slide: 1, file, name,
                x: 0.0, y: 0.0, w: 1.0, h: 1.0,
                autoplay: true, looped: false, muted: false, volume: 1.0, duration,
            }],
            warnings: vec![],
            notes: vec![],
        })
    }

    /// ทำให้เบราว์เซอร์เล่นได้: MP4/WebM ใช้ตรง ๆ, ชนิดอื่นแปลงเป็น MP4 (H.264 + AAC) ด้วย ffmpeg
    async fn prepare_video(&self, raw: &Path, slides: &Path, n: usize) -> Result<(String, Option<f64>), String> {
        let ext = raw.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let file = if WEB_VIDEO_EXT.contains(&ext.as_str()) {
            let file = format!("video-{n}.{ext}");
            tokio::fs::rename(raw, slides.join(&file)).await.map_err(|e| e.to_string())?;
            file
        } else {
            let ffmpeg = self.ffmpeg.as_ref().ok_or(if self.helper.is_some() {
                format!(".{ext} เล่นไม่ได้บนเครื่องนี้ — แปลงเป็น .mp4 ก่อนแล้วอัปโหลดใหม่")
            } else {
                format!(".{ext} เล่นในเบราว์เซอร์ไม่ได้ — ติดตั้ง ffmpeg เพื่อแปลงอัตโนมัติ")
            })?;
            let file = format!("video-{n}.mp4");
            let mut cmd = Command::new(ffmpeg);
            cmd.args(["-y", "-v", "error", "-i"]).arg(raw).args([
                "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p",
                "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
                "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart",
            ]).arg(slides.join(&file));
            run(cmd, Duration::from_secs(3600)).await.map_err(|e| format!("แปลงเป็น MP4 ไม่สำเร็จ: {e}"))?;
            println!("  ↻ แปลง .{ext} เป็น {file}");
            file
        };
        let duration = self.probe_duration(&slides.join(&file)).await;
        Ok((file, duration))
    }

    async fn probe_duration(&self, path: &Path) -> Option<f64> {
        let Some(ffprobe) = self.ffprobe.as_ref() else {
            // ไม่มี ffprobe: ถามตัวช่วยของระบบ (Android: MediaMetadataRetriever)
            let v = self.helper_call("probe", serde_json::json!({ "input": path }), Duration::from_secs(30)).await.ok()?;
            return v.get("duration").and_then(|d| d.as_f64()).filter(|d| d.is_finite() && *d > 0.0);
        };
        let out = Command::new(ffprobe)
            .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"])
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .await
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d > 0.0)
    }

    async fn office_to_pdf(&self, input: &Path, out_dir: &Path) -> Result<PathBuf, String> {
        let soffice = self.soffice.as_ref().ok_or(if self.helper.is_some() {
            NEED_PDF
        } else {
            "ไม่พบ LibreOffice (soffice) — ติดตั้ง LibreOffice หรือกำหนด SOFFICE_PATH"
        })?;
        let profile = std::env::temp_dir().join(format!("ps-lo-profile-{}", std::process::id()));
        let profile_url = format!("file:///{}", profile.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let mut cmd = Command::new(soffice);
        cmd.arg(format!("-env:UserInstallation={profile_url}"))
            .args(["--headless", "--norestore", "--nologo", "--nodefault", "--convert-to", "pdf", "--outdir"])
            .arg(out_dir)
            .arg(input);
        run(cmd, Duration::from_secs(600)).await?;
        let stem = input.file_stem().unwrap_or_default();
        let pdf = out_dir.join(stem).with_extension("pdf");
        if !pdf.exists() {
            return Err("LibreOffice แปลงไฟล์ไม่สำเร็จ (ไม่พบไฟล์ PDF ผลลัพธ์)".into());
        }
        Ok(pdf)
    }

    async fn pdf_to_images(&self, pdf: &Path, slides: &Path, width: u32, thumb_width: u32) -> Result<u32, String> {
        let Some(pdftoppm) = self.pdftoppm.as_ref() else {
            if self.helper.is_none() {
                return Err("ไม่พบ pdftoppm — ติดตั้ง poppler-utils หรือกำหนด PDFTOPPM_PATH".into());
            }
            // ตัวช่วยของระบบเขียน slide-N.png และ thumb-N.jpg ให้เอง
            let body = serde_json::json!({ "input": pdf, "out": slides, "width": width, "thumbWidth": thumb_width });
            let v = self.helper_call("pdf", body, Duration::from_secs(1200)).await?;
            let pages = v.get("pages").and_then(|p| p.as_u64()).unwrap_or(0) as u32;
            if pages == 0 || !slides.join("slide-1.png").exists() {
                return Err("แปลง PDF ไม่สำเร็จ".into());
            }
            return Ok(pages);
        };

        // ภาพเต็มกับภาพย่อทำพร้อมกัน
        let mut full = Command::new(pdftoppm);
        full.args(["-png", "-scale-to-x", &width.to_string(), "-scale-to-y", "-1"])
            .arg(pdf)
            .arg(slides.join("raw"));
        let mut thumb = Command::new(pdftoppm);
        thumb
            .args(["-jpeg", "-jpegopt", "quality=80", "-scale-to-x", &thumb_width.to_string(), "-scale-to-y", "-1"])
            .arg(pdf)
            .arg(slides.join("rawthumb"));
        let limit = Duration::from_secs(1200);
        let (a, b) = tokio::join!(run(full, limit), run(thumb, limit));
        a?;
        b?;

        let pages = rename_sequence(slides, "raw-", "slide-", ".png").await?;
        rename_sequence(slides, "rawthumb-", "thumb-", ".jpg").await?;
        Ok(pages)
    }
}

/// ดาวน์โหลดวิดีโอ/playlist ด้วย yt-dlp → [(ไฟล์, ชื่อคลิป)]
pub async fn ytdlp_download(ytdlp: &Path, url: &str, out_dir: &Path, max_items: u32) -> Result<Vec<(PathBuf, String)>, String> {
    tokio::fs::create_dir_all(out_dir).await.map_err(|e| e.to_string())?;
    let mut cmd = Command::new(ytdlp);
    cmd.args([
        "--no-progress", "--no-warnings", "--restrict-filenames", "--no-overwrites",
        "-f", "b[ext=mp4]/bv*[ext=mp4]+ba[ext=m4a]/bv*+ba/b",
        "--merge-output-format", "mp4",
        "--playlist-end", &max_items.to_string(),
        "--print", "after_move:%(filepath)s\t%(title)s",
        "-o",
    ])
    .arg(out_dir.join("%(playlist_index|0)03d-%(id)s.%(ext)s"))
    .arg(url)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(3 * 3600), cmd.output())
        .await
        .map_err(|_| "yt-dlp ใช้เวลานานเกินกำหนด".to_string())?
        .map_err(|e| format!("เรียก yt-dlp ไม่สำเร็จ: {e}"))?;
    let mut files = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let (path, title) = line.split_once('\t').unwrap_or((line, ""));
        let p = PathBuf::from(path.trim());
        if p.is_file() {
            files.push((p, title.trim().to_string()));
        }
    }
    if files.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("yt-dlp ดาวน์โหลดไม่สำเร็จ: {}", err.trim().chars().take(300).collect::<String>()));
    }
    Ok(files)
}

async fn run(mut cmd: Command, limit: Duration) -> Result<(), String> {
    let name = cmd.as_std().get_program().to_string_lossy().to_string();
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let child = cmd.spawn().map_err(|e| format!("เรียก {name} ไม่สำเร็จ: {e}"))?;
    let out = tokio::time::timeout(limit, child.wait_with_output())
        .await
        .map_err(|_| format!("{name} ใช้เวลานานเกินกำหนด"))?
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let msg = String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr });
        Err(format!("{name} ล้มเหลว ({}): {}", out.status, msg.trim().chars().take(500).collect::<String>()))
    }
}

/// pdftoppm ตั้งชื่อเป็น raw-1.png / raw-01.png / raw-001.png ตามจำนวนหน้า → slide-1.png
async fn rename_sequence(dir: &Path, from: &str, to: &str, ext: &str) -> Result<u32, String> {
    let mut found: Vec<(u32, PathBuf)> = Vec::new();
    let mut rd = tokio::fs::read_dir(dir).await.map_err(|e| e.to_string())?;
    while let Some(entry) = rd.next_entry().await.map_err(|e| e.to_string())? {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix(from) else { continue };
        let num = rest.split('.').next().unwrap_or("");
        if let Ok(n) = num.parse::<u32>() {
            found.push((n, entry.path()));
        }
    }
    found.sort_by_key(|(n, _)| *n);
    for (n, path) in &found {
        tokio::fs::rename(path, dir.join(format!("{to}{n}{ext}"))).await.map_err(|e| e.to_string())?;
    }
    Ok(found.len() as u32)
}

/// อ่านขนาดภาพจาก PNG IHDR header
async fn png_size(path: &Path) -> Option<(u32, u32)> {
    use tokio::io::AsyncReadExt;
    let mut f = tokio::fs::File::open(path).await.ok()?;
    let mut buf = [0u8; 24];
    f.read_exact(&mut buf).await.ok()?;
    let w = u32::from_be_bytes(buf[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(buf[20..24].try_into().ok()?);
    Some((w, h))
}

/// โฟลเดอร์ข้างไฟล์โปรแกรมที่ค้นหาเครื่องมือได้ (แตกไฟล์ poppler / ffmpeg ไว้ข้างโปรแกรมก็ใช้ได้เลย)
fn local_tool_dirs() -> Vec<PathBuf> {
    let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) else { return vec![] };
    let mut dirs = vec![exe_dir.join("bin"), exe_dir.join("tools"), exe_dir.clone()];
    // tools/<ชื่ออะไรก็ได้>/bin และ tools/<ชื่อ>/Library/bin (โครงสร้างของ poppler สำหรับ Windows)
    for base in [exe_dir.join("tools"), exe_dir.clone()] {
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten().filter(|e| e.path().is_dir()) {
                let p = e.path();
                dirs.push(p.join("bin"));
                dirs.push(p.join("Library").join("bin"));
                dirs.push(p.join("program")); // LibreOffice portable
            }
        }
    }
    // เครื่องมือที่ติดตั้งด้วย winget (แบบ portable) อยู่ใน %LOCALAPPDATA%\Microsoft\WinGet\Packages\<แพ็กเกจ>\…\bin
    if cfg!(windows) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let pkgs = PathBuf::from(local).join("Microsoft").join("WinGet").join("Packages");
            if let Ok(rd) = std::fs::read_dir(&pkgs) {
                for pkg in rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
                    dirs.push(pkg.join("bin"));
                    if let Ok(inner) = std::fs::read_dir(&pkg) {
                        for d in inner.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
                            dirs.push(d.join("bin"));
                            dirs.push(d.join("Library").join("bin"));
                        }
                    }
                }
            }
        }
    }
    dirs
}

fn find_binary(names: &[&str], extra: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ""] } else { &[""] };
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    dirs.extend(local_tool_dirs());
    for name in names {
        for dir in &dirs {
            for ext in exts {
                let p = dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let mut extra: Vec<PathBuf> = extra.iter().map(PathBuf::from).collect();
    if cfg!(windows) {
        // ที่ติดตั้งปกติของเครื่องมือบน Windows (winget / installer)
        for base in ["C:\\Program Files", "C:\\Program Files (x86)"] {
            for name in names {
                extra.push(PathBuf::from(format!("{base}\\LibreOffice\\program\\{name}.exe")));
                extra.push(PathBuf::from(format!("{base}\\ffmpeg\\bin\\{name}.exe")));
                extra.push(PathBuf::from(format!("{base}\\poppler\\Library\\bin\\{name}.exe")));
            }
        }
    }
    if cfg!(target_os = "macos") {
        for name in names {
            for base in ["/opt/homebrew/bin", "/usr/local/bin"] {
                extra.push(PathBuf::from(format!("{base}/{name}")));
            }
        }
    }
    extra.into_iter().find(|p| p.is_file())
}
