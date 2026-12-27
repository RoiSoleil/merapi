const T = window.TIMELINE;
const $ = (id) => document.getElementById(id);
const $$ = (sel) => Array.from(document.querySelectorAll(sel));
const clamp = (x, a = 0, b = 1) => Math.max(a, Math.min(b, x));
const lerp = (a, b, p) => a + (b - a) * p;
const seg = (t, a, b) => clamp((t - a) / (b - a));
const easeOut = (x) => 1 - Math.pow(1 - clamp(x), 3);
const easeInOut = (x) => { x = clamp(x); return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2; };
const easeIn = (x) => Math.pow(clamp(x), 3);
const pop = (t, a, d = 0.45) => easeOut(seg(t, a, a + d));
const fadeEdge = (t, a, b, fi = 0.35, fo = 0.35) => Math.min(easeOut(seg(t, a, a + fi)), 1 - easeOut(seg(t, b - fo, b)));
const setT = (el, x = 0, y = 0, s = 1, r = 0) => {
  el.style.transform = `translate(${x}px, ${y}px) scale(${s}) rotate(${r}deg)`;
};
const setO = (el, o) => { el.style.opacity = clamp(o).toFixed(4); };
const S = {};
T.segments.forEach((s) => { S[s.id] = s; });
const at = (id, dt) => S[id].start + dt;

const SC = {
  intro: [0, at('s2', -1.084)],
  easy: [at('s2', -1.084), at('s5', -0.814)],
  speed: [at('s5', -0.814), at('s6', -1.036)],
  compat: [at('s6', -1.036), at('s9', -0.848)],
  tested: [at('s9', -0.848), at('s11', -0.878)],
  outro: [at('s11', -0.878), T.total],
};

// deterministic embers
const emberSvg = $('embers');
const embers = [];
let es = 1234567;
const rnd = () => { es = (es * 1664525 + 1013904223) % 4294967296; return es / 4294967296; };
for (let i = 0; i < 34; i++) {
  const c = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
  const x = rnd() * 1920, y = rnd() * 1080, r = 1.2 + rnd() * 2.4;
  const speed = 14 + rnd() * 34, phase = rnd() * 20, drift = (rnd() - 0.5) * 32;
  const op = 0.16 + rnd() * 0.38;
  c.setAttribute('fill', rnd() > 0.45 ? '#FF5A1F' : '#FFB347');
  emberSvg.appendChild(c);
  embers.push({ el: c, x, y, r, speed, phase, drift, op });
}

const CODE = [
  '<span class="tok-k">sealed interface</span> <span class="tok-t">Expr</span> <span class="tok-k">permits</span> <span class="tok-t">Num</span>, <span class="tok-t">Add</span> {',
  '    <span class="tok-k">static int</span> <span class="tok-f">eval</span>(<span class="tok-t">Expr</span> expr) {',
  '        <span class="tok-k">return switch</span> (expr) {',
  '            <span class="tok-k">case</span> <span class="tok-t">Num</span>(<span class="tok-k">var</span> value) -&gt; value;',
  '            <span class="tok-k">case</span> <span class="tok-t">Add</span>(<span class="tok-k">var</span> left, <span class="tok-k">var</span> right) -&gt; <span class="tok-f">eval</span>(left) + <span class="tok-f">eval</span>(right);',
  '        };',
  '    }',
  '}',
  '<span class="tok-k">record</span> <span class="tok-t">Num</span>(<span class="tok-k">int</span> value) <span class="tok-k">implements</span> <span class="tok-t">Expr</span> {}',
  '<span class="tok-k">record</span> <span class="tok-t">Add</span>(<span class="tok-t">Expr</span> left, <span class="tok-t">Expr</span> right) <span class="tok-k">implements</span> <span class="tok-t">Expr</span> {}',
];
const codeBody = $('code-body');
const codeLines = CODE.map((html) => {
  const d = document.createElement('div');
  d.className = 'code-line';
  d.innerHTML = html || ' ';
  codeBody.appendChild(d);
  return d;
});

const chips = $$('.feature-chip');
const chipTimes = { modules: 0.0, generics: 0.42, lambdas: 0.84, records: 1.26, sealed: 1.68, switch: 2.10 };

const wmLettersIntro = $$('#intro-word .wm-l');
const wmLettersOutro = $$('#outro-word .wm-l');

const terminalCmd = 'merapi -d out $(find src -name \'*.java\')';
const termCmdEl = $('term-cmd');
const termOut = $$('.term-out');

const laneSparks = [];
for (let i = 0; i < 20; i++) {
  const s = document.createElement('div');
  s.style.position = 'absolute';
  s.style.width = (2 + (i % 4)) + 'px';
  s.style.height = (10 + (i % 3) * 5) + 'px';
  s.style.borderRadius = '99px';
  s.style.background = i % 3 === 0 ? '#FFE7B0' : (i % 3 === 1 ? '#FFB347' : '#FF5A1F');
  s.style.opacity = '0';
  laneSparks.push(s);
  $('lane-sparks').appendChild(s);
}

function renderFrame(t) {
  t = clamp(t, 0, T.total);

  // ---------- background embers ----------
  for (const p of embers) {
    const cycle = 1080 + 160;
    const yy = 1080 - ((t * p.speed + p.phase * 40) % cycle);
    const xx = p.x + Math.sin(t * 0.5 + p.phase) * p.drift;
    const edges = Math.min(1, yy / 140, (1080 - yy) / 80);
    p.el.setAttribute('cx', xx.toFixed(1));
    p.el.setAttribute('cy', yy.toFixed(1));
    p.el.setAttribute('r', (p.r * (0.8 + 0.2 * Math.sin(t * 1.2 + p.phase))).toFixed(2));
    p.el.setAttribute('opacity', (p.op * clamp(edges)).toFixed(3));
  }

  // ---------- scene visibility ----------
  const sceneEls = {
    intro: $('sc-intro'), easy: $('sc-easy'), speed: $('sc-speed'),
    compat: $('sc-compat'), tested: $('sc-tested'), outro: $('sc-outro'),
  };
  for (const key of Object.keys(SC)) {
    const [a, b] = SC[key];
    const vis = fadeEdge(t, a, b, 0.32, 0.32);
    setO(sceneEls[key], vis);
    sceneEls[key].style.visibility = vis > 0.001 ? 'visible' : 'hidden';
  }

  // ---------- header ----------
  const hdrO = Math.min(easeOut(seg(t, at('s2', -1.184), at('s2', -0.684))), 1 - easeOut(seg(t, at('s11', -1.078), at('s11', -0.678))));
  setO($('header'), hdrO);
  const label = t < at('s5', -0.814) ? '02 / DROP-IN' : t < at('s6', -1.036) ? '03 / SPEED' : t < at('s9', -0.848) ? '04 / COMPATIBILITY' : '05 / TESTED AGAINST JAVAC';
  $('header-label').textContent = label;

  // ---------- captions ----------
  let active = null;
  for (const s of T.segments) {
    if (t >= s.start - 0.08 && t <= s.end + 0.16) { active = s; break; }
  }
  const capEl = $('caption');
  if (active) {
    if (capEl.dataset.id !== active.id) { capEl.textContent = active.caption; capEl.dataset.id = active.id; }
    const a = active.start - 0.08, b = active.end + 0.16;
    let o = Math.min(easeOut(seg(t, a, a + 0.15)), 1 - easeOut(seg(t, b - 0.15, b)));
    setO(capEl, o);
  } else {
    setO(capEl, 0);
  }
  $('progress-fill').style.width = ((t / T.total) * 100).toFixed(3) + '%';

  // ================= INTRO =================
  {
    const t0 = SC.intro[0];
    const pReveal = easeInOut(seg(t, 0.18, 1.25));
    const rectY = 432 - pReveal * 432;
    $('intro-clip-rect').setAttribute('y', rectY.toFixed(1));
    $('intro-clip-rect').setAttribute('height', (pReveal * 512).toFixed(1));
    const logoIn = easeOut(seg(t, 0.1, 1.25));
    const pulse = t > 1.2 ? 1 + 0.012 * Math.sin((t - 1.2) * 2.8) * Math.exp(-(t - 1.2) * 0.25) : 1;
    const introLogo = $('intro-logo');
    setT(introLogo, 0, lerp(34, 0, logoIn), lerp(0.92, 1, logoIn) * pulse);
    setO(introLogo, logoIn);
    const glowPulse = 0.55 + 0.25 * Math.sin(t * 1.7) + 0.2 * easeOut(seg(t, 1.2, 2.6));
    setO($('intro-glow'), seg(t, 0.5, 1.6) * glowPulse);
    const flow = $('intro-flow');
    flow.style.filter = `brightness(${(1.0 + 0.14 * Math.sin(t * 2.2)).toFixed(3)})`;

    wmLettersIntro.forEach((el, i) => {
      const p = pop(t, 1.75 + i * 0.075, 0.5);
      setO(el, p);
      setT(el, 0, (1 - p) * 34, 1);
    });
    const tagP = pop(t, 3.0, 0.6);
    setO($('intro-tagline'), tagP);
    setT($('intro-tagline'), 0, (1 - tagP) * 16, 1);
    const subP = pop(t, 3.85, 0.6);
    setO($('intro-sub'), subP);
    setT($('intro-sub'), 0, (1 - subP) * 16, 1);
  }

  // ================= EASY =================
  {
    const enter = easeOut(seg(t, at('s2', -0.984), at('s2', -0.534)));
    setO($('easy-title'), enter);
    setT($('easy-title'), 0, (1 - enter) * 26, 1);
    const esub = easeOut(seg(t, at('s2', -0.834), at('s2', -0.384)));
    setO($('easy-sub'), esub);
    setT($('easy-sub'), 0, (1 - esub) * 22, 1);

    const termIn = easeOut(seg(t, at('s2', -0.734), at('s2', -0.234)));
    setO($('easy-terminal'), termIn);
    setT($('easy-terminal'), 0, (1 - termIn) * 36, 1);

    const typeStart = at('s2', -0.534), typeEnd = at('s2', 1.466);
    const tp = seg(t, typeStart, typeEnd);
    const nChars = Math.floor(tp * terminalCmd.length);
    termCmdEl.textContent = terminalCmd.slice(0, nChars);
    const caretEl = $('term-caret');
    const typing = t >= typeStart && t <= typeEnd;
    const blink = Math.floor(t * 2.2) % 2 === 0;
    const outStart = at('s2', 1.6);
    setO(caretEl, typing ? 1 : (t > typeEnd && t < outStart ? (blink ? 0.95 : 0.15) : 0));
    termOut.forEach((el, i) => {
      const p = pop(t, outStart + i * 0.42, 0.35);
      setO(el, p);
      setT(el, (1 - p) * 14, 0, 1);
    });

    const checkTimes = [at('s3', -0.026), at('s3', 1.054), at('s3', 2.304)];
    ['check1', 'check2', 'check3'].forEach((id, i) => {
      const p = pop(t, checkTimes[i], 0.45);
      setO($(id), p);
      setT($(id), (1 - p) * 28, 0, 1);
    });

    const aliasP = pop(t, at('s4', -0.018), 0.42);
    setO($('int-alias'), aliasP);
    setT($('int-alias'), 0, (1 - aliasP) * 24, 1);
    const mavenP = pop(t, at('s4', 0.632), 0.42);
    setO($('int-maven'), mavenP);
    setT($('int-maven'), 0, (1 - mavenP) * 24, 1);
    const gradleP = pop(t, at('s4', 1.282), 0.42);
    setO($('int-gradle'), gradleP);
    setT($('int-gradle'), 0, (1 - gradleP) * 24, 1);
    const tryP = pop(t, at('s4', 2.532), 0.45);
    setO($('try-chip'), tryP);
    setT($('try-chip'), (1 - tryP) * -14, 0, 1);
  }

  // ================= SPEED =================
  {
    const tin = easeOut(seg(t, at('s5', -0.734), at('s5', -0.364)));
    setO($('speed-title'), tin);
    setT($('speed-title'), 0, (1 - tin) * 24, 1);

    const laneIn1 = easeOut(seg(t, at('s5', -0.614), at('s5', -0.214)));
    setO($('lane-javac'), laneIn1);
    setT($('lane-javac'), (1 - laneIn1) * -28, 0, 1);
    const laneIn2 = easeOut(seg(t, at('s5', -0.494), at('s5', -0.094)));
    setO($('lane-merapi'), laneIn2);
    setT($('lane-merapi'), (1 - laneIn2) * -34, 0, 1);

    const raceStart = at('s5', -0.064);
    const raceTime = 3.2;
    const merapiShare = 0.2323;
    const pj = seg(t, raceStart, raceStart + raceTime);
    const pm = seg(t, raceStart, raceStart + raceTime * merapiShare);
    $('fill-javac').style.width = (pj * 100).toFixed(2) + '%';
    $('fill-merapi').style.width = (pm * merapiShare * 100).toFixed(2) + '%';
    setO($('speed-axis'), laneIn1);
    setO($('value-merapi'), pop(t, raceStart + raceTime * merapiShare, 0.35));
    setO($('value-javac'), pop(t, raceStart + raceTime, 0.35));
    laneSparks.forEach((s, i) => {
      const age = ((t - raceStart) * (1.5 + (i % 5) * 0.15) + i * 0.13) % 1;
      const head = 1300 * merapiShare * pm;
      if (t < raceStart || pm <= 0.01 || pm >= 0.995) { s.style.opacity = '0'; return; }
      const x = Math.max(0, head - 20 - age * 120);
      const y = 14 + ((i * 37) % 32);
      s.style.left = x.toFixed(1) + 'px';
      s.style.top = y + 'px';
      s.style.opacity = (0.75 * (1 - age) * Math.min(1, pm * 4)).toFixed(3);
    });

    const statP = pop(t, at('s5', 2.036), 0.55);
    setO($('speed-stat'), statP);
    setT($('speed-stat'), 0, (1 - statP) * 40, lerp(0.86, 1, statP));
    const subP = pop(t, at('s5', 4.2), 0.5);
    setO($('speed-sub'), subP);
    setT($('speed-sub'), 0, (1 - subP) * 18, 1);
    const noteP = pop(t, at('s5', 5.1), 0.5);
    setO($('speed-note'), noteP);
    setT($('speed-note'), 0, (1 - noteP) * 14, 1);
  }

  // ================= COMPATIBILITY =================
  {
    const tin = easeOut(seg(t, at('s6', -0.936), at('s6', -0.586)));
    setO($('compat-title'), tin);
    setT($('compat-title'), 0, (1 - tin) * 24, 1);
    const subin = easeOut(seg(t, at('s6', -0.816), at('s6', -0.456)));
    setO($('compat-sub'), subin);
    setT($('compat-sub'), 0, (1 - subin) * 18, 1);

    const p1vis = Math.min(easeOut(seg(t, at('s6', -0.786), at('s6', -0.386))), 1 - easeOut(seg(t, at('s7', -0.25), at('s7', 0.02))));
    const codeIn = easeOut(seg(t, at('s6', -0.756), at('s6', -0.336)));
    setO($('code-panel'), p1vis * codeIn);
    setT($('code-panel'), 0, (1 - codeIn) * 30, 1);
    codeLines.forEach((line, i) => {
      const p = pop(t, at('s6', -0.436) + i * 0.43, 0.38);
      line.style.opacity = p.toFixed(4);
      line.style.transform = `translateX(${((1 - p) * 18).toFixed(1)}px)`;
    });
    const featIn = easeOut(seg(t, at('s6', -0.616), at('s6', -0.216)));
    setO($('feature-panel'), p1vis * featIn);
    setT($('feature-panel'), 0, (1 - featIn) * 30, 1);
    const javaP = pop(t, at('s6', -0.486), 0.55);
    setO($('java-big'), javaP);
    setT($('java-big'), 0, (1 - javaP) * 18, 1);
    const chipBase = at('s6', 1.514);
    chips.forEach((c) => {
      const k = c.dataset.k;
      const p = pop(t, chipBase + chipTimes[k], 0.42);
      setO(c, p);
      setT(c, 0, (1 - p) * 20, 1);
    });
    const p2in = easeOut(seg(t, at('s7', -0.11), at('s7', 0.29)));
    const p2vis = Math.min(p2in, 1 - easeOut(seg(t, at('s9', -1.398), at('s9', -1.098))));
    setO($('pipeline-panel'), p2vis);
    setT($('pipeline-panel'), 0, (1 - p2in) * 30, 1);
    const srcP = pop(t, at('s7', 0.22), 0.42);
    setO($('pipe-src'), srcP); setT($('pipe-src'), 0, (1 - srcP) * 16, 1);
    const c1P = pop(t, at('s7', 0.62), 0.32);
    setO($('pipe-conn1'), c1P); $('pipe-conn1').style.transform = `translateX(-50%) scaleY(${c1P})`;
    const procP = pop(t, at('s7', 0.87), 0.45);
    setO($('pipe-proc'), procP); setT($('pipe-proc'), 0, (1 - procP) * 16, 1);
    const c2P = pop(t, at('s7', 5.6), 0.32);
    setO($('pipe-conn2'), c2P); $('pipe-conn2').style.transform = `translateX(-50%) scaleY(${c2P})`;
    const merP = pop(t, at('s7', 5.95), 0.45);
    setO($('pipe-mer'), merP); setT($('pipe-mer'), 0, (1 - merP) * 16, 1);
    const c3P = pop(t, at('s7', 6.9), 0.32);
    setO($('pipe-conn3'), c3P); $('pipe-conn3').style.transform = `translateX(-50%) scaleY(${c3P})`;
    const outP = pop(t, at('s7', 7.2), 0.45);
    setO($('pipe-out'), outP); setT($('pipe-out'), 0, (1 - outP) * 14, 1);
    [['pipe-conn1', at('s7', 1.0), 0], ['pipe-conn2', at('s7', 5.95), 0.4], ['pipe-conn3', at('s7', 7.2), 0.8]].forEach(([id, a, off]) => {
      const dot = $(id).querySelector('.pipe-dot');
      const cyc = ((t - a + off) % 1.2 + 1.2) % 1.2 / 1.2;
      dot.style.top = (2 + cyc * 30).toFixed(1) + 'px';
      dot.style.opacity = t > a ? (0.25 + 0.75 * Math.sin(Math.PI * cyc)).toFixed(2) : '0';
    });

    const procIn = easeOut(seg(t, at('s7', 0.02), at('s7', 0.42)));
    const procVis = Math.min(procIn, 1 - easeOut(seg(t, at('s8', -0.362), at('s8', -0.092))));
    setO($('proc-side'), procVis);
    setT($('proc-side'), 0, (1 - procIn) * 28, 1);
    $$('.proc-pill').forEach((el, i) => {
      const p = pop(t, at('s7', i < 4 ? 0.6 + i * 0.3 : 3.1 + (i - 4) * 0.4), 0.4);
      setO(el, p);
      setT(el, 0, (1 - p) * 18, 1);
    });

    const intIn = easeOut(seg(t, at('s8', -0.192), at('s8', 0.188)));
    const intVis = Math.min(intIn, 1 - easeOut(seg(t, at('s9', -1.398), at('s9', -1.098))));
    setO($('int-side'), intVis);
    setT($('int-side'), 0, (1 - intIn) * 26, 1);
    const tileTimes = [at('s8', 0.038), at('s8', 0.738), at('s8', 1.538)];
    ['tile-maven', 'tile-gradle', 'tile-api'].forEach((id, i) => {
      const p = pop(t, tileTimes[i], 0.42);
      setO($(id), p);
      setT($(id), 0, (1 - p) * 26, 1);
    });
  }

  // ================= TESTED =================
  {
    const tin = easeOut(seg(t, at('s9', -0.728), at('s9', -0.348)));
    setO($('tested-title'), tin);
    setT($('tested-title'), 0, (1 - tin) * 24, 1);
    const subin = easeOut(seg(t, at('s9', -0.598), at('s9', -0.228)));
    setO($('tested-sub'), subin);
    setT($('tested-sub'), 0, (1 - subin) * 18, 1);

    const leftIn = easeOut(seg(t, at('s9', -0.548), at('s9', -0.148)));
    setO($('tested-left'), leftIn);
    setT($('tested-left'), 0, (1 - leftIn) * 30, 1);
    $$('.jdk-tile').forEach((el, i) => {
      const p = pop(t, at('s9', [2.75, 3.48, 4.25, 5.01, 5.76][i]), 0.42);
      setO(el, p);
      setT(el, 0, (1 - p) * 22, 1);
    });
    const jtregP = pop(t, at('s9', 6.9), 0.45), jdtP = pop(t, at('s9', 7.5), 0.45);
    setO($('suite-jtreg'), jtregP); setT($('suite-jtreg'), 0, (1 - jtregP) * 20, 1);
    setO($('suite-jdt'), jdtP); setT($('suite-jdt'), 0, (1 - jdtP) * 20, 1);
    const oracleP = pop(t, at('s9', 8.2), 0.45);
    setO($('oracle-row'), oracleP);
    setT($('oracle-row'), 0, (1 - oracleP) * 16, 1);
    const footP = pop(t, at('s9', 8.9), 0.5);
    document.querySelector('.tested-foot').style.opacity = footP.toFixed(3);

    const rightIn = easeOut(seg(t, at('s9', -0.398), at('s9', 0.002)));
    setO($('tested-right'), rightIn);
    setT($('tested-right'), 0, (1 - rightIn) * 30, 1);

    const countStart = at('s10', 0.018), countEnd = at('s10', 2.1);
    const cp = easeInOut(seg(t, countStart, countEnd));
    const val = Math.round(999 * cp);
    $('ring-val').textContent = String(val);
    const circ = 2 * Math.PI * 146;
    $('ring-arc').style.strokeDashoffset = (circ * (1 - cp)).toFixed(2);
    $('ring-arc').style.strokeDasharray = circ.toFixed(2);
    const numP = pop(t, at('s10', -0.012), 0.4);
    setO($('ring-num'), numP);
    $('ring-num').style.transform = `translate(-50%, -50%) scale(${lerp(0.85, 1, numP)}) translateY(${(1 - numP) * 22}px)`;

    const labP = pop(t, at('s10', 0.388), 0.55);
    setO($('ring-label'), labP);
    setT($('ring-label'), 0, (1 - labP) * 16, 1);
    const meterP = pop(t, at('s10', 0.588), 0.45);
    setO($('ring-meter'), meterP);
    $('ring-meter-fill').style.width = (100 * cp).toFixed(2) + '%';
    const scaleP = pop(t, at('s10', 0.688), 0.45);
    setO($('ring-scale'), scaleP);
    const prevP = pop(t, at('s10', 3.6), 0.55);
    setO($('preview-note'), prevP);
  }

  // ================= OUTRO =================
  {
    const logoIn = easeOut(seg(t, at('s11', -0.828), at('s11', -0.228)));
    const pulse = 1 + 0.015 * Math.sin((t - at('s11', -0.078)) * 3.0) * Math.exp(-(t - at('s11', -0.078)) * 0.18) * (t > at('s11', -0.078) ? 1 : 0);
    setO($('outro-logo'), logoIn);
    setT($('outro-logo'), 0, (1 - logoIn) * 30, lerp(0.88, 1, logoIn) * pulse);
    const glowO = easeOut(seg(t, at('s11', -0.578), at('s11', 0.422))) * (0.8 + 0.15 * Math.sin(t * 1.6));
    setO($('outro-glow'), glowO);

    const wordIn = easeOut(seg(t, at('s11', -0.528), at('s11', 0.022)));
    setO($('outro-word'), wordIn);
    setT($('outro-word'), 0, (1 - wordIn) * 24, 1);

    const pillP = pop(t, at('s11', 0.272), 0.5);
    setO($('outro-pill'), pillP);
    $('outro-pill').style.transform = `translateX(-50%) translateY(${(1 - pillP) * 16}px)`;

    const urlFull = 'github.com/RoiSoleil/merapi';
    const urlP = seg(t, at('s11', 1.972), at('s11', 3.272));
    const chars = Math.floor(urlP * urlFull.length);
    $('outro-url-text').textContent = urlFull.slice(0, chars);
    const urlO = pop(t, at('s11', 1.822), 0.4);
    setO($('outro-url'), urlO);
    $('outro-caret').style.opacity = (t >= at('s11', 1.972) && (Math.floor(t * 2.2) % 2 === 0 || t < at('s11', 3.322)) ? 0.95 : 0).toFixed(2);
    const tagP = pop(t, at('s11', 2.672), 0.55);
    setO($('outro-tag'), tagP);
    setT($('outro-tag'), 0, (1 - tagP) * 16, 1);
  }
}

window.renderFrame = renderFrame;
window.VIDEO = { total: T.total, fps: 30 };
const qp = new URLSearchParams(location.search);
renderFrame(qp.has('t') ? parseFloat(qp.get('t')) : 0);
