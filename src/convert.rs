//! แปลงไฟล์ PPT/PPTX/ODP/PDF เป็นภาพสไลด์ (PNG) + ภาพย่อ (JPEG)
//!
//!   PPT/PPTX/ODP/KEY ──(LibreOffice headless)──▶ PDF ──(pdftoppm)──▶ PNG ต่อหน้า

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;

pub const OFFICE_EXT: &[&str] = &["ppt", "pptx", "pps", "ppsx", "pptm", "odp", "key"];
pub const PDF_EXT: &[&str] = &["pdf"];
pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp"];

pub fn accepted_ext() -> Vec<String> {
    OFFICE_EXT.iter().chain(PDF_EXT).chain(IMAGE_EXT).map(|e| format!(".{e}")).collect()
}

pub fn is_accepted(ext: &str) -> bool {
    OFFICE_EXT.contains(&ext) || PDF_EXT.contains(&ext) || IMAGE_EXT.contains(&ext)
}

pub struct ConvertResult {
    pub pages: u32,
    pub width: u32,
    pub height: u32,
    pub slide_ext: String,
    pub thumb_ext: String,
}

pub struct Converter {
    pub soffice: Option<PathBuf>,
    pub pdftoppm: Option<PathBuf>,
    /// LibreOffice ทำงานพร้อมกันหลาย instance ไม่ได้ดี จึงแปลงทีละไฟล์
    office_lock: Mutex<()>,
}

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
        Self { soffice, pdftoppm, office_lock: Mutex::new(()) }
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
            return Ok(ConvertResult { pages: 1, width: 0, height: 0, slide_ext: out_ext.clone(), thumb_ext: out_ext });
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
        Ok(ConvertResult { pages, width: w, height: h, slide_ext: ".png".into(), thumb_ext: ".jpg".into() })
    }

    async fn office_to_pdf(&self, input: &Path, out_dir: &Path) -> Result<PathBuf, String> {
        let soffice = self
            .soffice
            .as_ref()
            .ok_or("ไม่พบ LibreOffice (soffice) — ติดตั้ง LibreOffice หรือกำหนด SOFFICE_PATH")?;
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
        let pdftoppm = self
            .pdftoppm
            .as_ref()
            .ok_or("ไม่พบ pdftoppm — ติดตั้ง poppler-utils หรือกำหนด PDFTOPPM_PATH")?;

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

fn find_binary(names: &[&str], extra: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ""] } else { &[""] };
    for name in names {
        for dir in std::env::split_paths(&path) {
            for ext in exts {
                let p = dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    extra.iter().map(PathBuf::from).find(|p| p.is_file())
}
