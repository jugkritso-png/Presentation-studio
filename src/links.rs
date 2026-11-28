//! ลิงก์จากแหล่งอื่น: ระบุชนิด, แปลงลิงก์แชร์เป็นลิงก์ดาวน์โหลด, ดาวน์โหลด, ลิงก์แบบแสดงสด

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use url::Url;

/// ข้อมูลลิงก์ที่เก็บไว้กับรายการในคลัง
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkInfo {
    pub url: String,
    /// copy = ดึงมาเก็บ, live = แสดงสดจากต้นทาง
    pub mode: String,
    /// ชื่อแหล่งที่แสดงในหน้าควบคุม เช่น "Google Slides"
    pub source: String,
    /// live: ชนิดการแสดง web | hls | youtube | vimeo
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_kind: Option<String>,
    /// live: ลิงก์ที่หน้าจอ output เปิดจริง
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embed_url: Option<String>,
    /// copy: ตรวจการแก้ไขจากต้นทางอัตโนมัติ
    #[serde(default)]
    pub sync: bool,
    #[serde(default)]
    pub last_checked: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// ต้นทางมีเวอร์ชันใหม่ แต่รายการกำลังออกอากาศ จึงรอผู้ควบคุมกดอัปเดต
    #[serde(default)]
    pub update_pending: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspect {
    pub source: String,
    pub can_copy: bool,
    pub can_live: bool,
    /// ค่าที่แนะนำ: copy | live
    pub recommended: String,
    /// ลิงก์ที่ใช้ดาวน์โหลด (copy)
    #[serde(skip)]
    pub download_url: Option<String>,
    /// web | hls | youtube | vimeo (live)
    pub live_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embed_url: Option<String>,
    /// ลิงก์ YouTube/Vimeo/m3u ที่ต้องแตกเป็นหลายคลิป → สร้าง Playlist
    pub is_playlist: bool,
    /// ต้องใช้ yt-dlp
    pub needs_ytdlp: bool,
    pub note: Option<String>,
}

fn id_after(path: &str, marker: &str) -> Option<String> {
    let rest = path.split(marker).nth(1)?;
    let id: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!id.is_empty()).then_some(id)
}

fn query(u: &Url, key: &str) -> Option<String> {
    u.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.to_string())
}

pub const FILE_EXT: &[&str] = &[
    "ppt", "pptx", "pps", "ppsx", "pptm", "odp", "key", "pdf", "png", "jpg", "jpeg", "webp",
    "mp4", "m4v", "webm", "mov", "mkv", "avi", "wmv", "mpg", "mpeg",
];

pub fn ext_of_path(path: &str) -> Option<String> {
    let last = path.rsplit('/').next()?;
    let (_, ext) = last.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    FILE_EXT.contains(&ext.as_str()).then_some(ext)
}

/// ระบุชนิดลิงก์ (ไม่ต่อเน็ต)
pub fn classify(raw: &str) -> Result<Inspect, String> {
    let u = Url::parse(raw.trim()).map_err(|_| "ลิงก์ไม่ถูกต้อง — ต้องขึ้นต้นด้วย https:// หรือ http://".to_string())?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("รองรับเฉพาะลิงก์ http:// และ https://".into());
    }
    let host = u.host_str().unwrap_or("").to_ascii_lowercase();
    let path = u.path().to_string();
    let base = |source: &str| Inspect {
        source: source.into(),
        can_copy: false,
        can_live: true,
        recommended: "live".into(),
        download_url: None,
        live_kind: "web".into(),
        embed_url: Some(raw.trim().to_string()),
        is_playlist: false,
        needs_ytdlp: false,
        note: None,
    };

    // Google Slides
    if host == "docs.google.com" && path.starts_with("/presentation/d/") {
        let id = id_after(&path, "/presentation/d/").ok_or("ไม่พบรหัสไฟล์ใน Google Slides")?;
        return Ok(Inspect {
            can_copy: true,
            recommended: "copy".into(),
            download_url: Some(format!("https://docs.google.com/presentation/d/{id}/export/pdf")),
            embed_url: Some(format!("https://docs.google.com/presentation/d/{id}/embed?start=false&loop=false")),
            ..base("Google Slides")
        });
    }
    // Google Drive ไฟล์
    if host == "drive.google.com" {
        let id = id_after(&path, "/file/d/").or_else(|| query(&u, "id")).ok_or("ลิงก์ Google Drive นี้ไม่ใช่ไฟล์ (โฟลเดอร์ยังไม่รองรับ)")?;
        return Ok(Inspect {
            can_copy: true,
            can_live: true,
            recommended: "copy".into(),
            download_url: Some(format!("https://drive.usercontent.google.com/download?id={id}&export=download&confirm=t")),
            embed_url: Some(format!("https://drive.google.com/file/d/{id}/preview")),
            ..base("Google Drive")
        });
    }
    // Dropbox
    if host.ends_with("dropbox.com") {
        if path.starts_with("/sh/") || path.contains("/fo/") {
            return Err("ลิงก์โฟลเดอร์ Dropbox ยังไม่รองรับ — แชร์ทีละไฟล์".into());
        }
        let mut d = u.clone();
        let pairs: Vec<(String, String)> = d.query_pairs().filter(|(k, _)| k != "dl" && k != "raw").map(|(k, v)| (k.to_string(), v.to_string())).collect();
        d.query_pairs_mut().clear().extend_pairs(pairs).append_pair("dl", "1");
        return Ok(Inspect { can_copy: true, can_live: false, recommended: "copy".into(), download_url: Some(d.to_string()), embed_url: None, ..base("Dropbox") });
    }
    // OneDrive / SharePoint
    if host == "1drv.ms" || host.ends_with("onedrive.live.com") || host.ends_with("sharepoint.com") {
        let mut d = u.clone();
        if host != "1drv.ms" && query(&u, "download").is_none() {
            d.query_pairs_mut().append_pair("download", "1");
        }
        return Ok(Inspect {
            can_copy: true,
            can_live: false,
            recommended: "copy".into(),
            download_url: Some(d.to_string()),
            embed_url: None,
            note: Some("ต้องแชร์แบบ \"ทุกคนที่มีลิงก์\"".into()),
            ..base(if host.ends_with("sharepoint.com") { "SharePoint" } else { "OneDrive" })
        });
    }
    // YouTube
    let yt = host == "youtu.be" || host.ends_with("youtube.com");
    if yt {
        let list = query(&u, "list");
        let vid = if host == "youtu.be" { id_after(&path, "/") } else { query(&u, "v").or_else(|| id_after(&path, "/shorts/")).or_else(|| id_after(&path, "/embed/")) };
        let embed = match (&vid, &list) {
            (Some(v), _) => format!("https://www.youtube.com/embed/{v}?autoplay=1&controls=0&rel=0&playsinline=1&modestbranding=1"),
            (None, Some(l)) => format!("https://www.youtube.com/embed/videoseries?list={l}&autoplay=1&controls=0&rel=0&playsinline=1"),
            _ => return Err("ไม่พบรหัสวิดีโอหรือ playlist ในลิงก์ YouTube".into()),
        };
        return Ok(Inspect {
            can_copy: true,
            recommended: "live".into(),
            live_kind: "youtube".into(),
            embed_url: Some(embed),
            is_playlist: vid.is_none() && list.is_some(),
            needs_ytdlp: true,
            note: Some("ดึงมาเก็บต้องติดตั้ง yt-dlp และใช้ได้เฉพาะคลิปที่มีสิทธิ์ใช้".into()),
            ..base(if vid.is_none() && list.is_some() { "YouTube playlist" } else { "YouTube" })
        });
    }
    // Vimeo
    if host.ends_with("vimeo.com") {
        let id: String = path.split('/').filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())).last().unwrap_or("").into();
        let showcase = path.contains("/showcase/") || path.contains("/album/");
        if id.is_empty() && !showcase {
            return Err("ไม่พบรหัสวิดีโอในลิงก์ Vimeo".into());
        }
        return Ok(Inspect {
            can_copy: true,
            recommended: "live".into(),
            live_kind: "vimeo".into(),
            embed_url: (!showcase).then(|| format!("https://player.vimeo.com/video/{id}?autoplay=1&controls=0&dnt=1")),
            can_live: !showcase,
            is_playlist: showcase,
            needs_ytdlp: true,
            note: Some("ดึงมาเก็บต้องติดตั้ง yt-dlp".into()),
            ..base(if showcase { "Vimeo showcase" } else { "Vimeo" })
        });
    }
    // HLS / m3u / ไฟล์ตรง
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".m3u8") {
        return Ok(Inspect { can_copy: false, live_kind: "hls".into(), ..base("สตรีมสด HLS") });
    }
    if lower.ends_with(".m3u") {
        return Ok(Inspect {
            can_copy: true, can_live: false, recommended: "copy".into(), download_url: Some(raw.trim().into()),
            embed_url: None, is_playlist: true, ..base("Playlist (.m3u)")
        });
    }
    if let Some(ext) = ext_of_path(&lower) {
        return Ok(Inspect {
            can_copy: true, can_live: false, recommended: "copy".into(), download_url: Some(raw.trim().into()),
            embed_url: None, ..base(&format!("ไฟล์ .{ext}"))
        });
    }
    // หน้าเว็บทั่วไป: ลองดึงได้ด้วย (ถ้าลิงก์นั้นส่งไฟล์กลับมา)
    Ok(Inspect { can_copy: true, download_url: Some(raw.trim().into()), note: Some("บางเว็บไม่ยอมให้ฝังในหน้าอื่น จะเห็นหน้าว่าง".into()), ..base("หน้าเว็บ") })
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("PresentationStudio/2.0")
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()
        .expect("http client")
}

fn ext_from_content_type(ct: &str) -> Option<&'static str> {
    let ct = ct.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match ct.as_str() {
        "application/pdf" => "pdf",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow" => "ppsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.oasis.opendocument.presentation" => "odp",
        "video/mp4" => "mp4",
        "video/webm" => "webm",
        "video/quicktime" => "mov",
        "video/x-matroska" => "mkv",
        "video/x-msvideo" => "avi",
        "video/x-ms-wmv" => "wmv",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/webp" => "webp",
        "audio/x-mpegurl" | "audio/mpegurl" | "application/x-mpegurl" => "m3u",
        _ => return None,
    })
}

/// ชื่อไฟล์จาก Content-Disposition (รองรับ filename*=UTF-8'')
pub fn filename_from_disposition(cd: &str) -> Option<String> {
    for part in cd.split(';').map(str::trim) {
        if let Some(v) = part.strip_prefix("filename*=") {
            let v = v.trim_matches('"');
            let enc = v.split("''").nth(1).unwrap_or(v);
            if let Ok(s) = url::form_urlencoded::parse(format!("x={}", enc.replace('+', "%2B")).as_bytes()).next().map(|(_, v)| v.to_string()).ok_or(()) {
                return Some(s);
            }
        }
    }
    cd.split(';').map(str::trim).find_map(|p| p.strip_prefix("filename=")).map(|v| v.trim_matches('"').to_string())
}

pub struct Downloaded {
    pub ext: String,
    pub name: Option<String>,
    pub hash: String,
    pub size: u64,
}

/// ดาวน์โหลดไฟล์ไปที่ dest_dir/source.<ext> (ตรวจขนาดสูงสุด, ไม่รับหน้า HTML)
pub async fn download(http: &reqwest::Client, url: &str, dest_dir: &Path, max_bytes: u64) -> Result<Downloaded, String> {
    let mut res = http.get(url).send().await.map_err(|e| format!("เชื่อมต่อไม่ได้: {e}"))?;
    let status = res.status();
    if status.as_u16() == 401 || status.as_u16() == 403 || status.as_u16() == 404 {
        return Err(format!("ต้นทางตอบ {status} — ตรวจว่าลิงก์ถูกและแชร์แบบ \"ทุกคนที่มีลิงก์\""));
    }
    if !status.is_success() {
        return Err(format!("ต้นทางตอบ {status}"));
    }
    let headers = res.headers().clone();
    let ct = headers.get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    if ct.starts_with("text/html") {
        return Err("ลิงก์นี้เปิดเป็นหน้าเว็บ ไม่ใช่ไฟล์ — ตรวจว่าแชร์แบบ \"ทุกคนที่มีลิงก์\" หรือใช้โหมดแสดงสด".into());
    }
    if let Some(len) = res.content_length() {
        if len > max_bytes {
            return Err(format!("ไฟล์ใหญ่เกิน {} MB", max_bytes / 1024 / 1024));
        }
    }
    let name = headers.get(reqwest::header::CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()).and_then(filename_from_disposition);
    let final_path = res.url().path().to_string();
    let ext = name
        .as_deref()
        .and_then(ext_of_path)
        .or_else(|| ext_from_content_type(&ct).map(String::from))
        .or_else(|| ext_of_path(&final_path))
        .or_else(|| ext_of_path(&Url::parse(url).map(|u| u.path().to_string()).unwrap_or_default()))
        .or_else(|| final_path.to_ascii_lowercase().ends_with(".m3u").then(|| "m3u".to_string()))
        .ok_or_else(|| format!("ไม่รู้ชนิดไฟล์จากลิงก์นี้ ({})", if ct.is_empty() { "ไม่มี Content-Type" } else { &ct }))?;

    tokio::fs::create_dir_all(dest_dir).await.map_err(|e| e.to_string())?;
    let tmp = dest_dir.join("download.part");
    let mut f = tokio::fs::File::create(&tmp).await.map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    while let Some(chunk) = res.chunk().await.map_err(|e| format!("ดาวน์โหลดสะดุด: {e}"))? {
        size += chunk.len() as u64;
        if size > max_bytes {
            drop(f);
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(format!("ไฟล์ใหญ่เกิน {} MB", max_bytes / 1024 / 1024));
        }
        hasher.update(&chunk);
        f.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    f.flush().await.map_err(|e| e.to_string())?;
    drop(f);
    // ไฟล์ที่ขึ้นต้นด้วย HTML ทั้งที่ไม่ได้บอก Content-Type (หน้า "ยืนยันการดาวน์โหลด" ของบางเว็บ)
    let head = tokio::fs::read(&tmp).await.map(|b| b.iter().take(512).copied().collect::<Vec<u8>>()).unwrap_or_default();
    let head = String::from_utf8_lossy(&head).trim_start().to_ascii_lowercase();
    if ext != "m3u" && (head.starts_with("<!doctype html") || head.starts_with("<html")) {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err("ต้นทางส่งหน้าเว็บกลับมาแทนไฟล์ — ตรวจสิทธิ์การแชร์".into());
    }
    tokio::fs::rename(&tmp, dest_dir.join(format!("source.{ext}"))).await.map_err(|e| e.to_string())?;
    let hash = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(Downloaded { ext, name, hash, size })
}

/// อ่านไฟล์ .m3u → รายการ URL (ข้ามบรรทัดคอมเมนต์ / ลิงก์ที่ไม่ใช่ http)
pub fn parse_m3u(text: &str, base: &str) -> Vec<String> {
    let base = Url::parse(base).ok();
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| match (Url::parse(l), &base) {
            (Ok(u), _) => Some(u),
            (Err(_), Some(b)) => b.join(l).ok(),
            _ => None,
        })
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string())
        .take(200)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_slides_and_drive() {
        let g = classify("https://docs.google.com/presentation/d/1AbC_d-9/edit#slide=id.p").unwrap();
        assert_eq!(g.source, "Google Slides");
        assert_eq!(g.download_url.unwrap(), "https://docs.google.com/presentation/d/1AbC_d-9/export/pdf");
        assert_eq!(g.recommended, "copy");
        let d = classify("https://drive.google.com/file/d/XYZ123/view?usp=sharing").unwrap();
        assert!(d.download_url.unwrap().contains("id=XYZ123"));
        assert!(classify("https://drive.google.com/drive/folders/abc").is_err());
    }

    #[test]
    fn dropbox_onedrive() {
        let d = classify("https://www.dropbox.com/scl/fi/abc/deck.pptx?rlkey=k&dl=0").unwrap();
        let u = d.download_url.unwrap();
        assert!(u.contains("dl=1") && !u.contains("dl=0") && u.contains("rlkey=k"));
        assert!(!d.can_live);
        let o = classify("https://contoso.sharepoint.com/:p:/s/team/EAbc?e=x").unwrap();
        assert!(o.download_url.unwrap().contains("download=1"));
    }

    #[test]
    fn youtube_vimeo_hls_files_web() {
        let y = classify("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(y.live_kind, "youtube");
        assert!(y.embed_url.unwrap().contains("/embed/dQw4w9WgXcQ"));
        assert!(y.needs_ytdlp && !y.is_playlist);
        let yp = classify("https://www.youtube.com/playlist?list=PL123").unwrap();
        assert!(yp.is_playlist && yp.embed_url.unwrap().contains("videoseries?list=PL123"));
        assert!(classify("https://youtu.be/abc_DEF1").unwrap().embed_url.unwrap().contains("/embed/abc_DEF1"));
        assert!(classify("https://vimeo.com/123456").unwrap().embed_url.unwrap().contains("/video/123456"));
        assert_eq!(classify("https://cdn.example.com/live/index.m3u8").unwrap().live_kind, "hls");
        let f = classify("https://example.com/files/Deck%20Q4.PPTX").unwrap();
        assert!(f.can_copy && !f.can_live && f.source == "ไฟล์ .pptx");
        let m = classify("https://example.com/list.m3u").unwrap();
        assert!(m.is_playlist);
        let w = classify("https://vote.example.com/live").unwrap();
        assert_eq!((w.source.as_str(), w.recommended.as_str()), ("หน้าเว็บ", "live"));
        assert!(classify("ftp://x/y").is_err() && classify("not a url").is_err());
    }

    #[test]
    fn disposition_and_m3u() {
        assert_eq!(filename_from_disposition("attachment; filename=\"deck.pdf\"").as_deref(), Some("deck.pdf"));
        assert_eq!(
            filename_from_disposition("attachment; filename=\"x.pdf\"; filename*=UTF-8''%E0%B8%97%E0%B8%94.pdf").as_deref(),
            Some("ทด.pdf")
        );
        let list = parse_m3u("#EXTM3U\n#EXTINF:3,a\nclip1.mp4\nhttps://x.com/b.mp4\nfile:///etc/passwd\n", "https://h.com/dir/list.m3u");
        assert_eq!(list, vec!["https://h.com/dir/clip1.mp4", "https://x.com/b.mp4"]);
    }
}
