// Optional real-browser end-to-end check for the phone interface page (plain Node 22+,
// no npm packages; not part of `cargo test`). Launches a loopback `scarpa-relay` with
// --no-tls, drives the real WebSocket path in headless Chrome/Edge through the DevTools
// protocol with fake media devices, and checks:
//   state snapshot delivery (including before join), tab rendering, Review accept ->
//   queued intent, proposal acceptance state update, TTS PCM16/Opus handling, TTS stop
//   gate/epoch logic (late frames after tts_stop, stale tts_begin, state speaking=false),
//   Camera tab state, fake-camera Start sensing + SCF1 ingest, visibilitychange/pagehide
//   capture teardown, pageshow reconnect, prototype-key proposal ids, stale
//   proposal_update guard, push-to-talk voice_start/SCA1 audio/voice_stop, per-device
//   revoke while listening, and no uncaught page exceptions. The page is opened with
//   &debug=1, which exposes a test-only window.__scarpaDebug hook.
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
let serverErr = '';
server.stderr.on('data', chunk => { serverErr += chunk.toString(); });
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
  await send('Page.navigate', { url: `${base}/join?token=${TOKEN}&device=e2e-phone&debug=1` });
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

  // --- TTS stop gate logic through the real page handlers (?debug=1) ---
  const ttsState = async () => JSON.parse(await evaluate(`JSON.stringify(window.__scarpaDebug.ttsState())`));
  const captureState = async () => JSON.parse(await evaluate(`JSON.stringify(window.__scarpaDebug.captureState())`));
  const pushFakeScv1 = async (seq) => evaluate(`(function(){ var b=new ArrayBuffer(25+320); var u=new Uint8Array(b); var dv=new DataView(b); u[0]=0x53;u[1]=0x43;u[2]=0x56;u[3]=0x31; dv.setUint32(4,${seq},true); dv.setBigUint64(8,1n,true); u[16]=0; dv.setUint32(17,16000,true); dv.setUint32(21,320,true); window.__scarpaDebug.handleServerBinary(b); })()`);
  const sendJson = async (obj) => evaluate(`window.__scarpaDebug.handleServerText(${JSON.stringify(obj)})`);
  let ts = await ttsState();
  check('tts_stop closed the playback gate after DELETE', ts.gateOpen === false && ts.activeEpoch === 0 && ts.closedEpoch >= 1 && ts.queued === 0, JSON.stringify(ts));
  const lateBefore = ts.lateIgnored;
  await pushFakeScv1(1);
  ts = await ttsState();
  check('late SCV1 after stop is discarded by the stop gate', ts.lateIgnored === lateBefore + 1 && ts.queued === 0 && ts.playing === false, JSON.stringify(ts));
  await sendJson({ type: 'tts_begin', epoch: 1 });
  ts = await ttsState();
  check('stale tts_begin epoch (<= closed epoch) is ignored', ts.gateOpen === false, JSON.stringify(ts));
  await sendJson({ type: 'tts_begin', epoch: 50 });
  ts = await ttsState();
  check('new tts_begin epoch opens the gate', ts.gateOpen === true && ts.activeEpoch === 50, JSON.stringify(ts));
  const acc0 = ts.accepted;
  await pushFakeScv1(2);
  ts = await ttsState();
  check('SCV1 accepted while gate is open', ts.accepted === acc0 + 1 && ts.gateOpen === true, JSON.stringify(ts));
  await sendJson({ type: 'tts_stop', epoch: 50, reason: 'interrupt' });
  ts = await ttsState();
  check('tts_stop immediately silences and discards queued audio', ts.gateOpen === false && ts.queued === 0 && ts.queuedBytes === 0 && ts.playing === false && ts.blocked === false && ts.closedEpoch >= 50, JSON.stringify(ts));
  const late2 = ts.lateIgnored;
  const acc1 = ts.accepted;
  await pushFakeScv1(3);
  ts = await ttsState();
  check('in-flight audio arriving after tts_stop never plays', ts.lateIgnored === late2 + 1 && ts.accepted === acc1 && ts.queued === 0 && ts.playing === false, JSON.stringify(ts));
  await sendJson({ type: 'tts_begin', epoch: 51 });
  const acc2 = (await ttsState()).accepted;
  await pushFakeScv1(4);
  ts = await ttsState();
  check('newer epoch after stop plays again', ts.gateOpen === true && ts.activeEpoch === 51 && ts.accepted === acc2 + 1, JSON.stringify(ts));
  await sendJson({ type: 'tts_stop', epoch: 51, reason: 'stopped' });

  await evaluate(`document.getElementById('tab-camera').click()`);
  await sleep(150);
  check('camera calibration badge known', (await evaluate(`document.getElementById('camCalWord').textContent`)) === 'Calibration known');
  check('camera desktop sensing shows Not sensing', (await evaluate(`document.getElementById('dsSensing').textContent`)).includes('Not sensing'));
  check('camera device from state', (await evaluate(`document.getElementById('dsDevice').textContent`)).includes('phone-back'));

  // Camera capture with Chrome's fake video+audio device: Start sensing streams real
  // SCF1 frames to the relay on a second device slot (role=camera).
  await evaluate(`document.getElementById('camStart').click()`);
  let camUp = null;
  for (let i = 0; i < 40; i++) {
    await sleep(150);
    const cs = await captureState();
    if (cs.camRunning && cs.camTracks > 0 && cs.camWs) { camUp = cs; break; }
  }
  check('camera Start sensing captures tracks and opens camera relay socket', !!camUp && camUp.camRunning && camUp.camTracks > 0, JSON.stringify(camUp || await captureState()));
  let camAccepted = 0;
  for (let i = 0; i < 30; i++) {
    const st = await (await fetch(base + '/api/status')).json();
    camAccepted = st.frames.total_accepted;
    if (camAccepted > 0) break;
    await sleep(150);
  }
  check('camera frames reach the relay', camAccepted > 0, 'accepted=' + camAccepted);

  // --- visibilitychange hidden tears down camera AND microphone capture ---
  await evaluate(`document.getElementById('tab-talk').click()`);
  await sleep(150);
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(700);
  let cs = await captureState();
  check('PTT active while camera is also capturing', cs.voiceActive === true && cs.voiceTracks > 0 && cs.camRunning === true, JSON.stringify(cs));
  check('phone page PTT streams PCM16 16 kHz (codec 0), not WebM/Opus', cs.voiceMode === 'pcm16 16 kHz' && cs.voiceProc === true && cs.voiceRecorder === false, JSON.stringify(cs));

  // Release PTT: voice_stop finalizes the utterance and the desktop audio API serves
  // codec 0 PCM16 16 kHz with base64 PCM for ASR.
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(500);
  const audioRes = await (await fetch(base + '/api/interface/audio?after=0')).json();
  const pttUtt = (audioRes.utterances || []).find(u => u.codec === 0 && u.device === 'e2e-phone');
  check('PTT voice_stop finalizes codec 0 PCM16 16 kHz utterance for the desktop',
    audioRes.schema === 'scarpa.phone.audio/1' && !!pttUtt && pttUtt.sample_rate === 16000 &&
    typeof pttUtt.pcm16_base64 === 'string' && pttUtt.pcm16_base64.length > 0 &&
    pttUtt.duration_ms >= 0 && audioRes.next_after >= pttUtt.id,
    JSON.stringify(audioRes).slice(0, 400));
  check('relay status reports the audio utterance queue', (await (await fetch(base + '/api/interface/status')).json()).audio.utterances >= 1);

  // Press PTT again for the hidden-page teardown check below.
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(450);
  // Open a speech epoch with a playable chunk so hidden-page TTS teardown is exercised.
  await sendJson({ type: 'tts_begin', epoch: 70 });
  const accHide = (await ttsState()).accepted;
  await pushFakeScv1(6);
  ts = await ttsState();
  check('tts gate open with queued audio before page hidden', ts.gateOpen === true && ts.activeEpoch === 70 && ts.accepted === accHide + 1, JSON.stringify(ts));
  await evaluate(`(function(){ Object.defineProperty(document, 'hidden', { configurable: true, get: function(){ return true; } }); document.dispatchEvent(new Event('visibilitychange')); })()`);
  await sleep(350);
  cs = await captureState();
  check('page hidden stops voice and camera tracks, recorders, processors and timers',
    cs.voiceActive === false && cs.voiceTracks === 0 && cs.voiceRecorder === false && cs.voiceAudioCtx === false && cs.voiceProc === false &&
    cs.camRunning === false && cs.camTracks === 0 && cs.camTimer === false && cs.camWs === false && cs.camRecorder === false && cs.camAudioCtx === false,
    JSON.stringify(cs));
  ts = await ttsState();
  check('page hidden stops TTS locally (gate closed, queued audio discarded)',
    ts.gateOpen === false && ts.queued === 0 && ts.queuedBytes === 0 && ts.playing === false && ts.blocked === false && ts.closedEpoch >= 70,
    JSON.stringify(ts));
  const lateHide = ts.lateIgnored;
  const accHide2 = ts.accepted;
  await pushFakeScv1(7);
  ts = await ttsState();
  check('late SCV1 after page hidden is ignored', ts.lateIgnored === lateHide + 1 && ts.accepted === accHide2 && ts.queued === 0 && ts.playing === false, JSON.stringify(ts));
  ev = await events(0);
  check('visibility hidden sends voice_stop best effort', ev.some(e => e.type === 'voice_stop'), JSON.stringify(ev.map(e => e.type)));
  await evaluate(`(function(){ delete document.hidden; document.dispatchEvent(new Event('visibilitychange')); })()`);
  await sleep(300);
  check('page stays Live after becoming visible again', await evaluate(`document.getElementById('connText').textContent`) === 'Live');

  // --- pagehide tears everything down; pageshow (bfcache) reconnects without leaks ---
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerId: 8, button: 0, pointerType: 'touch' })); })()`);
  await sleep(600);
  cs = await captureState();
  check('PTT active again before pagehide', cs.voiceActive === true && cs.voiceTracks > 0, JSON.stringify(cs));
  await evaluate(`window.dispatchEvent(new PageTransitionEvent('pagehide'))`);
  await sleep(350);
  cs = await captureState();
  ts = await ttsState();
  check('pagehide stops capture and closes the TTS gate', cs.voiceActive === false && cs.voiceTracks === 0 && cs.voiceRecorder === false && cs.camRunning === false && ts.gateOpen === false, JSON.stringify({ cs, ts }));
  await evaluate(`window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true }))`);
  for (let i = 0; i < 30; i++) { await sleep(150); if (await evaluate(`document.getElementById('connText').textContent`) === 'Live') break; }
  await sleep(350);
  cs = await captureState();
  check('pageshow reconnects with no leaked tracks', (await evaluate(`document.getElementById('connText').textContent`)) === 'Live' && cs.voiceTracks === 0 && cs.camTracks === 0, JSON.stringify(cs));
  check('state snapshot redelivered after reconnect', (await evaluate(`document.getElementById('planLine').textContent`)).includes('Hana House'));

  // --- prototype-key proposal ids and stale proposal_update ordering (debug hook) ---
  const protoState = {
    type: 'state', schema: 'scarpa.phone/1', seq: 500,
    plan: { name: 'Prototype plan', sheets: [], active_space: '' },
    agent: { id: 'a', name: 'Agent', status: 'proposing' },
    transcript: [],
    proposals: [
      { id: 'constructor', agent: 'Agent', summary: 'First prototype-key proposal', affected_ids: [], register_delta: '', state: 'pending', created_seq: 1 },
      { id: '__proto__', agent: 'Agent', summary: 'Second prototype-key proposal', affected_ids: [], register_delta: '', state: 'pending', created_seq: 2 }
    ],
    register: { facts: [], derived: [], estimates: [], proposed: [], not_claimed: [] },
    errors: { error: 0, warn: 0, info: 0 },
    camera: { sensing: false, calibration: 'unclaimed', device: '', last_frame_ms: null },
    tts: { speaking: false, seq: 0 }
  };
  await sendJson(protoState);
  await sleep(150);
  check('prototype-key state renders', (await evaluate(`document.getElementById('planLine').textContent`)).includes('Prototype plan'));
  await evaluate(`document.getElementById('tab-review').click()`);
  await sleep(150);
  const cards = await evaluate(`document.querySelectorAll('#proposalList .proposal').length`);
  const acceptDisabled = await evaluate(`Array.from(document.querySelectorAll('#proposalList .btn.accept')).map(function(b){ return b.disabled; })`);
  check('prototype-key proposal cards are not corrupted or pre-disabled', cards === 2 && acceptDisabled.every(d => d === false), JSON.stringify({ cards, acceptDisabled }));
  await evaluate(`document.querySelectorAll('#proposalList .btn.accept')[1].click()`);
  await sleep(400);
  const appState = JSON.parse(await evaluate(`JSON.stringify(window.__scarpaDebug.appState())`));
  check('accept on __proto__ id queues an intent and stores the ack in a Map', appState.ackKeys.includes('__proto__'), JSON.stringify(appState));
  ev = await events(0);
  check('__proto__ proposal_accept intent queued', ev.some(e => e.type === 'proposal_accept' && e.id === '__proto__'), JSON.stringify(ev.slice(-2)));
  await sendJson({ type: 'proposal_update', id: 'constructor', state: 'accepted', seq: 499 });
  await sleep(150);
  check('stale proposal_update (seq < stateSeq) is ignored', (await evaluate(`document.getElementById('pendingCount').textContent`)).startsWith('2'), await evaluate(`document.getElementById('pendingCount').textContent`));
  await sendJson({ type: 'proposal_update', id: 'constructor', state: 'accepted', seq: 500 });
  await sleep(200);
  check('proposal_update with matching seq applies', (await evaluate(`document.getElementById('pendingCount').textContent`)).startsWith('1') && (await evaluate(`document.querySelectorAll('#historyList .history-row').length`)) === 1);

  // --- state tts.speaking=false closes the gate even false -> false ---
  await sendJson({ type: 'tts_begin', epoch: 80 });
  const acc3 = (await ttsState()).accepted;
  await pushFakeScv1(8);
  ts = await ttsState();
  check('tts gate open and frame accepted before state false', ts.gateOpen === true && ts.accepted === acc3 + 1, JSON.stringify(ts));
  const stateFalse = JSON.parse(JSON.stringify(protoState));
  stateFalse.seq = 501;
  await sendJson(stateFalse);
  await sleep(150);
  ts = await ttsState();
  check('state tts.speaking=false closes the gate and clears queued audio', ts.gateOpen === false && ts.queued === 0 && ts.queuedBytes === 0 && ts.playing === false, JSON.stringify(ts));

  // --- push-to-talk active state + audio to relay, then revoke device while listening ---
  await evaluate(`document.getElementById('tab-talk').click()`);
  await sleep(150);
  await evaluate(`(function(){ var p = document.getElementById('ptt'); p.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, pointerId: 7, button: 0, pointerType: 'touch' })); })()`);
  await sleep(1100);
  const voiceState = JSON.parse(await evaluate(`JSON.stringify({pressed: document.getElementById('ptt').getAttribute('aria-pressed'), label: document.getElementById('pttLabel').textContent, banner: document.getElementById('sbLabel').textContent})`));
  check('PTT active state while listening', voiceState.pressed === 'true' && voiceState.banner === 'Listening', JSON.stringify(voiceState));
  ev = await events(0);
  check('voice_start queued', ev.some(e => e.type === 'voice_start'), JSON.stringify(ev.map(e => e.type)));
  const istBeforeRevoke = await (await fetch(base + '/api/interface/status')).json();
  const phone = istBeforeRevoke.phones.find(p => p.name === 'e2e-phone');
  check('push-to-talk audio chunks reached relay', !!phone && phone.audio_chunks > 0 && phone.audio_bytes > 0, JSON.stringify(istBeforeRevoke.phones));
  const revokeRes = await fetch(base + '/api/revoke', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ device_id: phone.device_id }) });
  const revokeJson = await revokeRes.json().catch(() => ({}));
  check('per-device revoke accepted', revokeRes.ok && revokeJson.disconnected === 1, JSON.stringify(revokeJson));
  await sleep(700);
  cs = await captureState();
  check('device revoke while listening stops microphone tracks and recorder', cs.voiceActive === false && cs.voiceTracks === 0 && cs.voiceRecorder === false && cs.voiceAudioCtx === false && cs.fatal === 'device_revoked', JSON.stringify(cs));
  check('revoked phone returns to the pairing view', !(await evaluate(`document.getElementById('pairView').classList.contains('hidden')`)));
  check('no uncaught page exceptions', pageErrors.length === 0, pageErrors.join(' | '));
  ws.close();
} catch (e) {
  console.error('E2E ERROR', e);
  if (serverErr) console.error('SERVER STDERR TAIL:', serverErr.slice(-1500));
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
