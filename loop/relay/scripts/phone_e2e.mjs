// Optional real-browser end-to-end check for the phone interface page (plain Node 22+,
// no npm packages; not part of `cargo test`). Launches a loopback `scarpa-relay` with
// --no-tls, drives the real WebSocket path in headless Chrome/Edge through the DevTools
// protocol with fake media devices, and checks:
//   state snapshot delivery, tab rendering, Review accept -> queued intent, proposal
//   acceptance state update, TTS PCM16/Opus handling, Camera tab state, push-to-talk
//   voice_start/SCA1 audio/voice_stop, and no uncaught page exceptions.
// Requires Chrome/Edge (set CHROME_PATH to override) and a built relay binary:
//   cargo build
//   node scripts/phone_e2e.mjs "$env:CARGO_TARGET_DIR\debug\scarpa-relay.exe"
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { createServer } from 'node:net';

const exe = process.argv[2];
if (!exe || !existsSync(exe)) {
  console.error('usage: node scripts/phone_e2e.mjs <path-to-scarpa-relay(.exe)>');
  process.exit(2);
}
const TOKEN = 'e2e-token-0123456789';
const results = [];
function check(name, ok, extra = '') {
  results.push({ name, ok });
  console.log((ok ? 'PASS ' : 'FAIL ') + name + (extra && !ok ? ' :: ' + extra : ''));
}
const sleep = ms => new Promise(r => setTimeout(r, ms));

function findChrome() {
  const candidates = [
    process.env.CHROME_PATH,
    'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
    'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser',
  ].filter(Boolean);
  for (const c of candidates) { if (existsSync(c)) { return c; } }
  throw new Error('No Chrome/Edge found; set CHROME_PATH');
}

const server = spawn(exe, ['serve', '--bind', '127.0.0.1', '--port', '0', '--no-tls', '--token', TOKEN], { stdio: ['ignore', 'pipe', 'pipe'] });
let port = null;
let outBuf = '';
server.stdout.on('data', chunk => {
  outBuf += chunk.toString();
  const m = outBuf.match(/local url\s+http:\/\/127\.0\.0\.1:(\d+)\/join/);
  if (m && !port) { port = Number(m[1]); }
});
for (let i = 0; i < 100 && !port; i++) { await sleep(100); }
if (!port) { console.error('relay did not start:', outBuf); server.kill(); process.exit(2); }
const base = `http://127.0.0.1:${port}`;

const debugPort = await new Promise((resolve, reject) => {
  const srv = createServer();
  srv.once('error', reject);
  srv.listen(0, '127.0.0.1', () => { const p = srv.address().port; srv.close(() => resolve(p)); });
});
const profile = mkdtempSync(join(tmpdir(), 'scarpa-e2e-'));
const chrome = spawn(findChrome(), [
  '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
  `--remote-debugging-port=${debugPort}`, `--user-data-dir=${profile}`,
  '--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required',
  'about:blank'
], { stdio: 'ignore' });

async function wsEndpoint() {
  for (let i = 0; i < 80; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${debugPort}/json/list`)).json();
      const page = list.find(t => t.type === 'page');
      if (page) { return page.webSocketDebuggerUrl; }
    } catch (e) {}
    await sleep(150);
  }
  throw new Error('Chrome DevTools endpoint did not start');
}

try {
  const ws = new WebSocket(await wsEndpoint());
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 1;
  const pending = new Map();
  const pageErrors = [];
  ws.onmessage = ev => {
    const m = JSON.parse(ev.data);
    if (m.id && pending.has(m.id)) {
      const p = pending.get(m.id); pending.delete(m.id);
      m.error ? p.reject(new Error(JSON.stringify(m.error))) : p.resolve(m.result);
    } else if (m.method === 'Runtime.exceptionThrown') {
      pageErrors.push(JSON.stringify(m.params.exceptionDetails).slice(0, 300));
    }
  };
  const send = (method, params = {}) => new Promise((resolve, reject) => {
    const mid = id++; pending.set(mid, { resolve, reject });
    ws.send(JSON.stringify({ id: mid, method, params }));
  });
  const evaluate = async expression => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) { throw new Error('evaluate failed: ' + JSON.stringify(r.exceptionDetails).slice(0, 240)); }
    return r.result.value;
  };
  const publish = async state => {
    const r = await fetch(base + '/api/interface/state', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(state) });
    return { status: r.status, json: await r.json() };
  };
  const events = async (after = 0) => (await (await fetch(base + `/api/interface/events?after=${after}`)).json());
  const stateBase = (seq, status, proposalState) => ({
    schema: 'scarpa.phone/1', seq,
    plan: { name: 'Hana House — Ground floor', sheets: ['A101'], active_space: 'Living room' },
    agent: { id: 'scarpa-agent', name: 'Scarpa Agent', status },
    transcript: [
      { id: 't1', role: 'user', text: 'Check the south wall', at_seq: 1 },
      { id: 't2', role: 'agent', text: 'One proposal is ready; nothing has changed yet.', at_seq: 2 }
    ],
    proposals: [{ id: 'p-1', agent: 'Scarpa Agent', summary: 'Extend partition to south wall', affected_ids: ['p-2', 'w-12'], register_delta: 'DERIVED +3', state: proposalState, created_seq: 3 }],
    register: { facts: ['a'], derived: ['b'], estimates: [], proposed: ['c'], not_claimed: ['d'] },
    errors: { error: 0, warn: 1, info: 0 },
    camera: { sensing: false, calibration: 'known', device: 'phone-back', last_frame_ms: Date.now() - 500 },
    tts: { speaking: status === 'speaking', seq: 0 }
  });

  const p1 = await publish(stateBase(1, 'proposing', 'pending'));
  check('publish state seq 1 via HTTP', p1.status === 200 && p1.json.ok === true, JSON.stringify(p1.json));

  await send('Page.enable');
  await send('Runtime.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await send('Page.navigate', { url: `${base}/join?token=${TOKEN}&device=e2e-phone` });
  await sleep(1300);

  check('page shows Live connection', await evaluate(`document.getElementById('connText').textContent`) === 'Live');
  check('header shows plan name', (await evaluate(`document.getElementById('planLine').textContent`)).includes('Hana House'));
  check('status banner is Proposing (state published before join)', await evaluate(`document.getElementById('sbLabel').textContent`) === 'Proposing');
  check('transcript rendered 2 turns', await evaluate(`document.querySelectorAll('#transcript .turn').length`) === 2);
  check('review tab badge shows 1', await evaluate(`document.getElementById('tabReviewBadge').textContent`) === '1');

  await evaluate(`document.getElementById('tab-review').click()`);
  await sleep(150);
  check('one pending proposal card', await evaluate(`document.querySelectorAll('#proposalList .proposal').length`) === 1);
  check('register chip has 5 cells', await evaluate(`document.querySelectorAll('#registerChip .reg-cell').length`) === 5);
  await evaluate(`document.querySelector('#proposalList .btn.accept').click()`);
  await sleep(400);
  const note = await evaluate(`(document.querySelector('#proposalList .p-note')||{}).textContent||''`);
  check('card shows sent-to-desktop note after ack', note.includes('Sent to the desktop'), note);
  let ev = await events(0);
  check('accept intent queued once', ev.length === 1 && ev[0].type === 'proposal_accept' && ev[0].id === 'p-1' && ev[0].device === 'e2e-phone', JSON.stringify(ev));

  const p2 = await publish(stateBase(2, 'speaking', 'accepted'));
  check('publish state seq 2', p2.status === 200, JSON.stringify(p2.json));
  await sleep(500);
  check('pending list empty after accepted state', (await evaluate(`document.getElementById('pendingCount').textContent`)).startsWith('0'));
  check('history shows accepted row', await evaluate(`document.querySelectorAll('#historyList .history-row').length`) === 1);
  check('status banner is Speaking', await evaluate(`document.getElementById('sbLabel').textContent`) === 'Speaking');

  const pcm = Buffer.alloc(3200);
  const say = await (await fetch(base + '/api/interface/say', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ audio_base64: pcm.toString('base64'), codec: 'pcm16', sample_rate: 16000 }) })).json();
  check('say PCM16 accepted for 1 phone', say.ok === true && say.phones === 1 && say.queued === 1, JSON.stringify(say));
  await sleep(350);
  check('no Opus notice for PCM16 chunk', await evaluate(`document.getElementById('ttsNotice').classList.contains('hidden')`));
  await fetch(base + '/api/interface/say?codec=opus&sample_rate=48000', { method: 'POST', body: Buffer.from([0x4f, 0x70, 0x75, 0x73, 1, 2, 3, 4]) });
  await sleep(350);
  const opusNotice = await evaluate(`document.getElementById('ttsNotice').classList.contains('hidden') ? '' : document.getElementById('ttsNoticeText').textContent`);
  check('Opus TTS shows honest unsupported notice', opusNotice.includes('Opus TTS chunk') && opusNotice.includes('PCM16'), opusNotice);
  await fetch(base + '/api/interface/say', { method: 'DELETE' });
  await sleep(250);

  await evaluate(`document.getElementById('tab-camera').click()`);
  await sleep(150);
  check('camera calibration badge known', (await evaluate(`document.getElementById('camCalWord').textContent`)) === 'Calibration known');
  check('camera desktop sensing shows Not sensing', (await evaluate(`document.getElementById('dsSensing').textContent`)).includes('Not sensing'));
  check('camera device from state', (await evaluate(`document.getElementById('dsDevice').textContent`)).includes('phone-back'));

  await evaluate(`document.getElementById('tab-talk').click()`);
  await sleep(150);
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(1100);
  const voiceState = JSON.parse(await evaluate(`JSON.stringify({pressed: document.getElementById('ptt').getAttribute('aria-pressed'), label: document.getElementById('pttLabel').textContent, banner: document.getElementById('sbLabel').textContent})`));
  check('PTT active state while listening', voiceState.pressed === 'true' && voiceState.banner === 'Listening', JSON.stringify(voiceState));
  ev = await events(0);
  check('voice_start queued', ev.some(e => e.type === 'voice_start'), JSON.stringify(ev.map(e => e.type)));
  const ist = await (await fetch(base + '/api/interface/status')).json();
  check('push-to-talk audio chunks reached relay', ist.connected_phones === 1 && ist.phones[0].audio_chunks > 0 && ist.phones[0].audio_bytes > 0, JSON.stringify(ist.phones[0]));
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(500);
  ev = await events(0);
  check('voice_stop queued', ev.some(e => e.type === 'voice_stop'), JSON.stringify(ev.map(e => e.type)));
  check('PTT returns to idle label', (await evaluate(`document.getElementById('pttLabel').textContent`)) === 'Hold to talk');
  check('no uncaught page exceptions', pageErrors.length === 0, pageErrors.join(' | '));
  ws.close();
} catch (e) {
  console.error('E2E ERROR', e);
  results.push({ name: 'script', ok: false });
} finally {
  chrome.kill();
  server.kill();
  await sleep(200);
  try { rmSync(profile, { recursive: true, force: true }); } catch (e) {}
}
const failed = results.filter(r => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} checks passed`);
process.exit(failed.length ? 1 : 0);
