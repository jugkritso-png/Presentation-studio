//! การยืนยันตัวตนสำหรับใช้งานผ่านอินเทอร์เน็ต
//!
//! - ผู้ควบคุม: ล็อกอินด้วยรหัสผ่าน → คุกกี้ session ที่เซ็นด้วย HMAC (ไม่ต้องเก็บ session บนเซิร์ฟเวอร์)
//!   เครื่องมือภายนอก (Companion / สคริปต์) ใช้ header `x-access-key: <รหัสผ่าน>` ได้
//! - จอ output: ใช้โทเคนลับในลิงก์ `?t=...` (OBS ล็อกอินเองไม่ได้) ได้สิทธิ์ดูอย่างเดียว
//! - ถ้าไม่ได้ตั้งรหัสผ่าน ระบบเปิดใช้ได้เลยแบบในวง LAN เหมือนเดิม

use axum::http::{header, HeaderMap};
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE: &str = "ps_session";
pub const OUTPUT_COOKIE: &str = "ps_out";
pub const REMOTE_COOKIE: &str = "ps_remote";
const SESSION_DAYS: u64 = 30;
const MAX_FAILS: u32 = 10;
const FAIL_WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Access {
    None,
    /// ดูอย่างเดียว (จอ output / จอผู้พูด)
    Output,
    /// รีโมตมือถือ: เปลี่ยนสไลด์ จอดำ เรียกทีม ได้เท่านั้น
    Remote,
    Admin,
}

pub struct Auth {
    password: Option<String>,
    secret: Vec<u8>,
    pub output_token: String,
    pub remote_token: String,
    fails: Mutex<HashMap<String, (u32, Instant)>>,
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn random_hex(n: usize) -> String {
    (0..n).map(|_| format!("{:02x}", rand::random::<u8>())).collect()
}

/// เทียบสตริงแบบใช้เวลาคงที่ (กันการเดาจากเวลาตอบกลับ)
pub fn ct_eq(a: &str, b: &str) -> bool {
    let ha = Sha256::digest(a.as_bytes());
    let hb = Sha256::digest(b.as_bytes());
    ha.iter().zip(hb.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Auth {
    /// โหลดหรือสร้าง secret + output token ใน `data/secret.json`
    pub fn load(data_dir: &Path, password: Option<String>, output_token_env: Option<String>) -> Self {
        let file = data_dir.join("secret.json");
        let saved: serde_json::Value = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let secret = saved["secret"].as_str().map(String::from).unwrap_or_else(|| random_hex(32));
        let token = output_token_env
            .or_else(|| saved["outputToken"].as_str().map(String::from))
            .unwrap_or_else(|| random_hex(12));
        let remote = saved["remoteToken"].as_str().map(String::from).unwrap_or_else(|| random_hex(12));
        let out = serde_json::json!({ "secret": secret, "outputToken": token, "remoteToken": remote });
        if out != saved {
            let _ = crate::fsutil::write_atomic(&file, &serde_json::to_vec_pretty(&out).unwrap_or_default());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
            }
        }
        // เปลี่ยนรหัสผ่านแล้ว session เก่าทั้งหมดใช้ไม่ได้ทันที
        let mut key = secret.into_bytes();
        if let Some(p) = &password {
            key.extend_from_slice(Sha256::digest(p.as_bytes()).as_slice());
        }
        Self { password, secret: key, output_token: token, remote_token: remote, fails: Mutex::new(HashMap::new()) }
    }

    pub fn enabled(&self) -> bool {
        self.password.is_some()
    }

    fn sign(&self, expiry: u64) -> String {
        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("hmac key");
        mac.update(format!("session:{expiry}").as_bytes());
        mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn new_session(&self) -> (String, u64) {
        let max_age = SESSION_DAYS * 86400;
        let expiry = now_secs() + max_age;
        (format!("{expiry}.{}", self.sign(expiry)), max_age)
    }

    fn session_valid(&self, value: &str) -> bool {
        let Some((exp, sig)) = value.split_once('.') else { return false };
        let Ok(exp) = exp.parse::<u64>() else { return false };
        exp > now_secs() && ct_eq(sig, &self.sign(exp))
    }

    pub fn check_password(&self, given: &str) -> bool {
        self.password.as_deref().is_some_and(|p| ct_eq(p, given))
    }

    /// ระดับสิทธิ์ของคำขอนี้ (คุกกี้ / header / query)
    pub fn access(&self, headers: &HeaderMap, query_key: Option<&str>, query_token: Option<&str>, query_remote: Option<&str>) -> Access {
        if self.password.is_none() {
            return Access::Admin;
        }
        if cookie(headers, SESSION_COOKIE).is_some_and(|v| self.session_valid(v)) {
            return Access::Admin;
        }
        let key = headers.get("x-access-key").and_then(|v| v.to_str().ok()).or(query_key);
        if key.is_some_and(|k| self.check_password(k)) {
            return Access::Admin;
        }
        let remote = query_remote.or_else(|| cookie(headers, REMOTE_COOKIE));
        if remote.is_some_and(|t| ct_eq(t, &self.remote_token)) {
            return Access::Remote;
        }
        let token = query_token
            .or_else(|| headers.get("x-output-token").and_then(|v| v.to_str().ok()))
            .or_else(|| cookie(headers, OUTPUT_COOKIE));
        if token.is_some_and(|t| ct_eq(t, &self.output_token)) {
            return Access::Output;
        }
        Access::None
    }

    pub fn is_output_token(&self, t: &str) -> bool {
        ct_eq(t, &self.output_token)
    }

    pub fn is_remote_token(&self, t: &str) -> bool {
        ct_eq(t, &self.remote_token)
    }

    // ---- ป้องกันการเดารหัสผ่าน ----
    pub fn locked_out(&self, ip: &str) -> bool {
        let mut fails = self.fails.lock().unwrap();
        fails.retain(|_, (_, at)| at.elapsed() < FAIL_WINDOW);
        fails.get(ip).is_some_and(|(n, _)| *n >= MAX_FAILS)
    }

    pub fn record_fail(&self, ip: &str) {
        let mut fails = self.fails.lock().unwrap();
        let e = fails.entry(ip.to_string()).or_insert((0, Instant::now()));
        e.0 += 1;
    }

    pub fn clear_fails(&self, ip: &str) {
        self.fails.lock().unwrap().remove(ip);
    }
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// คำขอมาทาง HTTPS ไหม (ตรงหรือผ่าน proxy/tunnel)
pub fn is_https(headers: &HeaderMap) -> bool {
    headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https")
        || headers.get("cf-visitor").and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("https"))
}

pub fn set_cookie(name: &str, value: &str, max_age: u64, secure: bool) -> String {
    format!(
        "{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{}",
        if secure { "; Secure" } else { "" }
    )
}

/// IP ของผู้ใช้จริง (ผ่าน Cloudflare / reverse proxy)
pub fn client_ip(headers: &HeaderMap, fallback: &str) -> String {
    headers
        .get("cf-connecting-ip")
        .or_else(|| headers.get("x-forwarded-for"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

/// กันเว็บอื่นแอบส่งคำสั่ง (CSRF / cross-site WebSocket): ถ้ามี Origin ต้องเป็นโฮสต์เดียวกัน
pub fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return true };
    let Some(host) = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let origin_host = origin.split("://").nth(1).unwrap_or("");
    origin_host.eq_ignore_ascii_case(host)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn auth(pw: Option<&str>) -> Auth {
        let dir = std::env::temp_dir().join(format!("ps-auth-test-{}", random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        Auth::load(&dir, pw.map(String::from), Some("tok123".into()))
    }

    #[test]
    fn open_without_password() {
        assert_eq!(auth(None).access(&HeaderMap::new(), None, None, None), Access::Admin);
    }

    #[test]
    fn session_cookie_roundtrip_and_tamper() {
        let a = auth(Some("secret"));
        let (cookie_val, _) = a.new_session();
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_str(&format!("x=1; {SESSION_COOKIE}={cookie_val}")).unwrap());
        assert_eq!(a.access(&h, None, None, None), Access::Admin);
        let tampered = cookie_val.replacen('1', "2", 1);
        h.insert(header::COOKIE, HeaderValue::from_str(&format!("{SESSION_COOKIE}={tampered}")).unwrap());
        assert_eq!(a.access(&h, None, None, None), Access::None);
        // รหัสผ่านใหม่ = session เดิมใช้ไม่ได้
        let b = Auth { password: Some("other".into()), ..auth(Some("x")) };
        assert!(!b.session_valid(&cookie_val));
    }

    #[test]
    fn output_token_and_key() {
        let a = auth(Some("secret"));
        assert_eq!(a.access(&HeaderMap::new(), None, Some("tok123"), None), Access::Output);
        assert_eq!(a.access(&HeaderMap::new(), None, Some("wrong"), None), Access::None);
        assert_eq!(a.access(&HeaderMap::new(), Some("secret"), None, None), Access::Admin);
        // โทเคนรีโมตเป็นคนละตัวกับโทเคนจอ และสิทธิ์สูงกว่าจอแต่ต่ำกว่าผู้ควบคุม
        let r = a.remote_token.clone();
        assert_ne!(r, a.output_token);
        assert_eq!(a.access(&HeaderMap::new(), None, None, Some(&r)), Access::Remote);
        assert_eq!(a.access(&HeaderMap::new(), None, None, Some("tok123")), Access::None);
        assert!(Access::Output < Access::Remote && Access::Remote < Access::Admin);
    }

    #[test]
    fn lockout_after_many_failures() {
        let a = auth(Some("secret"));
        for _ in 0..MAX_FAILS {
            assert!(!a.locked_out("1.2.3.4"));
            a.record_fail("1.2.3.4");
        }
        assert!(a.locked_out("1.2.3.4"));
        assert!(!a.locked_out("5.6.7.8"));
    }

    #[test]
    fn origin_check() {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, HeaderValue::from_static("studio.example.com"));
        assert!(same_origin(&h));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://studio.example.com"));
        assert!(same_origin(&h));
        h.insert(header::ORIGIN, HeaderValue::from_static("https://evil.example"));
        assert!(!same_origin(&h));
    }
}
