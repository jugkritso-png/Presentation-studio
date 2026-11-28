'use strict';
/**
 * แปลงไฟล์ PPT/PPTX/ODP/PDF เป็นภาพสไลด์ (PNG) + ภาพย่อ (JPEG)
 *
 *   PPT/PPTX/ODP/KEY ──(LibreOffice headless)──▶ PDF ──(pdftoppm)──▶ PNG ต่อหน้า
 *
 * ต้องติดตั้ง LibreOffice (soffice) และ poppler-utils (pdftoppm) ในเครื่องเซิร์ฟเวอร์
 */
const { spawn } = require('child_process');
const fs = require('fs');
const fsp = fs.promises;
const path = require('path');
const os = require('os');

const SOFFICE = process.env.SOFFICE_PATH || findBinary(['soffice', 'libreoffice'], [
  'C:\\Program Files\\LibreOffice\\program\\soffice.exe',
  '/Applications/LibreOffice.app/Contents/MacOS/soffice',
]);
const PDFTOPPM = process.env.PDFTOPPM_PATH || findBinary(['pdftoppm'], []);

const OFFICE_EXT = new Set(['.ppt', '.pptx', '.pps', '.ppsx', '.pptm', '.odp', '.key']);
const PDF_EXT = new Set(['.pdf']);
const IMAGE_EXT = new Set(['.png', '.jpg', '.jpeg', '.webp']);

function findBinary(names, extraPaths) {
  const dirs = (process.env.PATH || '').split(path.delimiter);
  const exts = process.platform === 'win32' ? ['.exe', '.cmd', ''] : [''];
  for (const name of names) {
    for (const dir of dirs) {
      for (const ext of exts) {
        const p = path.join(dir, name + ext);
        try { fs.accessSync(p, fs.constants.X_OK); return p; } catch { /* next */ }
      }
    }
  }
  for (const p of extraPaths) if (fs.existsSync(p)) return p;
  return null;
}

function run(cmd, args, opts = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd, args, { stdio: ['ignore', 'pipe', 'pipe'], ...opts });
    let out = '';
    let err = '';
    const timer = opts.timeoutMs ? setTimeout(() => child.kill('SIGKILL'), opts.timeoutMs) : null;
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { err += d; });
    child.on('error', (e) => { if (timer) clearTimeout(timer); reject(e); });
    child.on('close', (code) => {
      if (timer) clearTimeout(timer);
      if (code === 0) resolve({ out, err });
      else reject(new Error(`${path.basename(cmd)} exited with code ${code}: ${(err || out).trim().slice(0, 500)}`));
    });
  });
}

// LibreOffice ทำงานพร้อมกันหลาย instance ไม่ได้ดีนัก จึงทำทีละไฟล์ผ่านคิว
let queue = Promise.resolve();
function enqueue(task) {
  const p = queue.then(task, task);
  queue = p.catch(() => {});
  return p;
}

async function officeToPdf(inputFile, outDir) {
  if (!SOFFICE) throw new Error('ไม่พบ LibreOffice (soffice) — ติดตั้ง LibreOffice หรือกำหนด SOFFICE_PATH');
  const profile = path.join(os.tmpdir(), `ps-lo-profile-${process.pid}`);
  const profileUrl = 'file://' + (process.platform === 'win32' ? '/' : '') + profile.replace(/\\/g, '/');
  await run(SOFFICE, [
    `-env:UserInstallation=${profileUrl}`,
    '--headless', '--norestore', '--nologo', '--nodefault',
    '--convert-to', 'pdf', '--outdir', outDir, inputFile,
  ], { timeoutMs: 10 * 60 * 1000 });
  const pdf = path.join(outDir, path.basename(inputFile, path.extname(inputFile)) + '.pdf');
  if (!fs.existsSync(pdf)) throw new Error('LibreOffice แปลงไฟล์ไม่สำเร็จ (ไม่พบไฟล์ PDF ผลลัพธ์)');
  return pdf;
}

async function pdfToImages(pdfFile, slidesDir, { width, thumbWidth }) {
  if (!PDFTOPPM) throw new Error('ไม่พบ pdftoppm — ติดตั้ง poppler-utils หรือกำหนด PDFTOPPM_PATH');
  await fsp.mkdir(slidesDir, { recursive: true });
  const tmpPrefix = path.join(slidesDir, 'raw');
  const thumbPrefix = path.join(slidesDir, 'rawthumb');
  await run(PDFTOPPM, ['-png', '-scale-to-x', String(width), '-scale-to-y', '-1', pdfFile, tmpPrefix],
    { timeoutMs: 20 * 60 * 1000 });
  await run(PDFTOPPM, ['-jpeg', '-jpegopt', 'quality=80', '-scale-to-x', String(thumbWidth), '-scale-to-y', '-1', pdfFile, thumbPrefix],
    { timeoutMs: 20 * 60 * 1000 });
  const pages = await renameSequence(slidesDir, 'raw-', 'slide-', '.png');
  await renameSequence(slidesDir, 'rawthumb-', 'thumb-', '.jpg');
  return pages;
}

// pdftoppm ตั้งชื่อไฟล์เป็น raw-1.png / raw-01.png / raw-001.png ตามจำนวนหน้า → เปลี่ยนเป็น slide-1.png
async function renameSequence(dir, fromPrefix, toPrefix, ext) {
  const files = (await fsp.readdir(dir))
    .filter((f) => f.startsWith(fromPrefix) && /^\d+$/.test(f.slice(fromPrefix.length).split('.')[0]))
    .map((f) => ({ f, n: parseInt(f.slice(fromPrefix.length), 10) }))
    .sort((a, b) => a.n - b.n);
  for (const { f, n } of files) {
    await fsp.rename(path.join(dir, f), path.join(dir, `${toPrefix}${n}${ext}`));
  }
  return files.length;
}

async function imageSize(pngFile) {
  // อ่านขนาดจาก PNG IHDR header
  const fd = await fsp.open(pngFile, 'r');
  try {
    const buf = Buffer.alloc(24);
    await fd.read(buf, 0, 24, 0);
    return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
  } finally {
    await fd.close();
  }
}

/**
 * @param {string} inputFile ไฟล์ต้นฉบับ
 * @param {string} workDir   โฟลเดอร์ของงานนำเสนอ
 * @returns {Promise<{pages:number,width:number,height:number}>}
 */
async function convert(inputFile, workDir, opts = {}) {
  const width = opts.width || 1920;
  const thumbWidth = opts.thumbWidth || 400;
  const ext = path.extname(inputFile).toLowerCase();
  const slidesDir = path.join(workDir, 'slides');

  if (IMAGE_EXT.has(ext)) {
    // ภาพนิ่งเดี่ยว ใช้เป็นสไลด์ 1 หน้า
    await fsp.mkdir(slidesDir, { recursive: true });
    const outExt = ext === '.jpeg' ? '.jpg' : ext;
    await fsp.copyFile(inputFile, path.join(slidesDir, `slide-1${outExt}`));
    await fsp.copyFile(inputFile, path.join(slidesDir, `thumb-1${outExt}`));
    return { pages: 1, width: 0, height: 0, slideExt: outExt, thumbExt: outExt };
  }

  let pdf;
  if (PDF_EXT.has(ext)) {
    pdf = inputFile;
  } else if (OFFICE_EXT.has(ext)) {
    pdf = await enqueue(() => officeToPdf(inputFile, workDir));
  } else {
    throw new Error(`ไม่รองรับไฟล์ชนิด ${ext}`);
  }

  const pages = await pdfToImages(pdf, slidesDir, { width, thumbWidth });
  if (!pages) throw new Error('ไม่พบหน้าในเอกสาร');
  const size = await imageSize(path.join(slidesDir, 'slide-1.png'));
  return { pages, ...size, slideExt: '.png', thumbExt: '.jpg' };
}

function capabilities() {
  return { soffice: !!SOFFICE, pdftoppm: !!PDFTOPPM };
}

const ACCEPTED_EXT = [...OFFICE_EXT, ...PDF_EXT, ...IMAGE_EXT];

module.exports = { convert, capabilities, ACCEPTED_EXT };
