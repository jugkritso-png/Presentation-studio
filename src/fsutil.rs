//! เขียนไฟล์แบบไม่มีทางเหลือไฟล์ครึ่ง ๆ กลาง ๆ (ไฟดับ / ดิสก์เต็มระหว่างเขียน)
//! เขียนลงไฟล์ชั่วคราวข้าง ๆ → fsync → rename ทับของเดิม (rename ในโฟลเดอร์เดียวกันเป็น atomic)

use std::io::Write;
use std::path::{Path, PathBuf};

fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".tmp-{}", std::process::id()));
    path.with_file_name(name)
}

/// เขียนแทนไฟล์เดิมทั้งไฟล์ ถ้าไม่สำเร็จไฟล์เดิมยังอยู่ครบ
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = tmp_path(path);
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub async fn write_atomic_async(path: PathBuf, bytes: Vec<u8>) -> std::io::Result<()> {
    tokio::task::spawn_blocking(move || write_atomic(&path, &bytes))
        .await
        .unwrap_or_else(|e| Err(std::io::Error::other(e.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_whole_file_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("ps-atomic-{}", rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("state.json");
        write_atomic(&f, b"{\"a\":1}").unwrap();
        write_atomic(&f, b"{\"b\":2}").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"{\"b\":2}");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names.len(), 1, "ไม่มีไฟล์ชั่วคราวค้าง: {names:?}");
        // เขียนไม่ได้ (โฟลเดอร์ไม่มีแล้ว) = ผิดพลาด ไม่ panic
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(write_atomic(&f, b"x").is_err());
    }
}
