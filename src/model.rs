//! ข้อมูลหลักของระบบ: คลังงานนำเสนอ, สถานะ Program/Preview และการตั้งค่า Output
//! รูปแบบ JSON ตรงกับหน้าเว็บ (camelCase) ทุกฟิลด์

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlideRef {
    pub pid: String,
    pub slide: u32,
}

/// วิดีโอบนสไลด์ ตำแหน่งเป็นสัดส่วนของสไลด์ (0..1)
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub id: String,
    pub slide: u32,
    pub file: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub autoplay: bool,
    #[serde(rename = "loop")]
    pub looped: bool,
    pub muted: bool,
    pub volume: f64,
    #[serde(default)]
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub id: String,
    pub name: String,
    pub original_name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub size: u64,
    /// processing | ready | error
    pub status: String,
    pub pages: u32,
    pub created_at: u64,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slide_ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_ext: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convert_ms: Option<u64>,
    #[serde(default)]
    pub videos: Vec<VideoInfo>,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// โน้ตผู้พูดต่อหน้า (index 0 = หน้า 1)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// มีค่าเมื่อรายการนี้เป็น Playlist (kind = "playlist")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist: Option<PlaylistDef>,
    /// มาจากลิงก์ภายนอก
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<crate::links::LinkInfo>,
    /// เวอร์ชันของไฟล์ภาพ/วิดีโอ เพิ่มทุกครั้งที่แปลงใหม่ (ใช้ล้างแคชของเบราว์เซอร์)
    #[serde(default)]
    pub rev: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlaylistItem {
    pub pid: String,
}

/// การตั้งค่า Playlist: แต่ละ "หน้า" คือคลิปหนึ่งรายการจากคลัง
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlaylistDef {
    pub items: Vec<PlaylistItem>,
    /// เมื่อจบแต่ละคลิป: continue = เล่นคลิปถัดไป, cue = ค้างเฟรมสุดท้ายรอสั่ง, black = ตัดดำรอสั่ง
    pub end_mode: String,
    /// จบคลิปสุดท้ายแล้ววนกลับคลิปแรก
    #[serde(rename = "loop")]
    pub looped: bool,
    pub shuffle: bool,
    /// จบทั้งลิสต์ (ไม่วน): hold = ค้างคลิปสุดท้าย, return = กลับไปสไลด์ก่อนเริ่ม Playlist
    pub after_end: String,
    /// เวลาแสดงภาพนิ่งใน Playlist (วินาที)
    pub image_seconds: f64,
}

impl Default for PlaylistDef {
    fn default() -> Self {
        Self { items: vec![], end_mode: "continue".into(), looped: false, shuffle: false, after_end: "hold".into(), image_seconds: 10.0 }
    }
}

impl Meta {
    pub fn is_ready(&self) -> bool {
        self.status == "ready"
    }

}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputSettings {
    pub label: String,
    /// contain | cover | fill
    pub fit: String,
    /// สี หรือ "transparent"
    pub background: String,
    /// fade | cut
    pub transition: String,
    pub transition_ms: i64,
    pub scale: i64,
    pub align_x: i64,
    pub align_y: i64,
    pub canvas_width: i64,
    pub canvas_height: i64,
    pub offset_x: i64,
    pub offset_y: i64,
    pub radius: i64,
    pub blackout: bool,
    pub freeze: bool,
    pub frozen: Option<SlideRef>,
    pub test_pattern: bool,
    /// จอนี้ส่งเสียงวิดีโอไหม
    pub audio: bool,
    pub volume: i64,
    /// แหล่งภาพของจอนี้: pgm (ตาม Program) | bg (ฉากหลัง) | loop (Playlist วน) | black (จอดำ)
    pub source: String,
    /// กราฟิกที่ซ้อนบนจอนี้: l3 (ชื่อผู้พูด) | logo | count (นับถอยหลัง)
    pub gfx: Vec<String>,
}

pub const OUTPUT_SOURCES: [&str; 4] = ["pgm", "bg", "loop", "black"];
pub const GFX_KINDS: [&str; 3] = ["l3", "logo", "count"];

/// กราฟิกซ้อนและแหล่งภาพที่ใช้ร่วมกันทุกจอ
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Graphics {
    /// ชื่อผู้พูด (Lower third)
    pub l3_name: String,
    pub l3_title: String,
    pub l3_on: bool,
    /// เวลาที่แสดงชื่อ (ms) ใช้ซ่อนอัตโนมัติ
    pub l3_since: i64,
    /// ซ่อนเองหลังกี่วินาที (0 = ค้างไว้)
    pub l3_auto: u32,
    /// โลโก้: รายการภาพในคลัง
    pub logo_pid: Option<String>,
    pub logo_opacity: u32,
    /// tl | tr | bl | br
    pub logo_pos: String,
    /// ความสูงเป็น % ของจอ
    pub logo_size: u32,
    /// นับถอยหลังถึงเวลา "HH:MM"
    pub count_to: String,
    pub count_label: String,
    /// ฉากหลัง (สำหรับจอที่ตั้งแหล่งภาพเป็น bg)
    pub bg: Option<SlideRef>,
    /// Playlist ที่วนบนจอที่ตั้งแหล่งภาพเป็น loop
    pub loop_pid: Option<String>,
    /// จุดเริ่มนับรอบของ Playlist วน (ทุกจอเล่นตรงกัน)
    pub loop_since: i64,
}

impl Default for Graphics {
    fn default() -> Self {
        Self {
            l3_name: String::new(),
            l3_title: String::new(),
            l3_on: false,
            l3_since: 0,
            l3_auto: 8,
            logo_pid: None,
            logo_opacity: 90,
            logo_pos: "tr".into(),
            logo_size: 10,
            count_to: String::new(),
            count_label: "เริ่มงานใน".into(),
            bg: None,
            loop_pid: None,
            loop_since: 0,
        }
    }
}

impl Default for OutputSettings {
    fn default() -> Self {
        Self {
            label: "Output".into(),
            fit: "contain".into(),
            background: "#000000".into(),
            transition: "fade".into(),
            transition_ms: 400,
            scale: 100,
            align_x: 50,
            align_y: 50,
            canvas_width: 0,
            canvas_height: 0,
            offset_x: 0,
            offset_y: 0,
            radius: 0,
            blackout: false,
            freeze: false,
            frozen: None,
            test_pattern: false,
            audio: false,
            volume: 100,
            source: "pgm".into(),
            gfx: Vec::new(),
        }
    }
}

impl OutputSettings {
    pub fn for_name(name: &str) -> Self {
        let label = match name {
            "led" => "จอ LED",
            "stream" => "Live Stream",
            other => other,
        };
        // ค่าเริ่มต้น: เสียงออกทาง Live Stream, จอ LED ปิดเสียง (ใช้เสียงจากมิกเซอร์)
        Self { label: label.into(), audio: name == "stream", ..Default::default() }
    }
}

/// สถานะการเล่นของวิดีโอหนึ่งตัว
/// กำลังเล่น: ตำแหน่ง = (เวลาเซิร์ฟเวอร์ - base) / 1000 วินาที, หยุด: ตำแหน่ง = pos
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PlayState {
    pub playing: bool,
    pub base: i64,
    pub pos: f64,
    pub started: bool,
}

impl PlayState {
    fn position(&self, now: i64) -> f64 {
        if self.playing { ((now - self.base) as f64 / 1000.0).max(0.0) } else { self.pos }
    }
}

/// วิดีโอของสไลด์ที่อยู่บน Program
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct MediaState {
    pub pid: String,
    pub slide: u32,
    pub videos: BTreeMap<String, PlayState>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// กดถัดไปบนสไลด์ที่มีวิดีโอแบบ "คลิกเพื่อเล่น" จะเล่นวิดีโอก่อน (แบบ PowerPoint)
    pub next_plays_video: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { next_plays_video: true }
    }
}

/// เวลาหน่วงก่อนเริ่มเล่น ให้ทุกจอได้รับคำสั่งและเริ่มพร้อมกัน
const START_LEAD_MS: i64 = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioState {
    pub program: Option<SlideRef>,
    pub preview: Option<SlideRef>,
    pub outputs: BTreeMap<String, OutputSettings>,
    pub media: Option<MediaState>,
    pub settings: Settings,
    /// Playlist ที่กำลังอยู่บน Program
    pub playlist: Option<PlaylistRun>,
    /// ลำดับรายการของงาน
    pub rundown: Rundown,
    /// ข้อความจากผู้ควบคุมถึงผู้พูด (ว่าง = ไม่มี)
    pub message: String,
    /// กราฟิกซ้อนและแหล่งภาพเสริม
    pub graphics: Graphics,
}

/// หนึ่งช่วงในลำดับรายการ (Rundown)
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RundownItem {
    pub id: String,
    pub title: String,
    /// สื่อที่เปิดเมื่อถึงช่วงนี้ (สไลด์ / คลิป / Playlist / หน้าเว็บ) ไม่มี = ช่วงพูดเปล่า
    pub pid: Option<String>,
    /// หน้าเริ่มต้นของสื่อ
    pub slide: u32,
    pub presenter: String,
    /// เวลาตามแผน (วินาที)
    pub planned: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Rundown {
    pub title: String,
    /// เวลาเริ่มงานตามแผน "HH:MM" (ว่าง = นับจากกด GO ครั้งแรก)
    pub start_time: String,
    pub items: Vec<RundownItem>,
    /// ช่วงที่กำลังออกอากาศ
    pub current: Option<String>,
    /// เวลาเซิร์ฟเวอร์ที่ช่วงปัจจุบันเริ่ม (ms)
    pub item_started: i64,
    pub show_started: Option<i64>,
    /// กำลังพักงาน (Hold) ตั้งแต่เวลานี้
    pub held_at: Option<i64>,
    /// เวลาจริงของช่วงที่จบแล้ว (ms)
    pub actuals: BTreeMap<String, i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistRun {
    pub pid: String,
    /// Program ก่อนเริ่ม Playlist (ใช้กับ afterEnd = return)
    pub return_ref: Option<SlideRef>,
    /// ตัดดำหลังจบคลิป (end_mode = black)
    pub black: bool,
    /// คลิปที่จัดการตอนจบไปแล้ว (กันทำซ้ำ)
    pub handled: Option<u32>,
    /// เวลาเริ่มคลิปปัจจุบัน (ใช้กับภาพนิ่ง)
    pub item_started: i64,
}

impl Default for StudioState {
    fn default() -> Self {
        let mut outputs = BTreeMap::new();
        for n in ["led", "stream"] {
            outputs.insert(n.to_string(), OutputSettings::for_name(n));
        }
        Self { program: None, preview: None, outputs, media: None, settings: Settings::default(), playlist: None, rundown: Rundown::default(), message: String::new(), graphics: Graphics::default() }
    }
}

pub fn valid_output_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// ผลของคำสั่งจากหน้าควบคุม
pub enum CmdOutcome {
    Nothing,
    StateChanged,
    /// ค่าวิดีโอใน presentation นี้เปลี่ยน → บันทึก meta + ส่งคลังใหม่
    LibraryChanged(String),
    /// ทั้งคลังและสถานะเปลี่ยน (แก้ Playlist ที่อยู่บน Program)
    LibraryAndState(String),
    Identify(Option<String>),
}

/// คลัง + สถานะ (อยู่ใต้ Mutex เดียวกัน)
#[derive(Default)]
pub struct Studio {
    pub library: HashMap<String, Meta>,
    pub state: StudioState,
}

impl Studio {
    /// หลังไฟล์ถูกแปลงใหม่ (จำนวนหน้าอาจเปลี่ยน) ให้การอ้างอิงที่เกินหน้าสุดท้ายชี้หน้าสุดท้ายแทน
    pub fn revalidate(&mut self, now: i64) -> bool {
        let fix = |lib: &HashMap<String, Meta>, r: &mut Option<SlideRef>| -> bool {
            let Some(x) = r.as_mut() else { return false };
            match lib.get(&x.pid) {
                Some(p) if p.is_ready() && p.pages > 0 => {
                    if x.slide > p.pages { x.slide = p.pages; true } else { false }
                }
                Some(p) if p.status == "processing" => false,
                _ => { *r = None; true }
            }
        };
        let mut changed = fix(&self.library, &mut self.state.program);
        changed |= fix(&self.library, &mut self.state.preview);
        for o in self.state.outputs.values_mut() {
            changed |= fix(&self.library, &mut o.frozen);
        }
        if changed {
            self.state.media = None;
            self.sync_media(now);
        }
        changed
    }

    /// รายการนี้ถูกใช้อยู่บนจอไหม (Program/Preview/Freeze รวมคลิปใน Playlist)
    pub fn in_use(&self, pid: &str) -> bool {
        let mut refs: Vec<&SlideRef> = vec![];
        refs.extend(self.state.program.iter());
        refs.extend(self.state.preview.iter());
        refs.extend(self.state.outputs.values().filter_map(|o| o.frozen.as_ref()));
        refs.into_iter().any(|r| r.pid == pid || self.resolve(r).is_some_and(|(m, _)| m.id == pid))
    }

    pub fn library_list(&self) -> Vec<&Meta> {
        let mut v: Vec<&Meta> = self.library.values().collect();
        v.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        v
    }

    pub fn is_valid_ref(&self, r: &SlideRef) -> bool {
        self.library
            .get(&r.pid)
            .map(|p| p.is_ready() && r.slide >= 1 && r.slide <= p.pages)
            .unwrap_or(false)
    }

    fn clamp_ref(&self, pid: &str, slide: i64) -> Option<SlideRef> {
        let p = self.library.get(pid)?;
        if !p.is_ready() || p.pages == 0 {
            return None;
        }
        Some(SlideRef { pid: pid.to_string(), slide: slide.clamp(1, p.pages as i64) as u32 })
    }

    fn next_of(&self, r: &SlideRef) -> Option<SlideRef> {
        let p = self.library.get(&r.pid)?;
        Some(SlideRef { pid: r.pid.clone(), slide: (r.slide + 1).min(p.pages) })
    }

    /// ลบการอ้างอิงถึง presentation ที่ถูกลบ คืนค่า true ถ้าสถานะเปลี่ยน
    pub fn forget(&mut self, pid: &str) -> bool {
        let mut changed = false;
        for it in self.state.rundown.items.iter_mut().filter(|it| it.pid.as_deref() == Some(pid)) {
            it.pid = None;
            changed = true;
        }
        for r in [&mut self.state.program, &mut self.state.preview] {
            if r.as_ref().is_some_and(|x| x.pid == pid) {
                *r = None;
                changed = true;
            }
        }
        if self.state.media.as_ref().is_some_and(|m| m.pid == pid) {
            self.state.media = None;
            changed = true;
        }
        for o in self.state.outputs.values_mut() {
            if o.frozen.as_ref().is_some_and(|x| x.pid == pid) {
                o.frozen = None;
                changed = true;
            }
        }
        let g = &mut self.state.graphics;
        if g.logo_pid.as_deref() == Some(pid) {
            g.logo_pid = None;
            changed = true;
        }
        if g.loop_pid.as_deref() == Some(pid) {
            g.loop_pid = None;
            changed = true;
        }
        if g.bg.as_ref().is_some_and(|r| r.pid == pid) {
            g.bg = None;
            changed = true;
        }
        changed
    }

    /// หน้าของ Playlist → (รายการต้นทาง, หน้าที่ 1) / หน้าปกติ → ตัวเอง
    pub fn resolve(&self, r: &SlideRef) -> Option<(&Meta, u32)> {
        let p = self.library.get(&r.pid)?;
        match &p.playlist {
            Some(def) => {
                let item = def.items.get((r.slide as usize).checked_sub(1)?)?;
                Some((self.library.get(&item.pid)?, 1))
            }
            None => Some((p, r.slide)),
        }
    }

    fn videos_on(&self, r: &SlideRef) -> Vec<&VideoInfo> {
        self.resolve(r).map(|(p, slide)| p.videos.iter().filter(|v| v.slide == slide).collect()).unwrap_or_default()
    }

    fn playlist_def(&self, pid: &str) -> Option<&PlaylistDef> {
        self.library.get(pid).and_then(|p| p.playlist.as_ref())
    }

    /// คลิปถัดไปของ Playlist (สุ่ม/วนตามการตั้งค่า) None = จบลิสต์
    fn playlist_next(&self, r: &SlideRef) -> Option<u32> {
        let def = self.playlist_def(&r.pid)?;
        let n = def.items.len() as u32;
        if n == 0 {
            return None;
        }
        if def.shuffle && n > 1 {
            let k = rand::random::<u32>() % (n - 1) + 1; // ไม่ซ้ำคลิปเดิม
            return Some((r.slide - 1 + k) % n + 1);
        }
        if r.slide < n {
            Some(r.slide + 1)
        } else if def.looped {
            Some(1)
        } else {
            None
        }
    }

    /// คืนรายการ Playlist ที่แก้ไขไป (ต้องบันทึก meta)
    pub fn remove_from_playlists(&mut self, pid: &str) -> Vec<String> {
        let affected: Vec<String> = self
            .library
            .values()
            .filter(|p| p.playlist.as_ref().is_some_and(|d| d.items.iter().any(|i| i.pid == pid)))
            .map(|p| p.id.clone())
            .collect();
        for pl in &affected {
            let items: Vec<Value> = self.playlist_def(pl).map(|d| {
                d.items.iter().filter(|i| i.pid != pid).map(|i| Value::String(i.pid.clone())).collect()
            }).unwrap_or_default();
            // ใช้ตัวแก้ Playlist ตัวเดียวกัน: คลิปที่ออกอากาศอยู่ตามไปถูกตำแหน่ง ถ้าเป็นคลิปที่ถูกลบจะล้าง Program
            let on_air_deleted = self.state.program.as_ref().filter(|r| &r.pid == pl).is_some_and(|r| {
                self.playlist_def(pl).and_then(|d| d.items.get(r.slide as usize - 1)).is_some_and(|i| i.pid == pid)
            });
            self.playlist_update(pl, &serde_json::json!({ "items": items }));
            if on_air_deleted {
                self.state.program = None;
            }
        }
        affected
    }

    /// สถานะ Playlist ตาม Program ปัจจุบัน
    fn sync_playlist(&mut self, prev_program: Option<SlideRef>, now: i64) {
        let Some(r) = self.state.program.clone().filter(|r| self.playlist_def(&r.pid).is_some()) else {
            self.state.playlist = None;
            return;
        };
        match self.state.playlist.as_mut().filter(|run| run.pid == r.pid) {
            Some(run) => {
                if prev_program.as_ref() != Some(&r) {
                    run.item_started = now;
                    run.handled = None;
                    run.black = false;
                }
            }
            None => {
                let return_ref = prev_program.filter(|p| p.pid != r.pid);
                self.state.playlist = Some(PlaylistRun { pid: r.pid, return_ref, black: false, handled: None, item_started: now });
            }
        }
    }

    /// เรียกทุก ~100 ms: ซ่อนชื่อผู้พูดเมื่อครบเวลา และจัดการตอนคลิปใน Playlist เล่นจบ คืน true ถ้าสถานะเปลี่ยน
    pub fn tick(&mut self, now: i64) -> bool {
        let g = &mut self.state.graphics;
        let hid = g.l3_on && g.l3_auto > 0 && now - g.l3_since >= g.l3_auto as i64 * 1000;
        if hid {
            g.l3_on = false;
        }
        self.tick_playlist(now) || hid
    }

    fn tick_playlist(&mut self, now: i64) -> bool {
        let Some(r) = self.state.program.clone() else { return false };
        let Some(def) = self.playlist_def(&r.pid).cloned() else { return false };
        let Some(run) = self.state.playlist.clone() else { return false };
        if run.handled == Some(r.slide) || run.black {
            return false;
        }
        let Some((item, slide)) = self.resolve(&r) else { return false };
        let end_at = match item.videos.iter().find(|v| v.slide == slide) {
            Some(v) => {
                let Some(ps) = self.state.media.as_ref().and_then(|m| m.videos.get(&v.id)) else { return false };
                let Some(d) = v.duration else { return false };
                if !ps.playing || v.looped {
                    return false;
                }
                ps.base + (d * 1000.0) as i64
            }
            None => run.item_started + (def.image_seconds.max(1.0) * 1000.0) as i64,
        };
        if now < end_at {
            return false;
        }
        if let Some(run) = self.state.playlist.as_mut() {
            run.handled = Some(r.slide);
        }
        match def.end_mode.as_str() {
            "cue" => true, // ค้างเฟรมสุดท้าย รอผู้ควบคุม
            "black" => {
                if let Some(run) = self.state.playlist.as_mut() {
                    run.black = true;
                }
                true
            }
            _ => {
                self.playlist_advance(&r, now);
                true
            }
        }
    }

    fn playlist_advance(&mut self, r: &SlideRef, now: i64) {
        let prev = self.state.program.clone();
        match self.playlist_next(r) {
            Some(next) => {
                let nr = SlideRef { pid: r.pid.clone(), slide: next };
                self.state.preview = self.playlist_next(&nr).map(|s| SlideRef { pid: r.pid.clone(), slide: s });
                self.state.program = Some(nr);
            }
            None => {
                // จบลิสต์
                let ret = self.state.playlist.as_ref().and_then(|p| p.return_ref.clone());
                let after = self.playlist_def(&r.pid).map(|d| d.after_end.clone()).unwrap_or_default();
                match ret.filter(|x| after == "return" && self.is_valid_ref(x)) {
                    Some(back) => {
                        self.state.preview = self.next_of(&back);
                        self.state.program = Some(back);
                    }
                    None => return, // ค้างคลิปสุดท้าย
                }
            }
        }
        self.sync_media(now);
        self.sync_playlist(prev, now);
    }

    fn graphics_update(&mut self, msg: &Value, now: i64) -> bool {
        let text = |k: &str, n: usize| msg.get(k).and_then(Value::as_str).map(|s| s.trim().chars().take(n).collect::<String>());
        let uint = |k: &str, lo: u32, hi: u32| msg.get(k).and_then(Value::as_f64).filter(|f| f.is_finite()).map(|f| (f.round().max(0.0) as u32).clamp(lo, hi));
        // null = ล้าง, สตริง = id ในคลัง
        let pid_of = |k: &str, lib: &HashMap<String, Meta>| -> Option<Option<String>> {
            let v = msg.get(k)?;
            if v.is_null() || v.as_str() == Some("") {
                return Some(None);
            }
            v.as_str().filter(|p| lib.get(*p).is_some_and(|m| m.is_ready())).map(|p| Some(p.to_string()))
        };
        let logo = pid_of("logoPid", &self.library);
        let loop_pid = pid_of("loopPid", &self.library).filter(|p| p.as_ref().is_none_or(|p| self.library.get(p).is_some_and(|m| m.playlist.is_some())));
        let bg = match msg.get("bg") {
            Some(Value::Null) => Some(None),
            Some(v) => v
                .get("pid")
                .and_then(Value::as_str)
                .and_then(|pid| self.clamp_ref(pid, v.get("slide").and_then(Value::as_i64).unwrap_or(1)))
                .map(Some),
            None => None,
        };
        let g = &mut self.state.graphics;
        let before = g.clone();
        if let Some(s) = text("l3Name", 120) { g.l3_name = s; }
        if let Some(s) = text("l3Title", 160) { g.l3_title = s; }
        if let Some(n) = uint("l3Auto", 0, 600) { g.l3_auto = n; }
        if let Some(n) = uint("logoOpacity", 10, 100) { g.logo_opacity = n; }
        if let Some(n) = uint("logoSize", 3, 40) { g.logo_size = n; }
        if let Some(s) = msg.get("logoPos").and_then(Value::as_str).filter(|s| matches!(*s, "tl" | "tr" | "bl" | "br")) {
            g.logo_pos = s.into();
        }
        if let Some(t) = text("countTo", 5) {
            let ok = t.is_empty()
                || (t.len() == 5 && t.as_bytes()[2] == b':' && t[..2].parse::<u8>().is_ok_and(|h| h < 24) && t[3..].parse::<u8>().is_ok_and(|m| m < 60));
            if ok { g.count_to = t; }
        }
        if let Some(s) = text("countLabel", 80) { g.count_label = s; }
        if let Some(p) = logo { g.logo_pid = p; }
        if let Some(r) = bg { g.bg = r; }
        if let Some(p) = loop_pid {
            if p != g.loop_pid {
                g.loop_since = now;
            }
            g.loop_pid = p;
        }
        if g.l3_on && g.l3_name.is_empty() && g.l3_title.is_empty() {
            g.l3_on = false;
        }
        *g != before
    }

    fn rundown_update(&mut self, msg: &Value) -> bool {
        let rd = &mut self.state.rundown;
        let mut changed = false;
        if let Some(t) = msg.get("title").and_then(Value::as_str) {
            rd.title = t.trim().chars().take(200).collect();
            changed = true;
        }
        if let Some(t) = msg.get("startTime").and_then(Value::as_str) {
            let t = t.trim();
            let valid = t.is_empty()
                || (t.len() == 5 && t.as_bytes()[2] == b':' && t[..2].parse::<u8>().is_ok_and(|h| h < 24) && t[3..].parse::<u8>().is_ok_and(|m| m < 60));
            if !valid {
                return false;
            }
            rd.start_time = t.to_string();
            changed = true;
        }
        if let Some(arr) = msg.get("items").and_then(Value::as_array) {
            let mut seen = std::collections::HashSet::new();
            let items: Vec<RundownItem> = arr
                .iter()
                .take(300)
                .map(|v| {
                    let mut id: String = v.get("id").and_then(Value::as_str).unwrap_or("").chars().take(32).collect();
                    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || seen.contains(&id) {
                        id = format!("r{:08x}", rand::random::<u32>());
                    }
                    seen.insert(id.clone());
                    let pid = v.get("pid").and_then(Value::as_str).filter(|p| self.library.contains_key(*p)).map(String::from);
                    RundownItem {
                        id,
                        title: v.get("title").and_then(Value::as_str).unwrap_or("").trim().chars().take(200).collect(),
                        pid,
                        slide: v.get("slide").and_then(Value::as_u64).unwrap_or(1).clamp(1, 100_000) as u32,
                        presenter: v.get("presenter").and_then(Value::as_str).unwrap_or("").trim().chars().take(100).collect(),
                        planned: v.get("planned").and_then(Value::as_f64).filter(|f| f.is_finite()).unwrap_or(0.0).clamp(0.0, 86_400.0) as u32,
                    }
                })
                .collect();
            let rd = &mut self.state.rundown;
            if rd.current.as_ref().is_some_and(|c| !items.iter().any(|i| &i.id == c)) {
                rd.current = None;
                rd.held_at = None;
            }
            rd.actuals.retain(|k, _| items.iter().any(|i| &i.id == k));
            rd.items = items;
            changed = true;
        }
        changed
    }

    /// ไปช่วงที่ระบุ (ไม่ระบุ = ช่วงถัดไป) แล้วเปิดสื่อของช่วงนั้นขึ้นจอ
    fn rundown_go(&mut self, id: Option<&str>, now: i64) -> bool {
        let rd = &self.state.rundown;
        let idx = match id {
            Some(id) => rd.items.iter().position(|i| i.id == id),
            None => match &rd.current {
                Some(c) => rd.items.iter().position(|i| &i.id == c).map(|i| i + 1).filter(|i| *i < rd.items.len()),
                None => (!rd.items.is_empty()).then_some(0),
            },
        };
        let Some(idx) = idx else { return false };
        let item = rd.items[idx].clone();
        let rd = &mut self.state.rundown;
        if let Some(prev) = rd.current.clone() {
            let end = rd.held_at.unwrap_or(now);
            rd.actuals.insert(prev, (end - rd.item_started).max(0));
        }
        rd.current = Some(item.id.clone());
        rd.item_started = now;
        rd.held_at = None;
        rd.show_started.get_or_insert(now);
        if let Some(r) = item.pid.as_deref().and_then(|pid| self.clamp_ref(pid, item.slide as i64)) {
            // เปิดคลิป/ Playlist ช่วงใหม่ให้เริ่มต้นใหม่เสมอ
            if self.state.program.as_ref() == Some(&r) {
                self.state.media = None;
            }
            self.state.preview = self.next_of(&r);
            self.state.program = Some(r);
        }
        true
    }

    fn playlist_update(&mut self, pid: &str, msg: &Value) -> bool {
        let valid_items: Option<Vec<PlaylistItem>> = msg.get("items").and_then(Value::as_array).map(|arr| {
            arr.iter()
                .filter_map(|v| v.get("pid").and_then(Value::as_str).or_else(|| v.as_str()))
                .filter(|id| *id != pid)
                .filter(|id| self.library.get(*id).is_some_and(|m| m.playlist.is_none() && m.is_ready() && m.pages >= 1))
                .take(500)
                .map(|id| PlaylistItem { pid: id.to_string() })
                .collect()
        });
        // ตำแหน่งที่ออกอากาศอยู่ ให้ตามคลิปเดิมไปเมื่อเรียงลำดับใหม่
        let on_air_item = self
            .state
            .program
            .as_ref()
            .filter(|r| r.pid == pid)
            .and_then(|r| self.playlist_def(pid).and_then(|d| d.items.get(r.slide as usize - 1)).map(|i| i.pid.clone()));
        let Some(p) = self.library.get_mut(pid) else { return false };
        let Some(def) = p.playlist.as_mut() else { return false };
        if let Some(items) = valid_items {
            def.items = items;
            p.pages = def.items.len() as u32;
        }
        if let Some(m) = msg.get("endMode").and_then(Value::as_str).filter(|m| matches!(*m, "continue" | "cue" | "black")) {
            def.end_mode = m.into();
        }
        if let Some(a) = msg.get("afterEnd").and_then(Value::as_str).filter(|a| matches!(*a, "hold" | "return")) {
            def.after_end = a.into();
        }
        if let Some(b) = msg.get("loop").and_then(Value::as_bool) { def.looped = b }
        if let Some(b) = msg.get("shuffle").and_then(Value::as_bool) { def.shuffle = b }
        if let Some(n) = msg.get("imageSeconds").and_then(Value::as_f64).filter(|f| f.is_finite()) { def.image_seconds = n.clamp(1.0, 3600.0) }
        if let Some(n) = msg.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) {
            p.name = n.chars().take(200).collect();
        }
        let items = def.items.clone();
        let pages = p.pages;
        // ปรับ Program/Preview ให้ยังชี้คลิปเดิม
        if let (Some(item), Some(r)) = (on_air_item, self.state.program.as_mut().filter(|r| r.pid == pid)) {
            let old = r.slide;
            match items.iter().position(|i| i.pid == item) {
                Some(idx) => r.slide = idx as u32 + 1,
                None => r.slide = r.slide.min(pages.max(1)),
            }
            // คลิปเดิมแค่ย้ายตำแหน่ง: ให้เล่นต่อ ไม่เริ่มใหม่
            let new = r.slide;
            if let Some(m) = self.state.media.as_mut().filter(|m| m.pid == pid && m.slide == old) {
                m.slide = new;
            }
            if let Some(run) = self.state.playlist.as_mut().filter(|run| run.pid == pid && run.handled == Some(old)) {
                run.handled = Some(new);
            }
        }
        for r in [&mut self.state.program, &mut self.state.preview] {
            if r.as_ref().is_some_and(|x| x.pid == pid && (pages == 0 || x.slide > pages)) {
                *r = None;
            }
        }
        true
    }

    /// เมื่อ Program เปลี่ยนสไลด์ เริ่มสถานะวิดีโอของสไลด์ใหม่ (เล่นอัตโนมัติถ้าตั้งไว้)
    pub fn sync_media(&mut self, now: i64) {
        let Some(r) = self.state.program.clone() else {
            self.state.media = None;
            return;
        };
        if self.state.media.as_ref().is_some_and(|m| m.pid == r.pid && m.slide == r.slide) {
            return;
        }
        let videos = self.videos_on(&r);
        if videos.is_empty() {
            self.state.media = None;
            return;
        }
        let map = videos
            .iter()
            .map(|v| {
                let st = if v.autoplay {
                    PlayState { playing: true, base: now + START_LEAD_MS, pos: 0.0, started: true }
                } else {
                    PlayState { playing: false, base: 0, pos: 0.0, started: false }
                };
                (v.id.clone(), st)
            })
            .collect();
        self.state.media = Some(MediaState { pid: r.pid, slide: r.slide, videos: map });
    }

    fn media_op(&mut self, op: &str, vid: Option<&str>, pos: Option<f64>, now: i64) -> bool {
        let Some(m) = self.state.media.as_mut() else { return false };
        let targets: Vec<String> = match vid {
            Some(v) if m.videos.contains_key(v) => vec![v.to_string()],
            Some(_) => return false,
            None => m.videos.keys().cloned().collect(),
        };
        let any_playing = targets.iter().any(|k| m.videos[k].playing);
        for k in targets {
            let st = m.videos.get_mut(&k).expect("target exists");
            let play = |st: &mut PlayState, from: f64| {
                st.playing = true;
                st.started = true;
                st.base = now + START_LEAD_MS - (from * 1000.0) as i64;
            };
            match op {
                "play" => if !st.playing { let p = st.pos; play(st, p) },
                "pause" => if st.playing { st.pos = st.position(now); st.playing = false },
                "toggle" => {
                    if any_playing {
                        if st.playing { st.pos = st.position(now); st.playing = false }
                    } else {
                        let p = st.pos;
                        play(st, p);
                    }
                }
                "restart" => { st.pos = 0.0; play(st, 0.0) }
                "seek" => {
                    let p = pos.unwrap_or(0.0).max(0.0);
                    st.pos = p;
                    st.started = true;
                    if st.playing { st.base = now - (p * 1000.0) as i64 }
                }
                _ => return false,
            }
        }
        true
    }

    /// ถ้าสไลด์ปัจจุบันมีวิดีโอแบบคลิกเพื่อเล่นที่ยังไม่ได้เล่น ให้เล่นตัวแรก แทนการเปลี่ยนสไลด์
    fn next_plays_pending_video(&mut self, now: i64) -> bool {
        if !self.state.settings.next_plays_video {
            return false;
        }
        let Some(r) = self.state.program.clone() else { return false };
        let pending = self.videos_on(&r).into_iter().map(|v| v.id.clone()).find(|id| {
            self.state.media.as_ref().is_some_and(|m| m.videos.get(id).is_some_and(|st| !st.started))
        });
        match pending {
            Some(id) => self.media_op("play", Some(&id), None, now),
            None => false,
        }
    }

    pub fn handle_command(&mut self, msg: &Value, now: i64) -> CmdOutcome {
        let prev = self.state.program.clone();
        let outcome = self.handle_command_inner(msg, now);
        if matches!(outcome, CmdOutcome::StateChanged | CmdOutcome::LibraryAndState(_)) {
            if self.state.program.as_ref() != prev.as_ref() {
                // สไลด์เปลี่ยน → สถานะวิดีโอเริ่มใหม่ แม้จะเป็นหน้าเดิมของรายการอื่นที่ resolve ซ้ำ
                if self.state.media.as_ref().is_some_and(|m| Some((&m.pid, m.slide)) != self.state.program.as_ref().map(|r| (&r.pid, r.slide))) {
                    self.state.media = None;
                }
            }
            self.sync_media(now);
            self.sync_playlist(prev, now);
        }
        outcome
    }

    fn handle_command_inner(&mut self, msg: &Value, now: i64) -> CmdOutcome {
        let action = msg.get("action").and_then(Value::as_str).unwrap_or("");
        let pid = msg.get("pid").and_then(Value::as_str).unwrap_or("");
        let slide = msg.get("slide").and_then(Value::as_f64).map(|f| f.round() as i64).unwrap_or(1);
        let name = msg.get("name").and_then(Value::as_str).unwrap_or("");

        match action {
            "cue" => {
                self.state.preview = self.clamp_ref(pid, slide);
            }
            "take" => {
                let Some(pv) = self.state.preview.clone() else { return CmdOutcome::Nothing };
                self.state.preview = self.next_of(&pv);
                self.state.program = Some(pv);
            }
            "goto" => {
                let Some(r) = self.clamp_ref(pid, slide) else { return CmdOutcome::Nothing };
                // กดคลิปที่ออกอากาศอยู่ใน Playlist ซ้ำ = เล่นคลิปนั้นใหม่
                if self.state.program.as_ref() == Some(&r) && self.playlist_def(pid).is_some() {
                    self.state.media = None;
                    if let Some(run) = self.state.playlist.as_mut() {
                        run.black = false;
                        run.handled = None;
                        run.item_started = now;
                    }
                }
                self.state.preview = self.next_of(&r);
                self.state.program = Some(r);
            }
            "next" if self.next_plays_pending_video(now) => {}
            "next" if self.state.program.as_ref().is_some_and(|r| self.playlist_def(&r.pid).is_some()) => {
                let r = self.state.program.clone().expect("checked");
                let Some(next) = self.playlist_next(&r) else {
                    // คลิปสุดท้าย: ทำตาม "จบลิสต์" (กลับสไลด์ก่อนหน้า) ถ้าตั้งไว้
                    let before = self.state.program.clone();
                    self.playlist_advance(&r, now);
                    return if self.state.program != before { CmdOutcome::StateChanged } else { CmdOutcome::Nothing };
                };
                let nr = SlideRef { pid: r.pid.clone(), slide: next };
                self.state.preview = self.playlist_next(&nr).map(|s| SlideRef { pid: r.pid.clone(), slide: s });
                self.state.program = Some(nr);
                if let Some(run) = self.state.playlist.as_mut() {
                    run.black = false;
                }
            }
            "next" | "prev" | "first" | "last" => {
                let Some(base) = self.state.program.clone().or_else(|| self.state.preview.clone()) else {
                    return CmdOutcome::Nothing;
                };
                let Some(p) = self.library.get(&base.pid) else { return CmdOutcome::Nothing };
                let mut s: i64 = if self.state.program.is_some() { base.slide as i64 } else { 0 };
                match action {
                    "next" => s += 1,
                    "prev" => s -= 1,
                    "first" => s = 1,
                    _ => s = p.pages as i64,
                }
                self.state.program = self.clamp_ref(&base.pid, s);
                self.state.preview = self.state.program.as_ref().and_then(|r| self.next_of(r));
            }
            "clear" => self.state.program = None,
            "output" => {
                let Some(patch) = msg.get("patch").and_then(Value::as_object) else { return CmdOutcome::Nothing };
                if !self.apply_output_patch(name, patch) {
                    return CmdOutcome::Nothing;
                }
            }
            "blackoutAll" => {
                let v = msg.get("value").and_then(Value::as_bool).unwrap_or(false);
                for o in self.state.outputs.values_mut() {
                    o.blackout = v;
                }
            }
            "resetOutput" => {
                if !self.state.outputs.contains_key(name) {
                    return CmdOutcome::Nothing;
                }
                self.state.outputs.insert(name.to_string(), OutputSettings::for_name(name));
            }
            "media" => {
                let op = msg.get("op").and_then(Value::as_str).unwrap_or("");
                let vid = msg.get("vid").and_then(Value::as_str);
                let pos = msg.get("pos").and_then(Value::as_f64).filter(|f| f.is_finite());
                if !self.media_op(op, vid, pos, now) {
                    return CmdOutcome::Nothing;
                }
            }
            "settings" => {
                if let Some(v) = msg.get("nextPlaysVideo").and_then(Value::as_bool) {
                    self.state.settings.next_plays_video = v;
                }
            }
            "rundownUpdate" => {
                if !self.rundown_update(msg) {
                    return CmdOutcome::Nothing;
                }
            }
            "rundownGo" => {
                if !self.rundown_go(msg.get("id").and_then(Value::as_str), now) {
                    return CmdOutcome::Nothing;
                }
            }
            "rundownHold" => {
                let rd = &mut self.state.rundown;
                if rd.current.is_none() {
                    return CmdOutcome::Nothing;
                }
                match rd.held_at.take() {
                    Some(h) => rd.item_started += now - h, // พักไปนานเท่าไร ไม่นับเป็นเวลาของช่วงนี้
                    None => rd.held_at = Some(now),
                }
            }
            "graphics" => {
                if !self.graphics_update(msg, now) {
                    return CmdOutcome::Nothing;
                }
            }
            "lowerThird" => {
                // show: true/false หรือไม่ระบุ = สลับ
                let g = &mut self.state.graphics;
                let show = msg.get("show").and_then(Value::as_bool).unwrap_or(!g.l3_on);
                if show && g.l3_name.is_empty() && g.l3_title.is_empty() {
                    return CmdOutcome::Nothing;
                }
                g.l3_on = show;
                if show {
                    g.l3_since = now;
                }
            }
            "presenterMessage" => {
                let text: String = msg.get("text").and_then(Value::as_str).unwrap_or("").trim().chars().take(300).collect();
                if text == self.state.message {
                    return CmdOutcome::Nothing;
                }
                self.state.message = text;
            }
            "rundownReset" => {
                let rd = &mut self.state.rundown;
                rd.current = None;
                rd.held_at = None;
                rd.show_started = None;
                rd.actuals.clear();
            }
            "playlistUpdate" => {
                if !self.playlist_update(pid, msg) {
                    return CmdOutcome::Nothing;
                }
                return CmdOutcome::LibraryAndState(pid.to_string());
            }
            "videoProps" => {
                let vid = msg.get("vid").and_then(Value::as_str).unwrap_or("");
                let Some(v) = self.library.get_mut(pid).and_then(|p| p.videos.iter_mut().find(|v| v.id == vid)) else {
                    return CmdOutcome::Nothing;
                };
                if let Some(b) = msg.get("autoplay").and_then(Value::as_bool) { v.autoplay = b }
                if let Some(b) = msg.get("loop").and_then(Value::as_bool) { v.looped = b }
                if let Some(b) = msg.get("muted").and_then(Value::as_bool) { v.muted = b }
                return CmdOutcome::LibraryChanged(pid.to_string());
            }
            "identify" => return CmdOutcome::Identify(Some(name.to_string()).filter(|s| !s.is_empty())),
            _ => return CmdOutcome::Nothing,
        }
        CmdOutcome::StateChanged
    }

    fn apply_output_patch(&mut self, name: &str, patch: &Map<String, Value>) -> bool {
        if !valid_output_name(name) {
            return false;
        }
        let program = self.state.program.clone();
        let o = self
            .state
            .outputs
            .entry(name.to_string())
            .or_insert_with(|| OutputSettings::for_name(name));

        let int = |v: &Value| v.as_f64().filter(|f| f.is_finite()).map(|f| f.round() as i64);
        for (k, v) in patch {
            match k.as_str() {
                "label" => {
                    if let Some(s) = v.as_str() {
                        o.label = s.chars().take(64).collect();
                    }
                }
                "background" => {
                    if let Some(s) = v.as_str() {
                        o.background = s.chars().take(64).collect();
                    }
                }
                "fit" => {
                    if let Some(s) = v.as_str().filter(|s| matches!(*s, "contain" | "cover" | "fill")) {
                        o.fit = s.into();
                    }
                }
                "transition" => {
                    if let Some(s) = v.as_str().filter(|s| matches!(*s, "fade" | "cut")) {
                        o.transition = s.into();
                    }
                }
                "transitionMs" => { if let Some(n) = int(v) { o.transition_ms = n.clamp(0, 5000) } }
                "scale" => { if let Some(n) = int(v) { o.scale = n.clamp(5, 100) } }
                "alignX" => { if let Some(n) = int(v) { o.align_x = n.clamp(0, 100) } }
                "alignY" => { if let Some(n) = int(v) { o.align_y = n.clamp(0, 100) } }
                "canvasWidth" => { if let Some(n) = int(v) { o.canvas_width = n.clamp(0, 32768) } }
                "canvasHeight" => { if let Some(n) = int(v) { o.canvas_height = n.clamp(0, 32768) } }
                "offsetX" => { if let Some(n) = int(v) { o.offset_x = n.clamp(-32768, 32768) } }
                "offsetY" => { if let Some(n) = int(v) { o.offset_y = n.clamp(-32768, 32768) } }
                "radius" => { if let Some(n) = int(v) { o.radius = n.clamp(0, 1000) } }
                "volume" => { if let Some(n) = int(v) { o.volume = n.clamp(0, 100) } }
                "audio" => o.audio = truthy(v),
                "blackout" => o.blackout = truthy(v),
                "testPattern" => o.test_pattern = truthy(v),
                "source" => {
                    if let Some(s) = v.as_str().filter(|s| OUTPUT_SOURCES.contains(s)) {
                        o.source = s.into();
                    }
                }
                "gfx" => {
                    if let Some(arr) = v.as_array() {
                        o.gfx = GFX_KINDS
                            .iter()
                            .filter(|k| arr.iter().any(|x| x.as_str() == Some(**k)))
                            .map(|k| k.to_string())
                            .collect();
                    }
                }
                "freeze" => {
                    o.freeze = truthy(v);
                    o.frozen = if o.freeze { program.clone() } else { None };
                }
                _ => {}
            }
        }
        true
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Null => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn studio_with(pages: u32) -> Studio {
        let mut s = Studio::default();
        s.library.insert(
            "p1".into(),
            Meta {
                id: "p1".into(),
                name: "Deck".into(),
                original_name: "Deck.pptx".into(),
                kind: "pptx".into(),
                size: 1,
                status: "ready".into(),
                pages,
                created_at: 0,
                error: None,
                width: 1920,
                height: 1080,
                slide_ext: Some(".png".into()),
                thumb_ext: Some(".jpg".into()),
                convert_ms: None,
                videos: vec![
                    VideoInfo { id: "v1".into(), slide: 2, file: "video-1.mp4".into(), name: "a".into(), x: 0.1, y: 0.1, w: 0.5, h: 0.5,
                        autoplay: false, looped: false, muted: false, volume: 1.0, duration: Some(10.0) },
                    VideoInfo { id: "v2".into(), slide: 3, file: "video-2.mp4".into(), name: "b".into(), x: 0.0, y: 0.0, w: 1.0, h: 1.0,
                        autoplay: true, looped: true, muted: true, volume: 1.0, duration: None },
                ],
                warnings: vec![], notes: vec![],
                playlist: None,
                link: None,
                rev: 0,
            },
        );
        s
    }

    fn clip(id: &str, dur: Option<f64>) -> Meta {
        Meta {
            id: id.into(), name: id.into(), original_name: format!("{id}.mp4"), kind: "mp4".into(), size: 1,
            status: "ready".into(), pages: 1, created_at: 0, error: None, width: 1920, height: 1080,
            slide_ext: Some(".png".into()), thumb_ext: Some(".jpg".into()), convert_ms: None,
            videos: vec![VideoInfo { id: "v1".into(), slide: 1, file: "video-1.mp4".into(), name: id.into(), x: 0.0, y: 0.0, w: 1.0, h: 1.0,
                autoplay: true, looped: false, muted: false, volume: 1.0, duration: dur }],
            warnings: vec![], notes: vec![], playlist: None, link: None, rev: 0,
        }
    }

    fn studio_with_playlist(end_mode: &str) -> Studio {
        let mut s = studio_with(5);
        for c in ["c1", "c2", "c3"] {
            s.library.insert(c.into(), clip(c, Some(10.0)));
        }
        let mut pl = clip("pl", None);
        pl.kind = "playlist".into();
        pl.videos.clear();
        pl.pages = 0;
        pl.playlist = Some(PlaylistDef::default());
        s.library.insert("pl".into(), pl);
        s.handle_command(&json!({"action":"playlistUpdate","pid":"pl","items":[{"pid":"c1"},{"pid":"c2"},{"pid":"c3"},{"pid":"pl"},{"pid":"nope"}],"endMode":end_mode,"afterEnd":"return"}), 0);
        s
    }

    #[test]
    fn graphics_and_output_sources() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"output","name":"lobby","patch":{"source":"bg","gfx":["count","l3","nope","l3"]}}), 0);
        let o = &s.state.outputs["lobby"];
        assert_eq!(o.source, "bg");
        assert_eq!(o.gfx, vec!["l3".to_string(), "count".to_string()]);
        s.handle_command(&json!({"action":"output","name":"lobby","patch":{"source":"weird"}}), 0);
        assert_eq!(s.state.outputs["lobby"].source, "bg");

        // ชื่อว่าง แสดงไม่ได้
        assert!(matches!(s.handle_command(&json!({"action":"lowerThird","show":true}), 0), CmdOutcome::Nothing));
        s.handle_command(&json!({"action":"graphics","l3Name":" ธนา ","l3Title":"ผู้อำนวยการ","l3Auto":8,"countTo":"13:00","bg":{"pid":"p1","slide":99},"logoPid":"nope"}), 0);
        let g = &s.state.graphics;
        assert_eq!(g.l3_name, "ธนา");
        assert_eq!(g.count_to, "13:00");
        assert_eq!(g.bg, Some(SlideRef { pid: "p1".into(), slide: 5 }), "หน้าเกินถูกจำกัด");
        assert_eq!(g.logo_pid, None, "id ที่ไม่มีในคลังไม่ถูกใช้");
        s.handle_command(&json!({"action":"graphics","countTo":"99:99"}), 0);
        assert_eq!(s.state.graphics.count_to, "13:00");

        s.handle_command(&json!({"action":"lowerThird"}), 1_000);
        assert!(s.state.graphics.l3_on);
        assert!(!s.tick(8_000));
        assert!(s.tick(9_000), "ซ่อนเองหลัง 8 วินาที");
        assert!(!s.state.graphics.l3_on);

        assert!(s.forget("p1"));
        assert_eq!(s.state.graphics.bg, None);
    }

    #[test]
    fn rundown_go_hold_and_actuals() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"rundownUpdate","title":"งาน","startTime":"13:00","items":[
            {"id":"a","title":"เปิดงาน","planned":60},
            {"id":"b","title":"สไลด์","pid":"p1","slide":3,"presenter":"คุณธนา","planned":600},
            {"id":"a","title":"ซ้ำ id","pid":"nope","planned":30}
        ]}), 0);
        let rd = &s.state.rundown;
        assert_eq!(rd.items.len(), 3);
        assert_ne!(rd.items[2].id, "a", "id ซ้ำได้ id ใหม่");
        assert_eq!(rd.items[2].pid, None, "สื่อที่ไม่มีในคลังถูกตัดออก");
        assert!(matches!(s.handle_command(&json!({"action":"rundownUpdate","startTime":"25:99"}), 0), CmdOutcome::Nothing));

        s.handle_command(&json!({"action":"rundownGo"}), 1_000);
        assert_eq!(s.state.rundown.current.as_deref(), Some("a"));
        assert_eq!(s.state.rundown.show_started, Some(1_000));
        // พัก 5 วินาทีไม่นับ
        s.handle_command(&json!({"action":"rundownHold"}), 11_000);
        s.handle_command(&json!({"action":"rundownHold"}), 16_000);
        s.handle_command(&json!({"action":"rundownGo"}), 21_000);
        assert_eq!(s.state.rundown.actuals["a"], 15_000);
        assert_eq!(s.state.rundown.current.as_deref(), Some("b"));
        assert_eq!(s.state.program, Some(SlideRef { pid: "p1".into(), slide: 3 }), "เปิดสื่อของช่วงให้เอง");
        s.handle_command(&json!({"action":"rundownGo","id":"a"}), 30_000);
        assert_eq!(s.state.rundown.current.as_deref(), Some("a"));
        assert!(s.forget("p1"));
        assert_eq!(s.state.rundown.items[1].pid, None);
        assert!(matches!(s.handle_command(&json!({"action":"presenterMessage","text":"  เหลือ 2 นาที "}), 0), CmdOutcome::StateChanged));
        assert_eq!(s.state.message, "เหลือ 2 นาที");
        s.handle_command(&json!({"action":"rundownReset"}), 0);
        assert!(s.state.rundown.current.is_none() && s.state.rundown.actuals.is_empty());
    }

    #[test]
    fn playlist_auto_advances_and_returns() {
        let mut s = studio_with_playlist("continue");
        assert_eq!(s.library["pl"].pages, 3, "ตัวเองและรายการที่ไม่มีถูกกรองออก");
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":4}), 0);
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":1}), 1000);
        let base = s.state.media.as_ref().unwrap().videos["v1"].base;
        assert!(!s.tick(base + 9_000));
        assert!(s.tick(base + 10_000));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 2);
        assert!(s.state.media.as_ref().unwrap().videos["v1"].playing, "คลิปถัดไปเริ่มเล่นเอง");
        // ข้ามไปคลิปสุดท้ายแล้วให้จบ → กลับไปสไลด์ก่อนเริ่ม Playlist
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":3}), 20_000);
        let base = s.state.media.as_ref().unwrap().videos["v1"].base;
        assert!(s.tick(base + 10_000));
        assert_eq!(s.state.program, Some(SlideRef { pid: "p1".into(), slide: 4 }));
        assert!(s.state.playlist.is_none());
    }

    #[test]
    fn playlist_replay_and_next_at_end() {
        let mut s = studio_with_playlist("black");
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 0);
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":3}), 1000);
        let base = s.state.media.as_ref().unwrap().videos["v1"].base;
        s.tick(base + 10_000);
        assert!(s.state.playlist.as_ref().unwrap().black);
        // กดคลิปเดิมซ้ำ → เล่นใหม่ ไม่ดำ
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":3}), 50_000);
        assert!(!s.state.playlist.as_ref().unwrap().black);
        assert!(s.state.media.as_ref().unwrap().videos["v1"].base > base);
        // ถัดไปบนคลิปสุดท้าย + afterEnd=return → กลับสไลด์เดิม
        s.handle_command(&json!({"action":"next"}), 60_000);
        assert_eq!(s.state.program, Some(SlideRef { pid: "p1".into(), slide: 2 }));
    }

    #[test]
    fn playlist_cue_and_black_modes() {
        let mut s = studio_with_playlist("cue");
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":1}), 0);
        let base = s.state.media.as_ref().unwrap().videos["v1"].base;
        assert!(s.tick(base + 10_000));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 1, "หยุดรอที่คลิปเดิม");
        assert!(!s.tick(base + 11_000), "ไม่ทำซ้ำ");
        s.handle_command(&json!({"action":"next"}), 12_000);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 2);

        let mut s = studio_with_playlist("black");
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":1}), 0);
        let base = s.state.media.as_ref().unwrap().videos["v1"].base;
        s.tick(base + 10_000);
        assert!(s.state.playlist.as_ref().unwrap().black);
        s.handle_command(&json!({"action":"next"}), 12_000);
        assert!(!s.state.playlist.as_ref().unwrap().black);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 2);
    }

    #[test]
    fn playlist_reorder_keeps_on_air_clip_playing() {
        let mut s = studio_with_playlist("continue");
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":2}), 0); // c2
        let before = s.state.media.clone().unwrap();
        s.handle_command(&json!({"action":"playlistUpdate","pid":"pl","items":["c2","c1","c3"]}), 5_000);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 1);
        assert_eq!(s.state.media.as_ref().unwrap().videos["v1"].base, before.videos["v1"].base, "ไม่เริ่มคลิปใหม่");
        // ลบคลิปออกจากคลัง → หายจาก Playlist
        assert_eq!(s.remove_from_playlists("c3"), vec!["pl".to_string()]);
        assert_eq!(s.library["pl"].pages, 2);
    }

    #[test]
    fn playlist_loop_and_shuffle() {
        let mut s = studio_with_playlist("continue");
        s.handle_command(&json!({"action":"playlistUpdate","pid":"pl","loop":true}), 0);
        s.handle_command(&json!({"action":"goto","pid":"pl","slide":3}), 0);
        s.handle_command(&json!({"action":"next"}), 0);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 1);
        s.handle_command(&json!({"action":"playlistUpdate","pid":"pl","shuffle":true}), 0);
        for _ in 0..20 {
            let cur = s.state.program.as_ref().unwrap().slide;
            s.handle_command(&json!({"action":"next"}), 0);
            assert_ne!(s.state.program.as_ref().unwrap().slide, cur, "สุ่มแล้วไม่ซ้ำคลิปเดิม");
        }
    }

    #[test]
    fn video_autoplay_click_and_next_behaviour() {
        let mut s = studio_with(5);
        // สไลด์ 3 เล่นอัตโนมัติ
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":3}), 1000);
        let m = s.state.media.clone().unwrap();
        assert!(m.videos["v2"].playing && m.videos["v2"].base == 1000 + START_LEAD_MS);
        // สไลด์ 2 คลิกเพื่อเล่น: ถัดไปครั้งแรกเล่นวิดีโอ ครั้งที่สองจึงเปลี่ยนสไลด์
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 2000);
        assert!(!s.state.media.as_ref().unwrap().videos["v1"].playing);
        s.handle_command(&json!({"action":"next"}), 3000);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 2);
        assert!(s.state.media.as_ref().unwrap().videos["v1"].playing);
        s.handle_command(&json!({"action":"next"}), 4000);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
        // ปิดตัวเลือกแล้วถัดไปเปลี่ยนสไลด์ทันที
        s.handle_command(&json!({"action":"settings","nextPlaysVideo":false}), 0);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 5000);
        s.handle_command(&json!({"action":"next"}), 6000);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
    }

    #[test]
    fn media_pause_resume_seek() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 0);
        s.handle_command(&json!({"action":"media","op":"play"}), 1000);
        // เล่นไป 3 วินาที (หลังเวลาหน่วงเริ่ม) แล้วหยุด
        s.handle_command(&json!({"action":"media","op":"pause","vid":"v1"}), 1000 + START_LEAD_MS + 3000);
        let st = s.state.media.as_ref().unwrap().videos["v1"].clone();
        assert!(!st.playing && (st.pos - 3.0).abs() < 1e-9);
        s.handle_command(&json!({"action":"media","op":"seek","vid":"v1","pos":7.5}), 9000);
        assert_eq!(s.state.media.as_ref().unwrap().videos["v1"].pos, 7.5);
        assert!(matches!(s.handle_command(&json!({"action":"media","op":"play","vid":"nope"}), 0), CmdOutcome::Nothing));
        s.handle_command(&json!({"action":"clear"}), 0);
        assert!(s.state.media.is_none());
    }

    #[test]
    fn goto_next_prev_clamp() {
        let mut s = studio_with(3);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 0);
        assert_eq!(s.state.program, Some(SlideRef { pid: "p1".into(), slide: 2 }));
        assert_eq!(s.state.preview.as_ref().unwrap().slide, 3);
        s.handle_command(&json!({"action":"next"}), 0);
        s.handle_command(&json!({"action":"next"}), 0);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
        s.handle_command(&json!({"action":"first"}), 0);
        s.handle_command(&json!({"action":"prev"}), 0);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 1);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":99}), 0);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
    }

    #[test]
    fn cue_and_take() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"cue","pid":"p1","slide":4}), 0);
        assert!(s.state.program.is_none());
        s.handle_command(&json!({"action":"take"}), 0);
        assert_eq!(s.state.program.as_ref().unwrap().slide, 4);
        assert_eq!(s.state.preview.as_ref().unwrap().slide, 5);
    }

    #[test]
    fn unknown_presentation_is_ignored() {
        let mut s = studio_with(5);
        assert!(matches!(s.handle_command(&json!({"action":"goto","pid":"nope"}), 0), CmdOutcome::Nothing));
        assert!(s.state.program.is_none());
    }

    #[test]
    fn output_patch_validates_and_freezes() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}), 0);
        s.handle_command(&json!({"action":"output","name":"led","patch":{
            "scale": 500, "fit":"bogus", "freeze": true, "canvasWidth": 3840.4, "evil": 1
        }}), 0);
        let o = &s.state.outputs["led"];
        assert_eq!(o.scale, 100);
        assert_eq!(o.fit, "contain");
        assert_eq!(o.canvas_width, 3840);
        assert_eq!(o.frozen.as_ref().unwrap().slide, 2);
        assert!(matches!(
            s.handle_command(&json!({"action":"output","name":"../x","patch":{}}), 0),
            CmdOutcome::Nothing
        ));
    }

    #[test]
    fn json_shape_matches_frontend() {
        let s = StudioState::default();
        let v = serde_json::to_value(&s).unwrap();
        assert!(v["outputs"]["led"]["transitionMs"].is_number());
        assert!(v["outputs"]["stream"]["testPattern"].is_boolean());
        assert!(v["program"].is_null());
    }
}
