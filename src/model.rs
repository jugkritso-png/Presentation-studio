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
        Self { label: label.into(), ..Default::default() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StudioState {
    pub program: Option<SlideRef>,
    pub preview: Option<SlideRef>,
    pub outputs: BTreeMap<String, OutputSettings>,
}

impl Default for StudioState {
    fn default() -> Self {
        let mut outputs = BTreeMap::new();
        for n in ["led", "stream"] {
            outputs.insert(n.to_string(), OutputSettings::for_name(n));
        }
        Self { program: None, preview: None, outputs }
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
    Identify(Option<String>),
}

/// คลัง + สถานะ (อยู่ใต้ Mutex เดียวกัน)
#[derive(Default)]
pub struct Studio {
    pub library: HashMap<String, Meta>,
    pub state: StudioState,
}

impl Studio {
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
        for r in [&mut self.state.program, &mut self.state.preview] {
            if r.as_ref().is_some_and(|x| x.pid == pid) {
                *r = None;
                changed = true;
            }
        }
        for o in self.state.outputs.values_mut() {
            if o.frozen.as_ref().is_some_and(|x| x.pid == pid) {
                o.frozen = None;
                changed = true;
            }
        }
        changed
    }

    pub fn handle_command(&mut self, msg: &Value) -> CmdOutcome {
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
                self.state.preview = self.next_of(&r);
                self.state.program = Some(r);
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
                "blackout" => o.blackout = truthy(v),
                "testPattern" => o.test_pattern = truthy(v),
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
            },
        );
        s
    }

    #[test]
    fn goto_next_prev_clamp() {
        let mut s = studio_with(3);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}));
        assert_eq!(s.state.program, Some(SlideRef { pid: "p1".into(), slide: 2 }));
        assert_eq!(s.state.preview.as_ref().unwrap().slide, 3);
        s.handle_command(&json!({"action":"next"}));
        s.handle_command(&json!({"action":"next"}));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
        s.handle_command(&json!({"action":"first"}));
        s.handle_command(&json!({"action":"prev"}));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 1);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":99}));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 3);
    }

    #[test]
    fn cue_and_take() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"cue","pid":"p1","slide":4}));
        assert!(s.state.program.is_none());
        s.handle_command(&json!({"action":"take"}));
        assert_eq!(s.state.program.as_ref().unwrap().slide, 4);
        assert_eq!(s.state.preview.as_ref().unwrap().slide, 5);
    }

    #[test]
    fn unknown_presentation_is_ignored() {
        let mut s = studio_with(5);
        assert!(matches!(s.handle_command(&json!({"action":"goto","pid":"nope"})), CmdOutcome::Nothing));
        assert!(s.state.program.is_none());
    }

    #[test]
    fn output_patch_validates_and_freezes() {
        let mut s = studio_with(5);
        s.handle_command(&json!({"action":"goto","pid":"p1","slide":2}));
        s.handle_command(&json!({"action":"output","name":"led","patch":{
            "scale": 500, "fit":"bogus", "freeze": true, "canvasWidth": 3840.4, "evil": 1
        }}));
        let o = &s.state.outputs["led"];
        assert_eq!(o.scale, 100);
        assert_eq!(o.fit, "contain");
        assert_eq!(o.canvas_width, 3840);
        assert_eq!(o.frozen.as_ref().unwrap().slide, 2);
        assert!(matches!(
            s.handle_command(&json!({"action":"output","name":"../x","patch":{}})),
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
