//! ค้นหาเซิร์ฟเวอร์ในวง LAN อัตโนมัติ (แอป Android ไม่ต้องพิมพ์ IP)
//!
//! แอปส่ง UDP broadcast ข้อความ `PS-DISCOVER` ไปที่พอร์ต 38200
//! เซิร์ฟเวอร์ตอบกลับเฉพาะผู้ถาม เป็น JSON: `{"app":"presentation-studio","v":1,"name":…,"port":…,"auth":…}`
//! ปิดได้ด้วย `DISCOVERY=0` · เปลี่ยนพอร์ตด้วย `DISCOVERY_PORT`

use serde_json::json;

pub const DEFAULT_PORT: u16 = 38200;
const QUERY: &[u8] = b"PS-DISCOVER";

/// ชื่อที่แสดงในรายการเซิร์ฟเวอร์ของแอป
pub fn server_name() -> String {
    ["PS_NAME", "COMPUTERNAME", "HOSTNAME"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .chain(std::fs::read_to_string("/etc/hostname").ok())
        .map(|s| s.trim().chars().take(64).collect::<String>())
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "Presentation Studio".into())
}

/// คำตอบของเซิร์ฟเวอร์นี้ (ไม่มีข้อมูลลับ: ชื่อ พอร์ต และบอกว่าต้องล็อกอินไหม)
pub fn reply(name: &str, port: u16, auth: bool) -> Vec<u8> {
    json!({ "app": "presentation-studio", "v": 1, "name": name, "port": port, "auth": auth, "version": env!("CARGO_PKG_VERSION") })
        .to_string()
        .into_bytes()
}

pub fn is_query(buf: &[u8]) -> bool {
    buf.starts_with(QUERY)
}

/// รับคำถามแล้วตอบไปเรื่อย ๆ (เปิดพอร์ตไม่ได้ = ข้ามไป เซิร์ฟเวอร์ยังทำงานตามปกติ)
pub async fn serve(udp_port: u16, http_port: u16, auth: bool) {
    let sock = match tokio::net::UdpSocket::bind(("0.0.0.0", udp_port)).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("  ⚠ เปิดการค้นหาอัตโนมัติ (UDP {udp_port}) ไม่ได้: {e}");
            return;
        }
    };
    let answer = reply(&server_name(), http_port, auth);
    let mut buf = [0u8; 64];
    loop {
        let Ok((n, from)) = sock.recv_from(&mut buf).await else { continue };
        if is_query(&buf[..n]) {
            let _ = sock.send_to(&answer, from).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_is_json_without_secrets() {
        let v: serde_json::Value = serde_json::from_slice(&reply("Studio A", 3000, true)).unwrap();
        assert_eq!(v["app"], "presentation-studio");
        assert_eq!(v["port"], 3000);
        assert_eq!(v["auth"], true);
        assert!(is_query(b"PS-DISCOVER"));
        assert!(!is_query(b"hello"));
    }

    #[tokio::test]
    async fn answers_over_udp() {
        let port = 38000 + (rand::random::<u16>() % 1000);
        tokio::spawn(serve(port, 3123, false));
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let c = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        c.send_to(b"PS-DISCOVER", ("127.0.0.1", port)).await.unwrap();
        let mut buf = [0u8; 512];
        let (n, _) = tokio::time::timeout(std::time::Duration::from_secs(2), c.recv_from(&mut buf)).await.unwrap().unwrap();
        let v: serde_json::Value = serde_json::from_slice(&buf[..n]).unwrap();
        assert_eq!(v["port"], 3123);
    }
}
