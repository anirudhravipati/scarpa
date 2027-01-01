// Headless mobile-viewport screenshot helper for the embedded phone page (optional dev
// tooling; plain Node 22+, no npm packages). Uses a true 390x844 CSS-pixel viewport via
// Chrome DevTools Protocol device metrics (Chrome on Windows enforces a minimum window
// width, so --window-size=390 crops a wider layout instead of emulating a phone).
//
// Usage:
//   node scripts/phone_shot.mjs <url> <out.png> [light|dark] [width] [height]
// Example:
//   node scripts/phone_shot.mjs "file:///.../assets/index.html?demo=state&tab=talk" screenshots/talk.png light
// Set CHROME_PATH to override the browser executable.
import { spawn } from 'node:child_process';
import { writeFileSync, mkdtempSync, rmSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { createServer } from 'node:net';

const [url, out, scheme = 'light', widthArg = '390', heightArg = '844'] = process.argv.slice(2);
if (!url || !out) {
  console.error('usage: node scripts/phone_shot.mjs <url> <out.png> [light|dark] [width] [height]');
  process.exit(2);
}
const width = Number(widthArg);
const height = Number(heightArg);

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ].filter(Boolean);
  for (const c of candidates) { if (existsSync(c)) { return c; } }
  throw new Error('No Chrome/Edge found; set CHROME_PATH');
}
const chrome = findChrome();
const port = await new Promise((resolve, reject) => {
  const srv = createServer();
  srv.once('error', reject);
  srv.listen(0, '127.0.0.1', () => { const p = srv.address().port; srv.close(() => resolve(p)); });
});
const profile = mkdtempSync(join(tmpdir(), 'scarpa-shot-'));
const proc = spawn(chrome, [
  '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, 'about:blank'
], { stdio: 'ignore' });
const sleep = ms => new Promise(r => setTimeout(r, ms));

async function wsEndpoint() {
  for (let i = 0; i < 80; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find(t => t.type === 'page');
      if (page) { return page.webSocketDebuggerUrl; }
    } catch (e) {}
    await sleep(150);
  }
  throw new Error('Chrome DevTools endpoint did not start');
}

try {
  const ws = new WebSocket(await wsEndpoint());
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  let nextId = 1;
  const pending = new Map();
  const events = [];
  ws.onmessage = ev => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? reject(new Error(JSON.stringify(msg.error))) : resolve(msg.result);
    } else if (msg.method) { events.push(msg); }
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const id = nextId++;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ id, method, params }));
  });
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: true });
  await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] });
  await send('Page.navigate', { url });
  const started = Date.now();
  while (!events.some(e => e.method === 'Page.loadEventFired') && Date.now() - started < 5000) { await sleep(50); }
  await sleep(450);
  const metrics = await send('Runtime.evaluate', {
    expression: 'JSON.stringify({w:window.innerWidth,h:window.innerHeight,dpr:window.devicePixelRatio,sw:document.documentElement.scrollWidth,sh:document.documentElement.scrollHeight})',
    returnByValue: true,
  });
  const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true, captureBeyondViewport: false });
  writeFileSync(out, Buffer.from(shot.data, 'base64'));
  console.log(`wrote ${out} at ${width}x${height} (${scheme}); layout ${metrics.result.value}`);
  ws.close();
} finally {
  proc.kill();
  await sleep(150);
  try { rmSync(profile, { recursive: true, force: true }); } catch (e) {}
}
