#!/usr/bin/env python3
"""สร้างไฟล์ตัวอย่างของเว็บเดโม (ต้องมี python-pptx และ ffmpeg)

    python3 demo/make_samples.py demo/samples
"""
import os
import subprocess
import sys
import tempfile

from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.util import Inches, Pt

out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "samples")
os.makedirs(out, exist_ok=True)
tmp = tempfile.mkdtemp()


def ff(*args):
    subprocess.run(["ffmpeg", "-v", "error", "-y", *args], check=True)


# คลิปสั้นสำหรับ Playlist / วิดีโอในสไลด์ (ภาพทดสอบ + เสียงโทน)
clips = [
    ("Opening", "testsrc2=size=960x540:rate=30", 440),
    ("Sponsor", "gradients=size=960x540:rate=30:speed=0.02:c0=#1e3a8a:c1=#e5383b", 554),
    ("Highlight", "gradients=size=960x540:rate=30:speed=0.03:c0=#065f46:c1=#f59e0b:type=radial", 659),
]
for name, src, freq in clips:
    ff("-f", "lavfi", "-i", src, "-f", "lavfi", "-i", f"sine=frequency={freq}:sample_rate=48000",
       "-t", "6", "-c:v", "libx264", "-preset", "slow", "-crf", "32", "-pix_fmt", "yuv420p",
       "-c:a", "aac", "-b:a", "64k", "-movflags", "+faststart", os.path.join(out, f"{name}.mp4"))

clip = os.path.join(out, "Opening.mp4")
poster = os.path.join(tmp, "poster.png")
ff("-ss", "1", "-i", clip, "-frames:v", "1", poster)

BG = RGBColor(0x11, 0x14, 0x1A)
ACCENT = RGBColor(0x3D, 0x8B, 0xFD)
RED = RGBColor(0xE5, 0x38, 0x3B)
WHITE = RGBColor(0xFF, 0xFF, 0xFF)
MUTED = RGBColor(0x8B, 0x94, 0xA7)

prs = Presentation()
prs.slide_width, prs.slide_height = Inches(13.333), Inches(7.5)


def slide(title, subtitle="", bullets=(), notes=""):
    s = prs.slides.add_slide(prs.slide_layouts[6])
    if notes:
        s.notes_slide.notes_text_frame.text = notes  # โน้ตผู้พูด (แสดงบนจอผู้พูด)
    s.background.fill.solid()
    s.background.fill.fore_color.rgb = BG
    bar = s.shapes.add_shape(1, Inches(0.8), Inches(1.0), Inches(0.15), Inches(1.1))
    bar.fill.solid(); bar.fill.fore_color.rgb = RED; bar.line.fill.background()
    tb = s.shapes.add_textbox(Inches(1.2), Inches(0.85), Inches(11), Inches(1.4))
    p = tb.text_frame.paragraphs[0]
    p.text = title; p.font.size = Pt(54); p.font.bold = True; p.font.color.rgb = WHITE
    if subtitle:
        p2 = tb.text_frame.add_paragraph()
        p2.text = subtitle; p2.font.size = Pt(24); p2.font.color.rgb = MUTED
    if bullets:
        bt = s.shapes.add_textbox(Inches(1.2), Inches(2.8), Inches(5.6), Inches(4)).text_frame
        bt.word_wrap = True
        for i, b in enumerate(bullets):
            q = bt.paragraphs[0] if i == 0 else bt.add_paragraph()
            q.text = "• " + b; q.font.size = Pt(26); q.font.color.rgb = WHITE; q.space_after = Pt(14)
    return s


slide("Presentation Studio", "ระบบนำเสนอสำหรับงานสตูดิโอ · จอ LED + Live Stream",
      notes="สวัสดีทุกคน แนะนำตัวสั้น ๆ\nบอกหัวข้อวันนี้: ส่งภาพขึ้นจอ LED และไลฟ์พร้อมกัน")
slide("ทำอะไรได้บ้าง", "", ["เปิด PPTX / PDF / วิดีโอ", "ส่งภาพไปจอ LED และ OBS / vMix", "เล่นวิดีโอตรงกันทุกจอ", "Playlist และลิงก์จากแหล่งอื่น"],
      notes="• เน้นว่าเปิดไฟล์ได้ทุกแบบ\n• ชี้ไปที่จอ LED ด้านหลัง\n• ส่งต่อไปสไลด์วิดีโอ")
s3 = slide("วิดีโอในสไลด์", "กด ถัดไป เพื่อเล่นวิดีโอ (แบบ PowerPoint)", ["ตำแหน่งตรงกับในไฟล์", "จอ LED กับสตรีมเล่นเฟรมเดียวกัน"],
           notes="• กดถัดไปเพื่อเล่นวิดีโอ\n• รอวิดีโอเล่นจบก่อนพูดต่อ")
s3.shapes.add_movie(clip, Inches(7.0), Inches(2.6), Inches(5.6), Inches(3.15), poster_frame_image=poster, mime_type="video/mp4")
slide("สลับจอได้อิสระ", "", ["Blackout / Freeze ทีละจอ", "PIP ซ้อนบนกล้องในสตรีม", "Test pattern สำหรับจัดจอ LED"])
slide("ขอบคุณ", "ลองเปิด Playlist “ช่วงพักเบรก” และหน้าเว็บ “ผลโหวตสด” ในคลัง",
      notes="ขอบคุณ แล้วเชิญเข้าช่วงถาม-ตอบ")
prs.save(os.path.join(out, "ตัวอย่างงานนำเสนอ.pptx"))

# โลโก้พื้นโปร่งใส สำหรับลองกราฟิกซ้อน
from PIL import Image, ImageDraw
logo = Image.new("RGBA", (512, 512), (0, 0, 0, 0))
d = ImageDraw.Draw(logo)
d.rounded_rectangle((16, 16, 496, 496), radius=110, fill=(239, 68, 68, 255))
d.ellipse((176, 176, 336, 336), fill=(255, 255, 255, 255))
logo.save(os.path.join(out, "Logo.png"))
print("สร้างไฟล์ตัวอย่างใน", out)
