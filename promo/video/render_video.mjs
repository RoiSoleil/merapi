import { spawn } from 'node:child_process';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const timeline = JSON.parse(await readFile(path.join(__dirname, 'timeline.json'), 'utf8'));
const total = timeline.total;
const fps = Number(process.env.FPS || 30);
const startTime = process.env.START ? Number(process.env.START) : 0;
const endTime = process.env.END ? Number(process.env.END) : total;
const profileDir = await mkdtemp(path.join(os.tmpdir(), 'merapi-video-chrome-'));
const port = Number(process.env.CDP_PORT || 9333);

const firstFrame = process.env.FRAME_START ? Number(process.env.FRAME_START) : Math.max(0, Math.floor(startTime * fps));
const lastFrame = process.env.FRAME_END ? Number(process.env.FRAME_END) : Math.min(Math.round(total * fps) - 1, Math.ceil(endTime * fps) - 1);
const numFrames = lastFrame - firstFrame + 1;
if (numFrames <= 0) throw new Error('No frames to render');

const chrome = spawn('google-chrome', [
  '--headless=new', '--no-sandbox', '--hide-scrollbars', '--disable-gpu',
  '--force-device-scale-factor=1', '--window-size=1920,1080',
  '--disable-background-timer-throttling', '--disable-renderer-backgrounding',
  '--disable-backgrounding-occluded-windows',
  `--remote-debugging-port=${port}`, `--user-data-dir=${profileDir}`, 'about:blank',
], { stdio: ['ignore', 'ignore', 'ignore'] });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function getPageTarget() {
  for (let i = 0; i < 100; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      const list = await r.json();
      const page = list.find((t) => t.type === 'page');
      if (page) return page;
    } catch {}
    await sleep(100);
  }
  throw new Error('Chrome CDP page target not found');
}

let ws;
let nextId = 1;
const pending = new Map();
const events = new Map();

function cdp(method, params = {}) {
  return new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
}
function waitEvent(method, timeoutMs = 15000) {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`Timeout waiting for ${method}`)), timeoutMs);
    events.set(method, (params) => { clearTimeout(timer); events.delete(method); resolve(params); });
  });
}

try {
  const page = await getPageTarget();
  ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true });
    ws.addEventListener('error', reject, { once: true });
  });
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(`${msg.error.message} (${msg.error.code})`));
      else resolve(msg.result);
    } else if (msg.method && events.has(msg.method)) {
      events.get(msg.method)(msg.params);
    }
  });
  await cdp('Page.enable');
  await cdp('Runtime.enable');
  await cdp('Emulation.setDeviceMetricsOverride', { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });
  const loadPromise = waitEvent('Page.loadEventFired', 20000);
  await cdp('Page.navigate', { url: 'file://' + path.join(__dirname, 'video.html') });
  await loadPromise;
  await cdp('Runtime.evaluate', {
    expression: 'document.fonts.ready.then(() => true)',
    awaitPromise: true,
    returnByValue: true,
  });

  const t0 = Date.now();
  for (let i = firstFrame; i <= lastFrame; i++) {
    const t = i / fps;
    const res = await cdp('Runtime.evaluate', {
      expression: `window.renderFrame(${t}); true`,
      returnByValue: true,
    });
    if (res.exceptionDetails) throw new Error('renderFrame failed: ' + JSON.stringify(res.exceptionDetails));
    const shot = await cdp('Page.captureScreenshot', {
      format: 'png',
      fromSurface: true,
      captureBeyondViewport: false,
      optimizeForSpeed: true,
    });
    if (!process.stdout.write(Buffer.from(shot.data, 'base64'))) {
      await new Promise((r) => process.stdout.once('drain', r));
    }
    if ((i - firstFrame + 1) % 100 === 0 || i === lastFrame) {
      const done = i - firstFrame + 1;
      const elapsed = (Date.now() - t0) / 1000;
      const rate = done / elapsed;
      const left = (numFrames - done) / Math.max(rate, 0.001);
      console.error(`${done}/${numFrames} frames (${rate.toFixed(1)} fps, ~${left.toFixed(0)}s left)`);
    }
  }
  console.error(`Done: frames ${firstFrame}..${lastFrame} (${numFrames})`);
} finally {
  try { if (ws) ws.close(); } catch {}
  try { chrome.kill('SIGTERM'); } catch {}
  await new Promise((r) => (chrome.exitCode !== null ? r() : chrome.once('exit', r)));
  await rm(profileDir, { recursive: true, force: true });
}
