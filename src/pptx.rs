//! อ่านวิดีโอที่ฝังใน PPTX: ไฟล์, ตำแหน่ง/ขนาดบนสไลด์, เล่นอัตโนมัติ, วนซ้ำ, ปิดเสียง
//!
//! ลำดับสไลด์นับเฉพาะสไลด์ที่ไม่ได้ซ่อน ให้ตรงกับหน้าที่ LibreOffice ส่งออกเป็น PDF

use roxmltree::{Document, Node};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Debug, Clone, PartialEq)]
pub struct FoundVideo {
    /// หน้าที่ (เริ่ม 1) นับเฉพาะสไลด์ที่แสดง
    pub slide: u32,
    /// ไฟล์ที่แตกออกมา
    pub path: PathBuf,
    pub name: String,
    /// ตำแหน่งเป็นสัดส่วนของสไลด์ (0..1)
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub autoplay: bool,
    pub looped: bool,
    pub muted: bool,
    pub volume: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeVideo {
    pub spid: String,
    pub name: String,
    pub rel_id: String,
    pub external: bool,
    /// EMU บนสไลด์
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub autoplay: bool,
    pub looped: bool,
    pub muted: bool,
    pub volume: f64,
}

impl Default for Timing {
    fn default() -> Self {
        Self { autoplay: false, looped: false, muted: false, volume: 1.0 }
    }
}

/// แปลงพิกัดลูกของกลุ่ม → พิกัดสไลด์: X = ox + x * sx
#[derive(Clone, Copy)]
struct Xf {
    ox: f64,
    oy: f64,
    sx: f64,
    sy: f64,
}

impl Xf {
    const ID: Xf = Xf { ox: 0.0, oy: 0.0, sx: 1.0, sy: 1.0 };
}

fn child<'a>(n: Node<'a, 'a>, local: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == local)
}

fn num(n: Option<Node>, attr: &str) -> f64 {
    n.and_then(|n| n.attribute(attr)).and_then(|v| v.parse().ok()).unwrap_or(0.0)
}

/// (off.x, off.y, ext.cx, ext.cy) จาก <a:xfrm>
fn xfrm_box(xfrm: Option<Node>) -> Option<(f64, f64, f64, f64)> {
    let x = xfrm?;
    let off = child(x, "off");
    let ext = child(x, "ext");
    Some((num(off, "x"), num(off, "y"), num(ext, "cx"), num(ext, "cy")))
}

pub fn parse_slide_videos(xml: &str) -> Vec<ShapeVideo> {
    let Ok(doc) = Document::parse(xml) else { return vec![] };
    let mut out = Vec::new();
    if let Some(tree) = doc.descendants().find(|n| n.tag_name().name() == "spTree") {
        walk(tree, Xf::ID, &mut out);
    }
    out
}

fn walk(node: Node, xf: Xf, out: &mut Vec<ShapeVideo>) {
    for c in node.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "grpSp" => {
                let gx = child(c, "grpSpPr").and_then(|p| child(p, "xfrm"));
                let mut inner = xf;
                if let Some(g) = gx {
                    let (ox, oy, cx, cy) = xfrm_box(Some(g)).unwrap_or((0.0, 0.0, 0.0, 0.0));
                    let ch_off = child(g, "chOff");
                    let ch_ext = child(g, "chExt");
                    let (chx, chy) = (num(ch_off, "x"), num(ch_off, "y"));
                    let (chcx, chcy) = (num(ch_ext, "cx"), num(ch_ext, "cy"));
                    let sx = if chcx > 0.0 { cx / chcx } else { 1.0 };
                    let sy = if chcy > 0.0 { cy / chcy } else { 1.0 };
                    // child → group space → parent space
                    inner = Xf {
                        ox: xf.ox + (ox - chx * sx) * xf.sx,
                        oy: xf.oy + (oy - chy * sy) * xf.sy,
                        sx: xf.sx * sx,
                        sy: xf.sy * sy,
                    };
                }
                walk(c, inner, out);
            }
            "pic" => {
                if let Some(v) = pic_video(c, xf) {
                    out.push(v);
                }
            }
            // ไฟล์จาก PowerPoint รุ่นใหม่ห่อวัตถุไว้ใน mc:AlternateContent — อ่านเฉพาะ Choice กันซ้ำ
            "AlternateContent" => {
                if let Some(choice) = child(c, "Choice") {
                    walk(choice, xf, out);
                }
            }
            _ => {}
        }
    }
}

fn pic_video(pic: Node, xf: Xf) -> Option<ShapeVideo> {
    let nv = child(pic, "nvPicPr")?;
    let c_nv = child(nv, "cNvPr");
    let nv_pr = child(nv, "nvPr")?;
    let video_file = child(nv_pr, "videoFile");
    // p14:media คือไฟล์ที่ฝังจริง (PowerPoint 2010+), a:videoFile อาจเป็นลิงก์ภายนอก
    let p14 = nv_pr.descendants().find(|n| n.tag_name().name() == "media" && n.attribute((NS_R, "embed")).is_some());
    let (rel_id, external_hint) = match (p14, video_file) {
        (Some(m), _) => (m.attribute((NS_R, "embed"))?.to_string(), false),
        (None, Some(v)) => (
            v.attribute((NS_R, "link")).or_else(|| v.attribute((NS_R, "embed")))?.to_string(),
            v.attribute((NS_R, "link")).is_some(),
        ),
        _ => return None,
    };
    let (x, y, w, h) = xfrm_box(child(pic, "spPr").and_then(|p| child(p, "xfrm")))?;
    Some(ShapeVideo {
        spid: c_nv.and_then(|n| n.attribute("id")).unwrap_or("").to_string(),
        name: c_nv.and_then(|n| n.attribute("name")).unwrap_or("video").to_string(),
        rel_id,
        external: external_hint,
        x: xf.ox + x * xf.sx,
        y: xf.oy + y * xf.sy,
        w: w * xf.sx,
        h: h * xf.sy,
    })
}

/// อ่านค่าการเล่นของวิดีโอแต่ละ shape จาก <p:timing>
pub fn parse_timing(xml: &str) -> HashMap<String, Timing> {
    let mut map: HashMap<String, Timing> = HashMap::new();
    let Ok(doc) = Document::parse(xml) else { return map };
    let spid_of = |n: Node| {
        n.descendants()
            .find(|d| d.tag_name().name() == "spTgt")
            .and_then(|d| d.attribute("spid"))
            .map(String::from)
    };

    // <p:video><p:cMediaNode vol mute><p:cTn repeatCount="indefinite">…<p:spTgt spid>
    for video in doc.descendants().filter(|n| n.tag_name().name() == "video") {
        let Some(node) = child(video, "cMediaNode") else { continue };
        let Some(spid) = spid_of(node) else { continue };
        let t = map.entry(spid).or_default();
        t.muted = matches!(node.attribute("mute"), Some("1" | "true"));
        if let Some(v) = node.attribute("vol").and_then(|v| v.parse::<f64>().ok()) {
            t.volume = (v / 100_000.0).clamp(0.0, 1.0);
        }
        t.looped = node
            .descendants()
            .any(|d| d.tag_name().name() == "cTn" && d.attribute("repeatCount") == Some("indefinite"));
    }

    // คำสั่งเล่น: <p:cmd cmd="playFrom(0.0)"> ใต้ cTn ที่ nodeType = afterEffect/withEffect = เล่นอัตโนมัติ
    for cmd in doc.descendants().filter(|n| {
        n.tag_name().name() == "cmd" && n.attribute("cmd").is_some_and(|c| c.starts_with("playFrom"))
    }) {
        let Some(spid) = spid_of(cmd) else { continue };
        let node_type = cmd
            .ancestors()
            .filter(|a| a.tag_name().name() == "cTn")
            .find_map(|a| a.attribute("nodeType"));
        let in_trigger = cmd.ancestors().any(|a| a.attribute("nodeType") == Some("interactiveSeq"));
        let auto = matches!(node_type, Some("afterEffect" | "withEffect")) && !in_trigger;
        let t = map.entry(spid).or_default();
        t.autoplay |= auto;
    }
    map
}

fn rels(xml: &str) -> HashMap<String, (String, bool)> {
    let mut out = HashMap::new();
    let Ok(doc) = Document::parse(xml) else { return out };
    for r in doc.descendants().filter(|n| n.tag_name().name() == "Relationship") {
        if let (Some(id), Some(target)) = (r.attribute("Id"), r.attribute("Target")) {
            out.insert(id.to_string(), (target.to_string(), r.attribute("TargetMode") == Some("External")));
        }
    }
    out
}

/// รวม path แบบ zip (ไม่มี ..)
fn resolve(base_dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') { vec![] } else { base_dir.split('/').filter(|s| !s.is_empty()).collect() };
    for seg in target.trim_start_matches('/').split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

/// แตกวิดีโอทั้งหมดใน PPTX ออกมาไว้ที่ `out_dir/raw-video-N.ext`
/// โน้ตผู้พูดของสไลด์: ข้อความในกล่อง body ของ notesSlide (ย่อหน้าละบรรทัด)
pub fn parse_notes(xml: &str) -> String {
    let Ok(doc) = Document::parse(xml) else { return String::new() };
    let mut lines: Vec<String> = Vec::new();
    for sp in doc.descendants().filter(|n| n.tag_name().name() == "sp") {
        let is_body = sp
            .descendants()
            .find(|n| n.tag_name().name() == "ph")
            .is_some_and(|ph| ph.attribute("type") == Some("body"));
        if !is_body {
            continue;
        }
        for p in sp.descendants().filter(|n| n.tag_name().name() == "p" && n.tag_name().namespace() == Some(NS_A)) {
            let mut line = String::new();
            for n in p.descendants() {
                match n.tag_name().name() {
                    "t" => line.push_str(n.text().unwrap_or("")),
                    "br" => line.push('\n'),
                    _ => {}
                }
            }
            lines.push(line.trim_end().to_string());
        }
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let text = lines.join("\n");
    text.trim_start_matches('\n').chars().take(8000).collect()
}

/// วิดีโอ คำเตือน และโน้ตผู้พูด (index 0 = หน้า 1) ของไฟล์ PPTX
pub fn extract_videos(pptx: &Path, out_dir: &Path) -> Result<(Vec<FoundVideo>, Vec<String>, Vec<String>), String> {
    let file = std::fs::File::open(pptx).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("อ่านไฟล์ PPTX ไม่ได้: {e}"))?;
    let mut warnings = Vec::new();

    let pres = read_entry(&mut zip, "ppt/presentation.xml").ok_or("ไม่พบ ppt/presentation.xml")?;
    let pres_rels = rels(&read_entry(&mut zip, "ppt/_rels/presentation.xml.rels").unwrap_or_default());
    let (slide_w, slide_h, slide_rids) = {
        let doc = Document::parse(&pres).map_err(|e| e.to_string())?;
        let sz = doc.descendants().find(|n| n.tag_name().name() == "sldSz");
        let w = num(sz, "cx");
        let h = num(sz, "cy");
        let ids: Vec<String> = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "sldId")
            .filter_map(|n| n.attribute((NS_R, "id")).map(String::from))
            .collect();
        (if w > 0.0 { w } else { 12_192_000.0 }, if h > 0.0 { h } else { 6_858_000.0 }, ids)
    };

    let mut found = Vec::new();
    let mut extracted: HashMap<String, PathBuf> = HashMap::new();
    let mut visible = 0u32;
    let mut notes: Vec<String> = Vec::new();
    for rid in slide_rids {
        let Some((target, _)) = pres_rels.get(&rid) else { continue };
        let slide_path = resolve("ppt", target);
        let Some(xml) = read_entry(&mut zip, &slide_path) else { continue };
        let hidden = Document::parse(&xml)
            .ok()
            .and_then(|d| d.root_element().attribute("show").map(|s| s == "0" || s == "false"))
            .unwrap_or(false);
        if hidden {
            continue;
        }
        visible += 1;
        let (dir, fname) = slide_path.rsplit_once('/').unwrap_or(("", &slide_path));
        let slide_rels = rels(&read_entry(&mut zip, &format!("{dir}/_rels/{fname}.rels")).unwrap_or_default());
        let note = slide_rels
            .values()
            .find(|(t, ext)| !ext && t.contains("notesSlide"))
            .and_then(|(t, _)| read_entry(&mut zip, &resolve(dir, t)))
            .map(|x| parse_notes(&x))
            .unwrap_or_default();
        notes.resize(visible as usize - 1, String::new());
        notes.push(note);
        let shapes = parse_slide_videos(&xml);
        if shapes.is_empty() {
            continue;
        }
        let timing = parse_timing(&xml);
        for s in shapes {
            let Some((target, external)) = slide_rels.get(&s.rel_id) else { continue };
            if *external || s.external {
                warnings.push(format!("สไลด์ {visible}: วิดีโอ \"{}\" เป็นลิงก์ไปไฟล์ภายนอก เล่นไม่ได้ — ฝังวิดีโอในไฟล์ก่อน", s.name));
                continue;
            }
            let media_path = resolve(dir, target);
            let path = if let Some(p) = extracted.get(&media_path) {
                p.clone()
            } else {
                let ext = Path::new(&media_path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
                    .unwrap_or_else(|| "bin".into());
                let dest = out_dir.join(format!("raw-video-{}.{ext}", extracted.len() + 1));
                let mut entry = match zip.by_name(&media_path) {
                    Ok(e) => e,
                    Err(_) => {
                        warnings.push(format!("สไลด์ {visible}: ไม่พบไฟล์วิดีโอ {media_path} ในไฟล์ PPTX"));
                        continue;
                    }
                };
                let mut f = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut f).map_err(|e| e.to_string())?;
                extracted.insert(media_path.clone(), dest.clone());
                dest
            };
            let t = timing.get(&s.spid).copied().unwrap_or_default();
            found.push(FoundVideo {
                slide: visible,
                path,
                name: s.name,
                x: (s.x / slide_w).clamp(0.0, 1.0),
                y: (s.y / slide_h).clamp(0.0, 1.0),
                w: (s.w / slide_w).clamp(0.0, 1.0),
                h: (s.h / slide_h).clamp(0.0, 1.0),
                autoplay: t.autoplay,
                looped: t.looped,
                muted: t.muted,
                volume: t.volume,
            });
        }
    }
    if notes.iter().all(String::is_empty) {
        notes.clear();
    }
    Ok((found, warnings, notes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDE: &str = r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">
<p:cSld><p:spTree>
  <p:pic><p:nvPicPr><p:cNvPr id="3" name="clip.mp4"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId3"/>
    <p:extLst><p:ext uri="x"><p14:media xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" r:embed="rId2"/></p:ext></p:extLst></p:nvPr></p:nvPicPr>
    <p:spPr><a:xfrm><a:off x="100" y="200"/><a:ext cx="300" cy="400"/></a:xfrm></p:spPr></p:pic>
  <p:grpSp><p:grpSpPr><a:xfrm><a:off x="1000" y="1000"/><a:ext cx="200" cy="200"/><a:chOff x="0" y="0"/><a:chExt cx="100" cy="100"/></a:xfrm></p:grpSpPr>
    <p:pic><p:nvPicPr><p:cNvPr id="7" name="in-group"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId9"/></p:nvPr></p:nvPicPr>
      <p:spPr><a:xfrm><a:off x="10" y="20"/><a:ext cx="50" cy="50"/></a:xfrm></p:spPr></p:pic>
  </p:grpSp>
  <mc:AlternateContent><mc:Choice Requires="p14">
    <p:pic><p:nvPicPr><p:cNvPr id="8" name="alt"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId5"/></p:nvPr></p:nvPicPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/></a:xfrm></p:spPr></p:pic></mc:Choice>
    <mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="8" name="alt"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId5"/></p:nvPr></p:nvPicPr>
      <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="10" cy="10"/></a:xfrm></p:spPr></p:pic></mc:Fallback></mc:AlternateContent>
  <p:pic><p:nvPicPr><p:cNvPr id="4" name="just a picture"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>
    <p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1" cy="1"/></a:xfrm></p:spPr></p:pic>
</p:spTree></p:cSld>
<p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="mainSeq"><p:childTnLst>
  <p:par><p:cTn id="3"><p:childTnLst><p:par><p:cTn id="4"><p:childTnLst>
    <p:par><p:cTn id="5" nodeType="afterEffect"><p:childTnLst>
      <p:cmd type="call" cmd="playFrom(0.0)"><p:cBhvr><p:cTn id="6"/><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cBhvr></p:cmd>
    </p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>
  <p:par><p:cTn id="7" nodeType="clickEffect"><p:childTnLst>
      <p:cmd type="call" cmd="playFrom(0.0)"><p:cBhvr><p:cTn id="8"/><p:tgtEl><p:spTgt spid="7"/></p:tgtEl></p:cBhvr></p:cmd>
  </p:childTnLst></p:cTn></p:par>
</p:childTnLst></p:cTn></p:seq>
  <p:video><p:cMediaNode vol="50000" mute="1"><p:cTn id="9" repeatCount="indefinite"/><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cMediaNode></p:video>
</p:childTnLst></p:cTn></p:par></p:tnLst></p:timing></p:sld>"#;

    #[test]
    fn finds_videos_with_group_transform_and_no_duplicates() {
        let v = parse_slide_videos(SLIDE);
        assert_eq!(v.len(), 3, "{v:?}");
        assert_eq!(v[0].rel_id, "rId2"); // p14:media ชนะ videoFile
        assert_eq!((v[0].x, v[0].y, v[0].w, v[0].h), (100.0, 200.0, 300.0, 400.0));
        // ในกลุ่ม: off 1000 + 10*2 = 1020, ขนาด 50*2 = 100
        assert_eq!((v[1].x, v[1].y, v[1].w, v[1].h), (1020.0, 1040.0, 100.0, 100.0));
        assert_eq!(v[2].name, "alt");
    }

    #[test]
    fn reads_speaker_notes() {
        let xml = r#"<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree>
          <p:sp><p:nvSpPr><p:cNvPr id="2" name="img"/><p:cNvSpPr/><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr></p:sp>
          <p:sp><p:nvSpPr><p:cNvPr id="3" name="notes"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
            <p:txBody><a:p><a:r><a:t>รอวิดีโอ</a:t></a:r><a:r><a:t>จบก่อน</a:t></a:r></a:p><a:p><a:r><a:t>บรรทัด 2</a:t></a:r><a:br/><a:r><a:t>ต่อ</a:t></a:r></a:p><a:p/></p:txBody></p:sp>
          <p:sp><p:nvSpPr><p:cNvPr id="4" name="num"/><p:cNvSpPr/><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>5</a:t></a:r></a:p></p:txBody></p:sp>
        </p:spTree></p:cSld></p:notes>"#;
        assert_eq!(parse_notes(xml), "รอวิดีโอจบก่อน\nบรรทัด 2\nต่อ");
    }

    #[test]
    fn reads_timing() {
        let t = parse_timing(SLIDE);
        let a = t["3"];
        assert!(a.autoplay && a.looped && a.muted);
        assert!((a.volume - 0.5).abs() < 1e-9);
        assert!(!t["7"].autoplay);
    }

    #[test]
    fn resolves_paths() {
        assert_eq!(resolve("ppt/slides", "../media/media1.mp4"), "ppt/media/media1.mp4");
        assert_eq!(resolve("ppt", "slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("ppt/slides", "/ppt/media/x.mp4"), "ppt/media/x.mp4");
    }
}
