// pwf page: roadmap rows, done this week and blocked, to-dos, notes and decisions, then the view router.
// Data: pwf/pwf.json, baked into the page by `pwf build` (#pwf-data). Read-only: change it with pwf commands.
(() => {
  "use strict";

  const J = JSON.parse(document.getElementById("pwf-data").textContent);

  // ------------------------------------------------------------------ helpers
  const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  const today = () => iso(new Date());
  const dayNum = (s) => { const [y, m, d] = s.split("-").map(Number); return Date.UTC(y, m - 1, d) / 864e5; };
  const short = (s) => { const [, m, d] = s.split("-").map(Number); return `${MONTHS[m - 1]} ${d}`; };
  const clip = (s, n) => (s.length > n ? `${s.slice(0, n)}…` : s);
  const sections = () => Object.keys(J.sections);
  const secInfo = (k) => J.sections[k];
  const isOpen = (it) => it.kind === "todo" && !it.done_on;
  const isOverdue = (it) => isOpen(it) && it.due && it.due < today();
  const has = (it, sec) => it.sec.includes(sec);
  const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
  const isChase = (it) => isOpen(it) && Boolean(it.ask);
  const isDo = (it) => isOpen(it) && !it.ask;
  const nudgeDue = (it) => isChase(it) && Boolean(it.nudge) && it.nudge <= today();
  const fallbackPassed = (it) => isChase(it) && Boolean(it.fallback) && it.fallback < today();
  const needsAction = (it) => isOverdue(it) || nudgeDue(it) || fallbackPassed(it);
  const ago = (s) => { const n = dayNum(today()) - dayNum(s); return n <= 0 ? "today" : plural(n, "day"); };
  // Chases, next action first: fallback passed, then nudge due, then the oldest ask.
  const chaseRank = (it) => (fallbackPassed(it) ? 0 : nudgeDue(it) ? 1 : 2);
  const byChase = (a, b) => chaseRank(a) - chaseRank(b) || (a.asked || a.created || "9999").localeCompare(b.asked || b.created || "9999");
  // A chase in words: asked Oct 15 (47 days), NUDGE DUE Nov 30 or nudge Dec 2, fallback Dec 4: keep same-day.
  function chaseWords(it) {
    if (!it.ask || it.done_on) return [];
    const w = [];
    if (it.asked) w.push(`asked ${short(it.asked)} (${ago(it.asked)})`);
    if (it.nudge) w.push(`${nudgeDue(it) ? "NUDGE DUE" : "nudge"} ${short(it.nudge)}`);
    if (it.fallback) w.push(`${fallbackPassed(it) ? "FALLBACK PASSED" : "fallback"} ${short(it.fallback)}${it.default ? `: ${it.default}` : ""}`);
    return w;
  }
  // The open to-dos that hold up a roadmap step (`blocks`: "A:Sign-off").
  const heldBy = (k, phase) => J.items.filter((it) => isOpen(it) && (it.blocks || []).some((b) => {
    const i = b.indexOf(":");
    return i > 0 && b.slice(0, i).trim() === k && b.slice(i + 1).trim().toLowerCase() === phase.toLowerCase();
  }));

  // Roadmap date of an item: milestone date, done date, or due date; null = undated.
  function when(it) {
    if (it.kind === "milestone") return it.date;
    if (it.kind === "todo") return it.done_on || it.due || null;
    return null;
  }

  function openTodos(sec) {
    return J.items.filter((it) => isOpen(it) && (!sec || has(it, sec)))
      .sort((a, b) => (a.due || "9999").localeCompare(b.due || "9999"));
  }

  const keyLink = (k, cls) => `<a class="${cls}" href="#${esc(secInfo(k)?.anchor || "")}" title="${esc(secInfo(k)?.title || "")}">${esc(k)}</a>`;
  const tags = (it) => it.sec.filter((k) => secInfo(k)).map((k) => keyLink(k, "jtag")).join("");

  // "New since your last visit": the previous visit's date is kept in this browser only, per project.
  const SEEN_KEY = `pwf-last-visit:${J.project.name}`;
  let lastVisit = null;
  try { lastVisit = localStorage.getItem(SEEN_KEY); localStorage.setItem(SEEN_KEY, today()); } catch { /* storage blocked */ }
  const latestDate = (it) => [it.date, it.created, it.done_on].filter(Boolean).sort().pop() || "";
  const isNew = (it) => Boolean(lastVisit) && latestDate(it) > lastVisit;
  const newDot = (it) => (isNew(it) ? '<span class="new" title="New since your last visit" aria-label="New since your last visit"></span>' : "");

  // ------------------------------------------------------------------ roadmap: each workstream, then its phases
  // A phase with to-dos (open or done) is a bar coloured by its stage with its owner and to-dos written on it;
  // a phase with none is a milestone: a diamond on its last day. A workstream without phases gets one bar
  // from its first to its last dated item. The part of a bar after today is planned. Every #number links to its to-do.
  const STAGE_WORD = { built: "Built", progress: "In progress", idle: "Not started" };
  const shortDay = (n) => short(new Date(n * 864e5).toISOString().slice(0, 10));

  // A phase's bar as [first day, last day] (day numbers), or null for a phase not started and not dated.
  function phaseSpan(p, first, now) {
    if (p.stage === "idle" && !p.start && !p.end) return null;
    const a = p.start ? dayNum(p.start) : first ?? now;
    const b = p.end ? dayNum(p.end) : p.stage === "progress" ? Math.max(now, a) : a;
    return [Math.min(a, b), Math.max(a, b)];
  }

  function roadmapRows(now) {
    return sections().map((k) => {
      const s = secInfo(k);
      const dated = J.items.filter((it) => has(it, k) && when(it)).map((it) => dayNum(when(it)));
      const first = dated.length ? Math.min(...dated) : null;
      if (s.phases?.length) return { k, s, phases: s.phases.map((p) => ({ p, span: phaseSpan(p, first, now) })) };
      const last = dated.length ? Math.max(...dated) : null;
      return { k, s, span: first === null ? null : [first, openTodos(k).length ? Math.max(last, now) : last] };
    });
  }

  // The first bar's month (or today's) to the month after the last bar.
  function monthRange(days) {
    const ym = (n) => { const d = new Date(n * 864e5); return [d.getUTCFullYear(), d.getUTCMonth() + 1]; };
    const [y0, m0] = ym(Math.min(...days)), [y1, m1] = ym(Math.max(...days));
    const [ye, me] = m1 === 12 ? [y1 + 1, 1] : [y1, m1 + 1];
    const months = [];
    for (let y = y0, m = m0; y < ye || (y === ye && m <= me); m === 12 ? (y++, m = 1) : m++) months.push([y, m]);
    return months;
  }

  function renderTimeline() {
    const box = document.getElementById("timeline-figure");
    if (!box) return;
    if (!sections().length) { box.innerHTML = '<p class="jempty">No workstream yet.</p>'; return; }
    const now = dayNum(today());
    const rows = roadmapRows(now);
    const spans = rows.flatMap((r) => (r.phases ? r.phases.map((x) => x.span) : [r.span])).filter(Boolean);
    const months = monthRange(spans.flat().concat(now));
    const s0 = Date.UTC(months[0][0], months[0][1] - 1, 1) / 864e5;
    const [ly, lm] = months[months.length - 1];
    const s1 = Date.UTC(lm === 12 ? ly + 1 : ly, lm === 12 ? 0 : lm, 1) / 864e5;
    const frac = (d) => Math.max(0, Math.min(1, (d - s0) / (s1 - s0)));
    const monthDay = ([y, m]) => Date.UTC(y, m - 1, 1) / 864e5;

    const sub = document.getElementById("roadmap-sub");
    if (sub) {
      const y0 = months[0][0];
      sub.textContent = `${MONTHS[months[0][1] - 1]}${y0 === ly ? "" : ` ${y0}`} to ${MONTHS[lm - 1]} ${ly} · ${plural(sections().length, "workstream")}`;
    }

    const dates = ([a, b], approx, open) => (open ? `since ${shortDay(a)}`
      : a === b ? `${approx ? "about " : ""}${shortDay(b)}` : `${shortDay(a)} to ${approx ? "about " : ""}${shortDay(b)}`);
    // Solid up to and including today, planned (light, dashed) after; the last day is included.
    // `approx` fades the bar's end; skipped on bars too short to show a fade. `labH` is the label's HTML.
    const bar = (stage, [a, b], approx, labH, title) => {
      const end = b + 1, cut = Math.max(0, Math.min(100, ((now + 1 - a) / (end - a)) * 100));
      const left = frac(a) * 100, width = frac(end) * 100 - left;
      const fill = (cut > 0 ? `<i class="tl-done" style="width:${cut.toFixed(2)}%"></i>` : "")
        + (cut < 100 ? `<i class="tl-plan" style="left:${cut.toFixed(2)}%"></i>` : "");
      return `<div class="tl-bar ${esc(stage)}${approx && width >= 4 ? " approx" : ""}" style="left:${left.toFixed(2)}%;width:${width.toFixed(2)}%" data-cut="${cut.toFixed(2)}" title="${esc(title)}">`
        + `<span class="tl-fill">${fill}</span>${labH ? `<span class="tl-who">${labH}</span>` : ""}</div>`;
    };
    const track = (inner) => `<div class="tl-track">${inner}</div>`;
    const none = (html) => `<span class="tl-none">${html}</span>`;
    const name = (k, s) => `<a class="tl-name" href="#${esc(s.anchor)}"><span class="key">${esc(k)}</span>${esc(s.title)}`
      + `${s.owner ? `<span class="tl-owner">${esc(s.owner)}</span>` : ""}</a>`;
    // A line's label, on the right of its bar: the owner, then the to-dos it covers (Ziad · #3 #13), as text
    // (tooltips) or as HTML with each number a link to its to-do (done ones struck through).
    const byNum = new Map(J.items.filter((it) => it.kind === "todo" && it.num).map((it) => [it.num, it]));
    const sorted = (todos) => [...todos].sort((a, b) => a - b);
    const label = (who, todos) => [who, sorted(todos).map((n) => `#${n}`).join(" ")].filter(Boolean).join(" · ");
    const todoLink = (n) => {
      const it = byNum.get(n);
      return `<a class="tl-todo${it?.done_on ? " done" : ""}" href="#todo-${n}" title="${esc(it ? `#${n}${it.done_on ? ` (done ${short(it.done_on)})` : ""}: ${it.text}` : `#${n}`)}">#${n}</a>`;
    };
    const labelHtml = (who, todos) => [who ? esc(who) : "", sorted(todos).map(todoLink).join(" ")].filter(Boolean).join(" · ");
    // A milestone: a diamond on day `d`, hollow while planned or not started, its label on the right (left near the end).
    const diamond = (stage, d, text, title) => `<div class="tl-ms ${esc(stage)}${stage === "idle" || d > now ? " plan" : ""}${frac(d) > 0.82 ? " left" : ""}"`
      + ` style="left:${(frac(d + 0.5) * 100).toFixed(2)}%" title="${esc(title)}"><span class="tl-mslab">${esc(text)}</span></div>`;

    let anyDeps = false, anySlip = false;
    const groups = rows.map(({ k, s, phases, span }) => {
      if (!phases) {
        // A workstream without phases: its open to-dos.
        const nums = openTodos(k).map((it) => it.num).filter(Boolean);
        const lab = label(s.owner || "", nums), labH = labelHtml(s.owner || "", nums);
        const inner = span ? bar(s.stage, span, false, labH, `${s.title}${lab ? ` · ${lab}` : ""} · ${STAGE_WORD[s.stage] || s.stage} · ${dates(span, false, false)}`)
          : none([s.stage === "idle" ? "Not started" : "No dates yet", labH].filter(Boolean).join(" · "));
        return `<div class="tl-group"><div class="tl-row tl-single">${name(k, s)}${track(inner)}</div></div>`;
      }
      return `<div class="tl-group"><div class="tl-row">${name(k, s)}</div>` + phases.map(({ p, span: ps }) => {
        const todos = p.todos || [], word = STAGE_WORD[p.stage] || p.stage;
        const lab = label(p.who, todos), labH = labelHtml(p.who, todos);
        const open = !p.end && p.stage === "progress";
        let inner;
        if (!ps) inner = none(["Not started", labH].filter(Boolean).join(" · "));
        else if (!todos.length) {
          const day = open ? `since ${shortDay(ps[0])}` : `${p.approx ? "about " : ""}${shortDay(ps[1])}`;
          inner = diamond(p.stage, ps[1], [p.who, day].filter(Boolean).join(" · "), `${p.name}${p.who ? ` · ${p.who}` : ""} · ${word} · ${dates(ps, p.approx, open)}`);
        } else inner = bar(p.stage, ps, p.approx, labH, `${p.name} · ${lab} · ${word} · ${dates(ps, p.approx, open)}`);
        const held = heldBy(k, p.name);
        const risk = held.length ? `<span class="tl-risk" title="${esc(`Held up by ${held.map((it) => `${it.num ? `#${it.num}` : it.id}${it.ask ? ` (${it.ask})` : ""}, open ${ago(it.asked || it.created)}`).join("; ")}`)}" aria-label="Held up">!</span>` : "";
        // The steps this one comes after: an arrow to it, red when the earlier step is not built and is late
        // (its end day has passed) or ends after this one starts.
        // `KEY:Name` is a step of another workstream.
        const deps = (p.after || []).map((n) => {
          const m = /^([^:]+):(.*)$/.exec(n), ok = m && m[1].trim() !== k && secInfo(m[1].trim())?.phases;
          const q = ok ? ok.find((x) => x.name === m[2].trim()) : phases.find((x) => x.p.name === n)?.p;
          return q && { q, id: ok ? `${m[1].trim()}:${q.name}` : `${k}:${q.name}`, label: ok ? `${m[1].trim()} · ${q.name}` : q.name };
        }).filter(Boolean).map(({ q, id, label }) => ({
          from: id, label,
          slip: q.stage !== "built" && !!q.end && (dayNum(q.end) < now || (!!p.start && dayNum(q.end) > dayNum(p.start))),
        }));
        if (deps.length) anyDeps = true;
        if (deps.some((d) => d.slip)) anySlip = true;
        return `<div class="tl-row tl-ph" data-ph="${esc(`${k}:${p.name}`)}"${deps.length ? ` data-after="${esc(JSON.stringify(deps))}"` : ""}><span class="tl-phname" title="${esc(p.name)}">${risk}${esc(p.name)}</span>${track(inner)}</div>`;
      }).join("") + `</div>`;
    });

    // Milestones with an end date are windows when nothing may run (embargoes): a red band over every row,
    // labelled with the milestone's text up to its first colon.
    const windows = J.items.filter((it) => it.kind === "milestone" && it.until).map((it) => [dayNum(it.date), dayNum(it.until) + 1, it.text]);
    const bandAt = ([a, b]) => `left:calc(var(--name) + var(--gap) + (100% - var(--name) - var(--gap)) * ${frac(a).toFixed(4)});`
      + `width:calc((100% - var(--name) - var(--gap)) * ${(frac(b) - frac(a)).toFixed(4)})`;
    const head = `<div class="tl-head"><span>Workstream</span><div class="tl-months">`
      + months.map((ym) => `<span style="left:${(frac(monthDay(ym)) * 100).toFixed(2)}%">${MONTHS[ym[1] - 1]}</span>`).join("")
      + `<span class="today" style="left:${(frac(now) * 100).toFixed(2)}%">Today</span></div></div>`;
    const lines = windows.map((w) => `<i class="tl-band" style="${bandAt(w)}" title="${esc(w[2])}"><span>${esc(w[2].split(":")[0])}</span></i>`).join("")
      + months.slice(1).map((ym) => `<i class="tl-line" style="--at:${frac(monthDay(ym)).toFixed(4)}"></i>`).join("")
      + `<i class="tl-line today" style="--at:${frac(now).toFixed(4)}"></i>`;
    const anyHeld = rows.some((r) => r.phases?.some(({ p }) => heldBy(r.k, p.name).length));
    const anyMilestone = rows.some((r) => r.phases?.some(({ p, span: ps }) => ps && !(p.todos || []).length));
    const legend = `<div class="legend"><span><i class="lg built"></i>Built</span><span><i class="lg progress"></i>In progress</span>`
      + `<span><i class="lg idle"></i>Not started</span>`
      + (anyMilestone ? `<span><i class="lg ms"></i>Step with no to-do (milestone)</span>` : "")
      + (anyHeld ? `<span><i class="tl-risk">!</i>Held up by an open to-do</span>` : "")
      + (anyDeps ? `<span><b class="dep-lg">→</b>Starts after the step before</span>` : "")
      + (anySlip ? `<span><b class="dep-lg slip">→</b>The step before is late</span>` : "")
      + windows.map((w) => `<span><i class="lg band"></i>${esc(w[2])}</span>`).join("") + `</div>`;
    box.innerHTML = `<div class="tl">${head}<div class="tl-body">${lines}${groups.join("")}</div>${legend}</div>`;
    placeLabels();
    drawDeps();
  }

  // The label (owner, to-dos) goes on the done or the planned part of its bar when it fits there; else
  // just after the bar, or before it near the right edge; across both parts (with a halo) only when neither side has room.
  // Reset every label, measure them all, then place them: one layout pass instead of one per bar.
  function placeLabels() {
    const whos = [...document.querySelectorAll("#timeline-figure .tl-who")];
    if (!whos.length || !whos[0].parentElement.parentElement.clientWidth) return;  // the overview is hidden; placed when it shows (ResizeObserver below)
    whos.forEach((who) => { who.className = "tl-who"; who.style.cssText = ""; });
    const sizes = whos.map((who) => {
      const bar = who.parentElement;
      return { lw: who.offsetWidth + 12, bw: bar.offsetWidth, left: bar.offsetLeft, tw: bar.parentElement.clientWidth, cutPct: Number(bar.dataset.cut) };
    });
    whos.forEach((who, i) => {
      const { lw, bw, left, tw, cutPct } = sizes[i], cut = (bw * cutPct) / 100;
      const after = tw - left - bw - 6, before = left - 6;
      if (lw <= cut) who.classList.add("in");
      else if (lw <= bw - cut) { who.classList.add("in", "on-plan"); who.style.left = `${cut + 6}px`; }
      else if (lw - 6 <= after) who.classList.add("after");
      else if (lw - 6 <= before) who.classList.add("before");
      else if (lw <= bw) who.classList.add("in", "shade");  // dark text with a light halo reads on both parts
      else if (after >= before) { who.classList.add("after"); who.style.maxWidth = `${Math.max(0, after)}px`; }
      else { who.classList.add("before"); who.style.maxWidth = `${before}px`; }
    });
  }

  // Arrows from the end of a step to the start of the steps that come after it (`after`), over the rows once
  // they are laid out: out of the bar's right edge, into the next bar's left edge (a milestone: its middle).
  function drawDeps() {
    const body = document.querySelector("#timeline-figure .tl-body");
    if (!body) return;
    body.querySelector(".tl-deps")?.remove();
    const rows = [...body.querySelectorAll(".tl-ph[data-after]")];
    if (!rows.length || !body.clientWidth) return;  // the overview is hidden; drawn when it shows (ResizeObserver below)
    const box = body.getBoundingClientRect();
    const at = (row, right) => {
      const el = row.querySelector(".tl-bar, .tl-ms");
      if (!el) return null;
      const r = el.getBoundingClientRect(), y = r.top - box.top + r.height / 2;
      if (el.classList.contains("tl-ms")) return { x: r.left - box.left + r.width / 2 + (right ? 7 : -7), y };
      return { x: (right ? r.right : r.left) - box.left, y };
    };
    const arrows = rows.flatMap((row) => JSON.parse(row.dataset.after).map(({ from, label, slip }) => {
      const pred = [...body.querySelectorAll(".tl-ph")].find((r) => r.dataset.ph === from);
      const a = pred && at(pred, true), b = at(row, false);
      if (!a || !b) return "";
      // Room between the bars: out of the right edge, down, into the left edge. No room (the next step starts
      // where this one ends or earlier): out of the right edge, down to just above the next row, back left, then
      // into it, so each step it comes after keeps its own visible exit.
      const d = b.x - a.x >= 16 ? `M${a.x} ${a.y}H${a.x + 8}V${b.y}H${b.x}`
        : `M${a.x} ${a.y}H${a.x + 8}V${b.y - 15}H${b.x - 12}V${b.y}H${b.x}`;
      const title = slip ? `${label} is not built and is late, or ends after this step starts` : `Starts after ${label}`;
      return `<g class="${slip ? "slip" : ""}"><title>${esc(title)}</title><path class="l" d="${d}"/><path d="M${b.x} ${b.y}l-6 -4v8z"/></g>`;
    }));
    body.insertAdjacentHTML("beforeend", `<svg class="tl-deps" aria-hidden="true">${arrows.join("")}</svg>`);
  }

  // ------------------------------------------------------------------ menu counts
  function renderCounts() {
    document.querySelectorAll("[data-count]").forEach((el) => {
      const sec = el.dataset.count;  // empty: every open to-do across the project
      const open = openTodos(sec || null);
      const late = open.filter(needsAction).length;
      el.className = `cnt${late ? " late" : ""}`;
      el.textContent = open.length ? String(open.length) : "";
      el.title = open.length ? `${plural(open.length, "open to-do")}${late ? `, ${late} overdue or to nudge` : ""}` : "";
    });
  }

  // ------------------------------------------------------------------ to-dos and notes
  function todoLi(it, showSec) {
    const meta = [it.due && !it.done_on ? `due ${short(it.due)}` : "", it.done_on ? `done ${short(it.done_on)}` : "", ...chaseWords(it),
      (it.blocks || []).length && !it.done_on ? `holds up ${it.blocks.join(", ")}` : ""].filter(Boolean).join(" · ");
    return `<li data-item="${esc(it.id)}" class="${it.done_on ? "done" : ""}${needsAction(it) ? " overdue" : ""}">`
      + `<span class="jnum">${it.num ? `#${it.num}` : ""}</span>`
      + `<input type="checkbox" ${it.done_on ? "checked" : ""} disabled aria-label="Done: ${esc(it.text)}">`
      + `${showSec ? tags(it) : ""}<span class="jtext">${it.ask ? `<b class="jask">${esc(it.ask)}</b>` : ""}${newDot(it)}${esc(it.text)}</span><span class="jmeta">${esc(meta)}</span></li>`;
  }

  // Notes and decisions, newest first; long ones collapse to their first sentence and open on click.
  // A decision says who took it, where (meeting, chat, email), and whether it was the default nobody answered.
  const byDateDesc = (a, b) => b.date.localeCompare(a.date);
  function noteLi(it, showSec) {
    const dec = it.kind === "decision";
    const cut = it.text.length > 140 ? it.text.search(/[.:;]\s/) : -1;
    const head = `<span class="jdate">${esc(short(it.date))}</span>`;
    const info = dec ? [it.who, it.source, it.by_default ? "by default, nobody answered" : "", it.closes ? `answers #${it.closes}` : ""] : [it.who];
    const meta = `<span class="jmeta">${esc(info.filter(Boolean).join(" · "))}</span>`;
    const keys = (showSec ? tags(it) : "") + (dec ? `<span class="dtag${it.by_default ? " dflt" : ""}">Decision</span>` : "");
    if (cut < 20) return `<li data-item="${esc(it.id)}"><div class="one">${head}<span class="jtext">${keys}${newDot(it)}${esc(it.text)}</span>${meta}</div></li>`;
    return `<li data-item="${esc(it.id)}"><details><summary>${head}<span class="jtext">${keys}${newDot(it)}${esc(it.text.slice(0, cut + 1))}</span>${meta}</summary>`
      + `<p class="full">${esc(it.text.slice(cut + 1).trim())}</p></details></li>`;
  }

  function renderJournals() {
    document.querySelectorAll(".journal[data-sec]").forEach((box) => {
      const sec = box.dataset.sec;
      const open = openTodos(sec), todo = open.filter(isDo), chasing = open.filter(isChase).sort(byChase);
      const done = J.items.filter((it) => it.kind === "todo" && it.done_on && has(it, sec)).sort((a, b) => b.done_on.localeCompare(a.done_on));
      const notes = J.items.filter((it) => (it.kind === "note" || it.kind === "decision") && has(it, sec)).sort(byDateDesc);
      const decisions = notes.filter((it) => it.kind === "decision").length;
      const miles = J.items.filter((it) => it.kind === "milestone" && has(it, sec)).sort(byDateDesc);
      const list = (items, empty) => `<ul class="jlist">${items.map((it) => todoLi(it, false)).join("") || `<li class="jempty">${empty}</li>`}</ul>`;
      box.innerHTML = `<div class="jhead"><h3>To-dos and notes</h3><span class="jcount">${todo.length} to do · ${chasing.length} chasing · ${plural(notes.length - decisions, "note")} · ${plural(decisions, "decision")}</span></div>`
        + `<div class="jcols"><div><h4>To do</h4>${list(todo, "Nothing to do.")}`
        + (chasing.length ? `<h4>Chasing</h4>${list(chasing, "")}` : "")
        + (done.length ? `<details><summary>Done (${done.length})</summary>${list(done, "")}</details>` : "")
        + `</div><div><h4>Notes and decisions, newest first</h4>${notes.length ? `<ul class="jlist jnotes">${notes.map((it) => noteLi(it, false)).join("")}</ul>` : '<ul class="jlist"><li class="jempty">No note yet.</li></ul>'}`
        + (miles.length ? `<details><summary>Milestones (${miles.length})</summary><ul class="jlist">${miles.map((it) => `<li data-item="${esc(it.id)}"><span class="jdate">${esc(it.approx ? "≈" : short(it.date))}</span><span class="jtext">${esc(it.text)}</span></li>`).join("")}</ul></details>` : "")
        + `</div></div>`;
    });
  }

  // The To-dos view: one filter (the workstream), then To do (overdue, this week, later), Chasing and Done.
  let todoSec = "all";
  function renderAllTodos() {
    const box = document.getElementById("todo-all");
    if (!box) return;
    if (todoSec !== "all" && !secInfo(todoSec)) todoSec = "all";
    const sec = todoSec === "all" ? null : todoSec;
    const open = openTodos(sec);
    const todo = open.filter(isDo), chasing = open.filter(isChase).sort(byChase);
    const done = J.items.filter((it) => it.kind === "todo" && it.done_on && (!sec || has(it, sec))).sort((a, b) => b.done_on.localeCompare(a.done_on));
    const week = iso(new Date(Date.now() + 7 * 864e5));
    const overdue = todo.filter(isOverdue), soon = todo.filter((it) => !isOverdue(it) && it.due && it.due <= week), later = todo.filter((it) => !it.due || it.due > week);
    const list = (items, empty) => `<ul class="jlist">${items.map((it) => todoLi(it, true)).join("") || `<li class="jempty">${empty}</li>`}</ul>`;
    const group = (title, items) => (items.length ? `<h4 class="todo-sub">${title} (${items.length})</h4>${list(items, "")}` : "");
    const btn = (val, label, n) => `<button type="button" data-sec="${esc(val)}" aria-pressed="${todoSec === val}"${val === "all" ? "" : ` title="${esc(secInfo(val).title)}"`}>${esc(label)}<span class="seg-n">${n}</span></button>`;
    const bar = `<div class="meet-filter todo-filter" role="group" aria-label="Show the to-dos of">${btn("all", "All", openTodos(null).length)}${sections().map((k) => btn(k, k, openTodos(k).length)).join("")}</div>`;
    box.innerHTML = bar + `<div class="todo-cols"><div class="todo-col"><div class="jhead"><h3>To do (${todo.length})</h3></div>`
      + (todo.length ? group("Overdue", overdue) + group("This week", soon) + group("Later", later) : list([], "Nothing to do."))
      + `<details><summary>Done (${done.length})</summary>${list(done, "Finished to-dos show up here and on the roadmap.")}</details></div>`
      + `<div class="todo-col"><div class="jhead"><h3>Chasing (${chasing.length})</h3></div>${list(chasing, "Not waiting on anyone.")}</div></div>`;
  }
  document.getElementById("todo-all")?.addEventListener("click", (ev) => {
    const b = ev.target.closest("button[data-sec]");
    if (b) { todoSec = b.dataset.sec; renderAllTodos(); }
  });

  // The Decisions view: every decision, newest first.
  function renderDecisions() {
    const box = document.getElementById("decisions-box");
    if (!box) return;
    const all = J.items.filter((it) => it.kind === "decision").sort(byDateDesc);
    box.innerHTML = all.length ? `<ul class="jlist jnotes">${all.map((it) => noteLi(it, true)).join("")}</ul>` : '<p class="jempty">No decision yet. Record one with <code>pwf add decision "text" --ws A --who Name</code>.</p>';
  }

  // ------------------------------------------------------------------ home: done this week, blocked
  // Done this week: the to-dos ticked since Monday, newest first. Blocked: what the owner waits on
  // (every open chase), next action first: fallback passed, nudge due, then the oldest ask.
  const HOME_ROWS = 8;
  const TICK = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
  const ALERT = '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v5M12 16v.01"/></svg>';
  const homeText = (it) => (it.num ? `<a class="t" href="#todo-${it.num}">${esc(it.text)}</a>` : `<span class="t">${esc(it.text)}</span>`);
  function fillHome(id, items, empty, row) {
    const box = document.querySelector(`#${id} .hlist`);
    if (!box) return;
    box.innerHTML = items.slice(0, HOME_ROWS).map(row).join("") || `<li class="empty">${empty}</li>`;
    const n = document.querySelector(`#${id} h2 .n`);
    if (n) n.textContent = items.length > HOME_ROWS ? `${HOME_ROWS} of ${items.length}` : String(items.length);
  }
  function renderHome() {
    const now = new Date();
    const from = iso(new Date(now.getFullYear(), now.getMonth(), now.getDate() - ((now.getDay() + 6) % 7)));
    const done = J.items.filter((it) => it.kind === "todo" && it.done_on && it.done_on >= from).sort((a, b) => b.done_on.localeCompare(a.done_on));
    document.querySelector("#done-week .hint").textContent = `Since Monday ${short(from)}`;
    fillHome("done-week", done, "Nothing finished yet this week.",
      (it) => `<li data-item="${esc(it.id)}">${TICK}${homeText(it)}<span class="d">${esc(short(it.done_on))}</span></li>`);
    fillHome("blocked", openTodos(null).filter(isChase).sort(byChase), "Not waiting on anyone.", (it) => {
      const state = fallbackPassed(it) ? "fallback passed" : nudgeDue(it) ? "nudge due" : isOverdue(it) ? `was due ${short(it.due)}` : "";
      const since = it.asked || it.created;
      return `<li data-item="${esc(it.id)}">${ALERT}${homeText(it)}${since ? `<span class="d">since ${esc(short(since))}</span>` : ""}`
        + `<span class="who">${esc(it.ask)}${state ? ` · <span class="late">${state}</span>` : ""}</span></li>`;
    });
  }

  renderTimeline();
  renderCounts();
  renderJournals();
  renderAllTodos();
  renderDecisions();
  renderHome();

  const roadmap = document.getElementById("timeline-figure");
  if (roadmap && window.ResizeObserver) new ResizeObserver(() => { placeLabels(); drawDeps(); }).observe(roadmap);
  // A click on the #number already in the URL fires no hashchange: show it again.
  roadmap?.addEventListener("click", (ev) => { const a = ev.target.closest("a.tl-todo"); if (a && a.hash === location.hash) show(); });

  // ------------------------------------------------------------------ views
  // The URL hash picks what shows: #overview, #workstreams, #todo, or the id of anything inside them
  // (a workstream's anchor opens it). Each workstream's .details holds .sub-pane sections; a tab bar
  // is built from their data-label when there are two or more.
  const views = [...document.querySelectorAll("main > .view")];
  const panes = [...document.querySelectorAll(".pane")];
  const mark = (el, on) => (on ? el.setAttribute("aria-current", "page") : el.removeAttribute("aria-current"));
  let pane = panes[0];

  function openSub(sub) {
    const box = sub.closest(".details");
    box.querySelectorAll(":scope > .sub-pane").forEach((s) => s.classList.toggle("on", s === sub));
    box.querySelectorAll(":scope > .subtabs button").forEach((b) => {
      const on = b.getAttribute("aria-controls") === sub.id;
      b.setAttribute("aria-selected", String(on));
      b.tabIndex = on ? 0 : -1;
    });
  }

  document.querySelectorAll(".details").forEach((box, i) => {
    const subs = [...box.querySelectorAll(":scope > .sub-pane")];
    if (!subs.length) return;
    if (subs.length === 1) { subs[0].classList.add("on"); return; }  // a single tab needs no tab bar
    const bar = document.createElement("div");
    bar.className = "subtabs";
    bar.setAttribute("role", "tablist");
    bar.setAttribute("aria-label", `Details: ${box.closest(".pane")?.querySelector(".ws-title")?.textContent || ""}`);
    subs.forEach((s, j) => {
      if (!s.id) s.id = `sub-${i}-${j}`;
      s.setAttribute("role", "tabpanel");
      const b = document.createElement("button");
      b.type = "button";
      b.id = `${s.id}-tab`;
      b.setAttribute("role", "tab");
      b.setAttribute("aria-controls", s.id);
      b.textContent = s.dataset.label;
      s.setAttribute("aria-labelledby", b.id);
      bar.append(b);
    });
    bar.addEventListener("click", (ev) => {
      const b = ev.target.closest("button[role=tab]");
      if (b) openSub(document.getElementById(b.getAttribute("aria-controls")));
    });
    bar.addEventListener("keydown", (ev) => {  // arrow keys move between tabs
      if (!["ArrowLeft", "ArrowRight"].includes(ev.key)) return;
      const tabs = [...bar.children], k = tabs.indexOf(document.activeElement);
      if (k < 0) return;
      const next = tabs[(k + (ev.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length];
      next.focus();
      openSub(document.getElementById(next.getAttribute("aria-controls")));
    });
    box.prepend(bar);
    openSub(subs[0]);
  });

  // Show whatever holds `target`: its view, its workstream, its tab, every <details> around it; then scroll.
  function reveal(target, how = "start") {
    let view = target && target.closest("main > .view");
    if (!view) target = view = views[0];
    if (target.closest(".pane")) pane = target.closest(".pane");
    const sub = target.closest(".sub-pane");
    if (sub) openSub(sub);
    for (let d = target.closest("details"); d; d = d.parentElement.closest("details")) d.open = true;
    views.forEach((v) => v.classList.toggle("on", v === view));
    panes.forEach((p) => p.classList.toggle("on", p === pane));
    // The sidebar link that is current: the roadmap section is Home's, and a memory kind has its own link.
    const tabId = view.id === "meetings" ? MEMORY_TAB[openMeet ? openMeet.split("/")[0] : filter] : target.closest("#timeline") ? "timeline" : view.id;
    document.querySelectorAll(".side a[data-tab]").forEach((a) => mark(a, a.dataset.tab === tabId));
    const rail = document.querySelector(".rail");
    let label = "";
    if (rail) {
      rail.querySelectorAll("a").forEach((a) => mark(a, view.id === "workstreams" && Boolean(pane) && a.hash === `#${pane.id}`));
      rail.querySelector("a[aria-current]")?.scrollIntoView({ block: "nearest", inline: "nearest" });  // a long list scrolls inside the sidebar
    }
    const tab = document.querySelector(`.side a[data-tab="${view.id}"]`);
    if (view.id === "workstreams" && pane) label = pane.querySelector(".ws-title").textContent;
    else if (view.id === "meetings") label = "Memory";
    else if (view.id !== "overview" && tab) label = tab.querySelector(".nl").textContent;
    document.title = `${label ? `${label} · ` : ""}${J.project.name}`;
    if (target === view || target === pane) window.scrollTo({ top: 0, behavior: "instant" });
    else (sub === target ? sub.closest(".details") : target).scrollIntoView({ behavior: "instant", block: how });  // smooth scrolling is dropped right after a view switch
  }

  // The URL hash picks what shows; any id on the page works, whichever view holds it (Reference included).
  // #todo-12 (when no element has that id) opens the To-dos view on to-do #12 and highlights it.
  function show() {
    const id = decodeURIComponent(location.hash.slice(1));
    if (id === "main") return;  // skip link: stay on the current view
    const memory = MEMORY_KIND[id];
    if (memory) { filter = memory; openMeet = null; renderMeetList(); reveal(document.getElementById("meetings")); return; }
    const el = id ? document.getElementById(id) : null;
    const m = !el && /^todo-(\d+)$/.exec(id);
    if (m) showTodo(Number(m[1]));
    else reveal(el);
  }

  function showTodo(n) {
    const it = J.items.find((x) => x.kind === "todo" && x.num === n);
    if (todoSec !== "all") { todoSec = "all"; renderAllTodos(); }
    const li = it && document.querySelector(`#todo-all [data-item="${CSS.escape(it.id)}"]`);
    if (!li) { reveal(document.getElementById("todo")); return; }
    reveal(li, "center");
    flash(li);
  }

  function flash(el) {
    el.classList.remove("flash");
    void el.offsetWidth;  // restart the animation
    el.classList.add("flash");
    setTimeout(() => el.classList.remove("flash"), 2000);
  }

  // ------------------------------------------------------------------ meetings & chats
  // pwf/meetings/.pwf-meetings.js and pwf/chats/.pwf-chats.js (written by every build, never committed)
  // set window.PWF_MEETINGS and window.PWF_CHATS. Without them (a teammate's copy, GitHub) the view says
  // the notes stay on the owner's machine.
  const KINDS = {
    meeting: {
      folder: "meetings", label: "Meeting", group: "Meetings", list: window.PWF_MEETINGS, heading: "Add meeting notes",
      titleLabel: "Title", titleHint: "Weekly sync with the data team", textLabel: "Notes",
      textHint: "Paste the notes or the transcript here, or drop a .md, .txt or .vtt file on this box.",
    },
    chat: {
      folder: "chats", label: "Chat", group: "Chats", list: window.PWF_CHATS, heading: "Add a chat",
      titleLabel: "Who and what", titleHint: "Web team: Koodo financing ask", textLabel: "Conversation",
      textHint: "Paste the chat here, or drop a .md or .txt file on this box.",
    },
    email: {
      folder: "emails", label: "Email", group: "Emails", list: window.PWF_EMAILS, heading: "Add an email",
      titleLabel: "Who and what", titleHint: "Nader to Lisa: channel assist update", textLabel: "Email",
      textHint: "Paste the email or the thread here, or drop a .md, .txt or .vtt file on this box.",
    },
  };
  // The Memory links in the sidebar: #chats, #emails, #meeting-notes show the Memory view filtered to that kind.
  const MEMORY_KIND = { chats: "chat", emails: "email", "meeting-notes": "meeting" };
  const MEMORY_TAB = { chat: "chats", email: "emails", meeting: "meeting-notes" };
  const loaded = Object.values(KINDS).some((k) => Array.isArray(k.list));
  const PWF_DIR = J.page?.pwf_dir || "pwf";
  const SEP = PWF_DIR.includes("\\") ? "\\" : "/";
  const byDate = (a, b) => (b.date || "").localeCompare(a.date || "");
  const fromFiles = Object.entries(KINDS)
    .flatMap(([kind, k]) => (Array.isArray(k.list) ? k.list : []).map((m) => ({ ...m, kind }))).sort(byDate);
  const added = [];  // saved from this page since it was opened
  const notes = () => [...added, ...fromFiles].sort(byDate);  // stable: a new one comes first on its day
  const noteKey = (m) => `${m.kind}/${m.file}`;
  let openMeet = null, filter = "all";
  const meetBox = document.getElementById("meetings-box");
  const canPick = typeof window.showDirectoryPicker === "function";
  const HANDLE_KEY = `pwf-folder:${PWF_DIR}`;

  function inline(s) {
    return esc(s).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`([^`]+)`/g, "<code>$1</code>");
  }

  // Simple Markdown, everything escaped first: headings, lists, fenced code, paragraphs. No raw HTML.
  function simpleMd(text) {
    const out = [];
    let list = null, para = [], fence = null;
    const flush = () => {
      if (para.length) out.push(`<p>${para.map(inline).join("<br>")}</p>`);
      para = [];
      if (list) out.push(`<${list.tag}>${list.items.map((x) => `<li>${inline(x)}</li>`).join("")}</${list.tag}>`);
      list = null;
    };
    for (const line of text.split(/\r?\n/)) {
      if (fence) { if (/^\s*(```|~~~)/.test(line)) { out.push(`<pre>${esc(fence.join("\n"))}</pre>`); fence = null; } else fence.push(line); continue; }
      if (/^\s*(```|~~~)/.test(line)) { flush(); fence = []; continue; }
      const h = line.match(/^(#{1,6})\s+(.*)/);
      const li = line.match(/^\s*(?:([-*+])|\d+[.)])\s+(.*)/);
      if (h) { flush(); out.push(`<h${h[1].length < 3 ? 3 : 4}>${inline(h[2])}</h${h[1].length < 3 ? 3 : 4}>`); }
      else if (li) {
        const tag = li[1] ? "ul" : "ol";
        if (para.length || (list && list.tag !== tag)) flush();
        if (!list) list = { tag, items: [] };
        list.items.push(li[2]);
      } else if (!line.trim()) flush();
      else if (list && /^\s+/.test(line)) list.items[list.items.length - 1] += ` ${line.trim()}`;
      else { if (list) flush(); para.push(line.trim()); }
    }
    if (fence) out.push(`<pre>${esc(fence.join("\n"))}</pre>`);
    flush();
    return out.join("");
  }

  function firstLines(t, title) {
    return (t || "").split(/\r?\n/).map((l) => l.replace(/^#+\s*|^\s*[-*+]\s+/, "").trim())
      .filter((l) => l && l !== title && !/^WEBVTT$|^\d+$|-->/.test(l)).slice(0, 3).join(" · ").slice(0, 220);
  }

  const fileHref = (m) => `pwf/${KINDS[m.kind].folder}/${encodeURIComponent(m.file)}`;

  // Project notes (pwf add note) sit in the same newest-first list; they have no file to open.
  const projectNotes = J.items.filter((it) => it.kind === "note").map((it) => ({ kind: "note", date: it.date, item: it }));
  function noteRow(m) {
    const it = m.item, cut = it.text.length > 160 ? it.text.search(/[.:;]\s/) : -1;
    const head = `<span class="jdate">${esc(short(it.date))}</span>`, tag = '<span class="kind-tag k-note">Note</span>';
    if (cut < 20) return `<li class="pnote" data-item="${esc(it.id)}"><div class="one">${head}<span class="mt">${tags(it)}${newDot(it)}${esc(it.text)}</span>${tag}</div></li>`;
    return `<li class="pnote" data-item="${esc(it.id)}"><details><summary>${head}<span class="mt">${tags(it)}${newDot(it)}${esc(it.text.slice(0, cut + 1))}</span>${tag}</summary>`
      + `<p class="full">${esc(it.text.slice(cut + 1).trim())}</p></details></li>`;
  }

  function renderMeetList() {
    const body = meetBox && meetBox.querySelector(".meet-body");
    if (!body) return;
    const files = notes();
    const note = openMeet && files.find((m) => noteKey(m) === openMeet);
    meetBox.querySelector(".meet-filter").hidden = Boolean(note) || !(files.length + projectNotes.length);
    if (note) {
      const ext = (note.file.split(".").pop() || "").toLowerCase();
      const text = typeof note.text === "string"
        ? (ext === "md" ? `<div class="meet-text">${simpleMd(note.text)}</div>` : `<pre class="plain">${esc(note.text)}</pre>`)
          + (note.cut ? '<p class="sub">This one is long and was cut here. Open the file for the rest.</p>' : "")
        : '<p class="jempty">This file isn\'t text. Open it to read it.</p>';
      body.innerHTML = `<article class="meet-note"><button type="button" class="btn" data-meet-back>← All notes</button>`
        + `<h2>${esc(note.title)}</h2><p class="sub"><span class="kind-tag k-${note.kind}">${KINDS[note.kind].label}</span> ${esc(note.date)} · `
        + `<a href="${esc(fileHref(note))}">${esc(note.file)}</a></p>${text}</article>`;
      return;
    }
    const privateNote = `<p class="meet-empty">No meeting notes, chats or emails here. They stay on the project owner's machine, in <code>pwf/meetings/</code>, <code>pwf/chats/</code> and <code>pwf/emails/</code>, and are never committed or published, so a teammate's copy of this page shows none.${loaded ? "" : " On the owner's machine, add them with the Add button above or put files in those folders, then run <code>pwf build</code>."}</p>`;
    meetBox.querySelectorAll(".meet-filter button").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.filter === filter)));
    const list = (filter === "all" ? [...files, ...projectNotes] : filter === "note" ? projectNotes : files.filter((m) => m.kind === filter)).sort(byDate);
    if (!list.length) {
      body.innerHTML = filter === "note" ? '<p class="meet-empty">No project note yet.</p>' : !files.length ? privateNote : `<p class="meet-empty">No ${KINDS[filter].group.toLowerCase()} yet.</p>`;
      return;
    }
    body.innerHTML = `<ul class="meet-list">${list.map((m) => (m.kind === "note" ? noteRow(m) : `<li><button type="button" data-meet="${esc(noteKey(m))}">`
      + `<span class="jdate">${esc(m.date ? short(m.date) : "")}</span><span class="mt"><b>${esc(m.title)}</b>`
      + `<span class="muted">${esc(typeof m.text === "string" ? firstLines(m.text, m.title) : m.file)}</span></span>`
      + `<span class="kind-tag k-${m.kind}">${KINDS[m.kind].label}</span></button></li>`)).join("")}</ul>`
      + (files.length || filter === "note" ? "" : privateNote);
  }

  // A short message at the bottom of the screen, wherever the person is (after saving).
  const toast = document.createElement("div");
  toast.className = "toast";
  toast.setAttribute("role", "status");
  toast.hidden = true;
  document.body.append(toast);
  function say(html) {
    toast.innerHTML = `<p>${html}</p><button type="button" class="dlg-x" aria-label="Dismiss">×</button>`;
    toast.hidden = false;
  }
  toast.addEventListener("click", (ev) => { if (ev.target.closest(".dlg-x")) toast.hidden = true; });

  // The add form, in a modal dialog over the current view. One dialog, filled for the kind chosen.
  const dlg = document.createElement("dialog");
  dlg.className = "add-dlg";
  document.body.append(dlg);
  const dlgError = (html) => { const e = dlg.querySelector(".dlg-err"); e.innerHTML = html; e.hidden = !html; };
  let dlgReturn = null;  // the Add button that opened the dialog gets the focus back
  function openAdd(kind, from) {
    dlgReturn = from;
    const k = KINDS[kind];
    const where = canPick
      ? `Saving writes a <code>.md</code> file into <code>${esc(`pwf${SEP}${k.folder}`)}</code>. The first time, your browser asks for a folder: pick the project's pwf folder, <code>${esc(PWF_DIR)}</code>.`
      : `This browser can't write into folders, so saving downloads the <code>.md</code> file. Move it into <code>${esc(PWF_DIR + SEP + k.folder)}</code>.`;
    dlg.setAttribute("aria-label", k.heading);
    dlg.innerHTML = `<form class="meet-form" data-kind="${kind}"><div class="dlg-head"><h2>${k.heading}</h2><button type="button" class="dlg-x" data-close aria-label="Close">×</button></div>`
      + `<div class="mf-row"><label>Date<input type="date" name="date" required></label>`
      + `<label class="grow">${k.titleLabel}<input type="text" name="title" required placeholder="${esc(k.titleHint)}"></label></div>`
      + `<label>${k.textLabel}<textarea name="text" rows="14" placeholder="${esc(k.textHint)}"></textarea></label>`
      + `<p class="dlg-err" role="alert" hidden></p><p class="sub">${where}</p>`
      + `<div class="mf-actions"><button type="submit" class="btn primary">Save</button><button type="button" class="btn" data-close>Cancel</button></div></form>`;
    const form = dlg.querySelector("form"), area = form.elements.text;
    form.elements.date.value = today();
    form.addEventListener("submit", (ev) => { ev.preventDefault(); save(kind, form); });
    area.addEventListener("dragover", (ev) => { ev.preventDefault(); area.classList.add("drop"); });
    area.addEventListener("dragleave", () => area.classList.remove("drop"));
    area.addEventListener("drop", async (ev) => {
      area.classList.remove("drop");
      const file = ev.dataTransfer.files[0];
      if (!file) return;
      ev.preventDefault();
      if (!/\.(md|txt|vtt|srt)$/i.test(file.name)) { dlgError("Drop a .md, .txt or .vtt file."); return; }
      area.value = await file.text();
      const m = file.name.match(/^(\d{4}-\d{2}-\d{2})[\s_-]*(.*)\.\w+$/);
      if (m) form.elements.date.value = m[1];
      if (!form.elements.title.value) form.elements.title.value = (m ? m[2] : file.name.replace(/\.\w+$/, "")).trim();
    });
    dlg.showModal();
    form.elements.title.focus();
  }
  dlg.addEventListener("click", (ev) => { if (ev.target === dlg || ev.target.closest("[data-close]")) dlg.close(); });
  dlg.addEventListener("close", () => dlgReturn?.focus());

  // The folder handle is kept in IndexedDB, so later saves only ask for permission again.
  function idb(mode, fn) {
    return new Promise((resolve, reject) => {
      const open = indexedDB.open("pwf", 1);
      open.onupgradeneeded = () => open.result.createObjectStore("handles");
      open.onerror = () => reject(open.error);
      open.onsuccess = () => {
        try {
          const tx = open.result.transaction("handles", mode);
          const req = fn(tx.objectStore("handles"));
          tx.oncomplete = () => resolve(req.result);
          tx.onerror = () => reject(tx.error);
        } catch (e) { reject(e); }  // a value that can't be stored, for example
      };
    });
  }
  const exists = async (dir, name) => { try { await dir.getFileHandle(name); return true; } catch { return false; } };

  // The project's pwf folder: picked once (it must hold pwf.json), then kept in IndexedDB.
  async function pwfFolder() {
    let dir = null;
    try { dir = await idb("readonly", (s) => s.get(HANDLE_KEY)); } catch { /* no IndexedDB: pick every time */ }
    if (dir && (await dir.queryPermission({ mode: "readwrite" })) !== "granted" && (await dir.requestPermission({ mode: "readwrite" })) !== "granted") dir = null;
    if (dir) return dir;
    dir = await window.showDirectoryPicker({ id: "pwf-folder", mode: "readwrite" });
    if (!(await exists(dir, "pwf.json"))) {
      dlgError(`That folder ("${esc(dir.name)}") isn't a pwf folder: it has no <code>pwf.json</code>. Pick <code>${esc(PWF_DIR)}</code>.`);
      return null;
    }
    try { await idb("readwrite", (s) => s.put(dir, HANDLE_KEY)); } catch { /* remembered for this visit only */ }
    return dir;
  }

  async function save(kind, form) {
    const k = KINDS[kind];
    const date = form.elements.date.value, title = form.elements.title.value.trim(), body = form.elements.text.value;
    dlgError("");
    if (!date || !title || !body.trim()) { dlgError("Give it a date, a title and some text."); return; }
    const base = `${date} ${title.replace(/\s*[\\/:*?"<>|]+\s*/g, " - ").replace(/\s+/g, " ").slice(0, 100).trim()}`;
    let text = /^\s*#\s/.test(body) ? body : `# ${title}\n\n${body}`;
    if (!text.endsWith("\n")) text += "\n";
    const remind = ' Tell the assistant: <b>"Update the project from the notes."</b>';
    const done = (name, msg) => {
      added.unshift({ kind, file: name, date, title, text });
      dlg.close();
      openMeet = null;
      renderMeetList();
      say(msg + remind);
    };
    if (!canPick) {
      const name = `${base}.md`;
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([text], { type: "text/markdown" }));
      a.download = name;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
      done(name, `Downloaded <code>${esc(name)}</code>: move it into <code>${esc(PWF_DIR + SEP + k.folder)}</code>.`);
      return;
    }
    try {
      const root = await pwfFolder();
      if (!root) return;
      const dir = await root.getDirectoryHandle(k.folder, { create: true });
      let name = `${base}.md`;
      for (let n = 2; await exists(dir, name); n++) name = `${base} (${n}).md`;  // never overwrite
      const w = await (await dir.getFileHandle(name, { create: true })).createWritable();
      await w.write(text);
      await w.close();
      done(name, `Saved to <code>${esc(`pwf${SEP}${k.folder}${SEP}${name}`)}</code>.`);
    } catch (e) {
      if (e.name !== "AbortError") dlgError(`Couldn't save: ${esc(e.message)}`);
    }
  }

  // The Add button: a dropdown menu of actions. More actions: add them to this list.
  const ACTIONS = [
    { label: "Meeting notes", icon: '<path d="M8 2v3M16 2v3M3.5 9h17M5 4h14a1.5 1.5 0 0 1 1.5 1.5v14A1.5 1.5 0 0 1 19 21H5a1.5 1.5 0 0 1-1.5-1.5v-14A1.5 1.5 0 0 1 5 4z"/>', run: (from) => openAdd("meeting", from) },
    { label: "Chat", icon: '<path d="M21 12a8 8 0 0 1-11.7 7.1L3 21l1.9-6.3A8 8 0 1 1 21 12z"/>', run: (from) => openAdd("chat", from) },
    { label: "Email", icon: '<path d="M4 6h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1z"/><path d="m3.5 7.5 8.5 6 8.5-6"/>', run: (from) => openAdd("email", from) },
  ];
  const ICON = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  function addMenu(slot) {
    slot.innerHTML = `<div class="dd"><button type="button" class="btn primary dd-btn" aria-haspopup="menu" aria-expanded="false">`
      + `${ICON('<path d="M12 5v14M5 12h14"/>')}Add${ICON('<path d="m6 9 6 6 6-6"/>')}</button>`
      + `<div class="dd-menu" role="menu" aria-label="Add" hidden>${ACTIONS.map((a, i) => `<button type="button" role="menuitem" tabindex="-1" data-i="${i}">${ICON(a.icon)}${esc(a.label)}</button>`).join("")}</div></div>`;
    const btn = slot.querySelector(".dd-btn"), menu = slot.querySelector(".dd-menu");
    const items = [...menu.querySelectorAll("[role=menuitem]")];
    const open = (at = 0) => { menu.hidden = false; btn.setAttribute("aria-expanded", "true"); items[(at + items.length) % items.length].focus(); };
    const close = (focus = true) => { if (menu.hidden) return; menu.hidden = true; btn.setAttribute("aria-expanded", "false"); if (focus) btn.focus(); };
    btn.addEventListener("click", () => (menu.hidden ? open() : close()));
    btn.addEventListener("keydown", (ev) => {
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") { ev.preventDefault(); open(ev.key === "ArrowDown" ? 0 : -1); }
    });
    menu.addEventListener("keydown", (ev) => {
      const i = items.indexOf(document.activeElement);
      const to = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: items.length - 1 }[ev.key];
      if (to !== undefined) { ev.preventDefault(); items[(to + items.length) % items.length].focus(); }
      else if (ev.key === "Escape") { ev.preventDefault(); ev.stopPropagation(); close(); }
      else if (ev.key === "Tab") close(false);
    });
    menu.addEventListener("mousemove", (ev) => { const b = ev.target.closest("[role=menuitem]"); if (b && b !== document.activeElement) b.focus(); });
    menu.addEventListener("click", (ev) => {
      const b = ev.target.closest("[role=menuitem]");
      if (!b) return;
      close(false);
      ACTIONS[Number(b.dataset.i)].run(btn);
    });
    document.addEventListener("mousedown", (ev) => { if (!slot.contains(ev.target)) close(false); });
  }
  document.querySelectorAll("[data-add]").forEach(addMenu);

  if (meetBox) {
    meetBox.innerHTML = `<div class="meet-filter" role="group" aria-label="Show">`
      + `<button type="button" data-filter="all">All</button><button type="button" data-filter="note">Project notes</button><button type="button" data-filter="meeting">Meetings</button><button type="button" data-filter="chat">Chats</button><button type="button" data-filter="email">Emails</button></div>`
      + `<div class="meet-body"></div>`;
    meetBox.addEventListener("click", (ev) => {
      const t = ev.target.closest("button");
      if (!t) return;
      if (t.dataset.filter) { filter = t.dataset.filter; renderMeetList(); }
      else if (t.matches("[data-meet-back]")) { openMeet = null; renderMeetList(); }
      else if (t.dataset.meet) { openMeet = t.dataset.meet; renderMeetList(); meetBox.scrollIntoView({ behavior: "instant" }); }
    });
    renderMeetList();
  }

  // ------------------------------------------------------------------ search (Ctrl K, Cmd K or /)
  const GROUPS = ["Workstreams", "To-dos", "Notes", "Milestones", "References", "Page sections", "Meetings", "Chats", "Emails"];
  const reEsc = (t) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  function hl(s, terms) {
    if (!terms.length) return esc(s);
    const re = new RegExp(terms.map(reEsc).join("|"), "gi");
    let out = "", i = 0;
    for (const m of s.matchAll(re)) { out += `${esc(s.slice(i, m.index))}<mark>${esc(m[0])}</mark>`; i = m.index + m[0].length; }
    return out + esc(s.slice(i));
  }
  function snippet(body, terms) {
    const low = body.toLowerCase();
    const at = Math.min(...terms.map((t) => low.indexOf(t)).filter((i) => i >= 0), body.length);
    const start = at > 60 ? body.lastIndexOf(" ", at - 50) + 1 : 0;
    return `${start > 0 ? "…" : ""}${clip(body.slice(start), 160)}`;
  }

  let staticIndex = null;
  function buildStatic() {
    const out = [], keys = new Set();
    const add = (group, title, sub, body, el, tag = "") => {
      const key = `${group}\n${title}\n${sub}\n${body.slice(0, 300)}\n${tag}`;
      if (keys.has(key)) return;  // the same SQL shown twice, for example
      keys.add(key);
      out.push({ group, title, sub, body, tag, el, hay: `${title} ${sub} ${body} ${tag}`.toLowerCase() });
    };
    sections().forEach((k) => {
      const s = secInfo(k);
      add("Workstreams", `${k} · ${s.title}`, s.short, s.status, () => document.getElementById(s.anchor));
    });
    J.items.forEach((it) => {
      const group = { todo: "To-dos", note: "Notes", milestone: "Milestones", decision: "Decisions" }[it.kind];
      if (!group) return;
      const meta = it.kind === "todo"
        ? [it.ask ? `ask ${it.ask}` : "", it.done_on ? `done ${it.done_on}` : it.due ? `due ${it.due}` : ""]
        : [it.date, it.who, it.source];
      const keys = it.sec.filter((k) => secInfo(k));
      add(group, `${it.num ? `#${it.num} ` : ""}${clip(it.text, 140)}`, meta.filter(Boolean).join(" · "), it.text.length > 140 ? it.text : "", () => {
        const k = keys[0];
        return (k && document.querySelector(`#${CSS.escape(secInfo(k).anchor)} [data-item="${CSS.escape(it.id)}"]`))
          || document.querySelector(`#todo-all [data-item="${CSS.escape(it.id)}"], #decisions-box [data-item="${CSS.escape(it.id)}"]`) || document.getElementById("timeline");
      }, keys.join(" "));
    });
    const seen = new Set();
    document.querySelectorAll(".refs li[data-ref]").forEach((li) => {
      if (seen.has(li.dataset.ref)) return;
      seen.add(li.dataset.ref);
      const name = li.querySelector("code, a")?.textContent || "";
      const what = li.querySelector(".what")?.textContent || li.querySelector(".rt a")?.textContent || "";
      add("References", name, what, "", () => li, li.closest(".pane")?.querySelector(".ws-head .key")?.textContent || "");
    });
    // Overview, the free-form pages (Risks, Reference) and workstream pages: headings, then the text under them.
    const roots = [];
    const ov = document.getElementById("overview");
    if (ov) roots.push([ov, "Home"]);
    document.querySelectorAll("main > .view.doc").forEach((d) => roots.push([d, document.querySelector(`.side a[data-tab="${d.id}"] .nl`)?.textContent || d.id]));
    panes.forEach((p) => {
      const k = p.querySelector(".ws-head .key")?.textContent || "";
      p.querySelectorAll(".details > .sub-pane:not(.refs)").forEach((r) => roots.push([r, `${k}${r.dataset.label ? ` › ${r.dataset.label}` : ""}`]));
    });
    const SEL = "h1,h2,h3,h4,summary,dt,p,li,td,th,dd,pre,blockquote";
    const SKIP = ".journal,.refs,#timeline,#done-week,#blocked,.about,.glance,.tab-title,.subtabs,.lede";
    roots.forEach(([root, where]) => {
      let heading = "";
      root.querySelectorAll(SEL).forEach((el) => {
        if (el.closest(SKIP)) return;
        const head = /^(H[1-4]|SUMMARY|DT)$/.test(el.tagName);
        if (!head && el.querySelector(SEL)) return;
        const text = el.textContent.replace(/\s+/g, " ").trim();
        if (text.length < 3) return;
        if (head) { heading = clip(text, 120); add("Page sections", heading, "", "", () => el, where); }
        else add("Page sections", heading || where, "", clip(text, 3000), () => el, where);
      });
    });
    return out;
  }

  function meetingEntries() {
    return notes().map((m) => {
      const body = typeof m.text === "string" ? m.text.replace(/\s+/g, " ") : "";
      return { group: KINDS[m.kind].group, title: m.title, sub: m.date || "", body, tag: "", hay: `${m.title} ${m.date} ${m.file} ${body}`.toLowerCase(),
        el: () => { openMeet = noteKey(m); renderMeetList(); return meetBox.querySelector(".meet-note") || meetBox; } };
    });
  }

  const pal = document.createElement("div");
  pal.id = "palette";
  pal.className = "pal";
  pal.hidden = true;
  pal.innerHTML = `<div class="pal-box" role="dialog" aria-modal="true" aria-label="Search everything"><div class="pal-in">`
    + `<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>`
    + `<input id="pal-q" type="text" role="combobox" aria-expanded="true" aria-controls="pal-list" aria-autocomplete="list" autocomplete="off" spellcheck="false" placeholder="Search to-dos, notes, pages, tables, meetings, chats…">`
    + `<kbd>Esc</kbd></div><div id="pal-list" role="listbox" aria-label="Results"></div>`
    + `<div class="pal-foot"><span><kbd>↑</kbd><kbd>↓</kbd> move</span><span><kbd>Enter</kbd> open</span><span><kbd>Esc</kbd> close</span></div></div>`;
  document.body.append(pal);
  const palQ = pal.querySelector("#pal-q"), palList = pal.querySelector("#pal-list");
  let results = [], active = 0, lastFocus = null;

  function runSearch() {
    const terms = palQ.value.toLowerCase().split(/\s+/).filter(Boolean);
    const all = staticIndex.concat(meetingEntries());
    let hits;
    if (!terms.length) hits = all.filter((e) => e.group === "Workstreams");
    else {
      hits = all.filter((e) => terms.every((t) => e.hay.includes(t)))
        .map((e) => { const t = e.title.toLowerCase(); return [e, (t.startsWith(terms[0]) ? 2 : 0) + (terms.every((x) => t.includes(x)) ? 1 : 0)]; })
        .sort((a, b) => b[1] - a[1]).map(([e]) => e);
    }
    results = [];
    let html = "";
    GROUPS.forEach((g, gi) => {
      const rows = hits.filter((e) => e.group === g).slice(0, 8);
      if (!rows.length) return;
      html += `<div class="pal-group" role="group" aria-labelledby="pal-g${gi}"><div class="pal-h" id="pal-g${gi}">${g}</div>`;
      rows.forEach((e) => {
        const n = results.push(e) - 1;
        const sub = e.body && terms.length ? snippet(e.body, terms) : e.sub || clip(e.body, 160);
        html += `<div class="pal-opt" role="option" id="pal-o${n}" data-n="${n}" aria-selected="false"><span class="pal-t">${hl(e.title, terms)}</span>`
          + `${e.tag ? `<span class="pal-k">${esc(e.tag)}</span>` : ""}${sub ? `<span class="pal-s">${hl(sub, terms)}</span>` : ""}</div>`;
      });
      html += "</div>";
    });
    palList.innerHTML = html || `<p class="pal-none">No results for "${esc(palQ.value)}".</p>`;
    setActive(0);
  }

  function setActive(n) {
    active = results.length ? (n + results.length) % results.length : 0;
    palList.querySelectorAll(".pal-opt").forEach((o) => o.setAttribute("aria-selected", String(Number(o.dataset.n) === active)));
    const cur = palList.querySelector(`#pal-o${active}`);
    if (cur) { palQ.setAttribute("aria-activedescendant", cur.id); cur.scrollIntoView({ block: "nearest" }); } else palQ.removeAttribute("aria-activedescendant");
  }

  function openPalette() {
    if (!staticIndex) staticIndex = buildStatic();
    lastFocus = document.activeElement;
    pal.hidden = false;
    document.body.classList.add("pal-on");
    palQ.value = "";
    runSearch();
    palQ.focus();
  }
  function closePalette(restore = true) {
    pal.hidden = true;
    document.body.classList.remove("pal-on");
    if (restore && lastFocus) lastFocus.focus();
  }
  function go(e) {
    closePalette(false);
    const el = e.el();
    if (!el) return;
    reveal(el, "center");
    const anchor = el.id ? el : el.closest(".pane") || el.closest("main > .view");
    if (anchor) history.replaceState(null, "", `#${anchor.id}`);
    flash(el);
  }

  palQ.addEventListener("input", runSearch);
  palQ.addEventListener("keydown", (ev) => {
    if (ev.key === "ArrowDown" || ev.key === "ArrowUp") { ev.preventDefault(); setActive(active + (ev.key === "ArrowDown" ? 1 : -1)); }
    else if (ev.key === "Enter") { ev.preventDefault(); if (results[active]) go(results[active]); }
    else if (ev.key === "Escape") { ev.preventDefault(); closePalette(); }
    else if (ev.key === "Tab") ev.preventDefault();  // focus stays in the dialog
  });
  palList.addEventListener("mousemove", (ev) => { const o = ev.target.closest(".pal-opt"); if (o && Number(o.dataset.n) !== active) setActive(Number(o.dataset.n)); });
  palList.addEventListener("click", (ev) => { const o = ev.target.closest(".pal-opt"); if (o) go(results[Number(o.dataset.n)]); });
  pal.addEventListener("mousedown", (ev) => { if (ev.target === pal) closePalette(); });
  document.querySelectorAll("[data-search]").forEach((b) => b.addEventListener("click", openPalette));
  document.addEventListener("keydown", (ev) => {
    if (!pal.hidden) { if ((ev.ctrlKey || ev.metaKey) && ev.key.toLowerCase() === "k") { ev.preventDefault(); palQ.select(); } return; }
    if (dlg.open) return;  // the add dialog is on top
    const typing = ev.target.closest?.("input, textarea, select, [contenteditable=''], [contenteditable=true]");
    if (((ev.ctrlKey || ev.metaKey) && !ev.altKey && ev.key.toLowerCase() === "k") || (ev.key === "/" && !typing && !ev.ctrlKey && !ev.metaKey && !ev.altKey)) {
      ev.preventDefault();
      openPalette();
    }
  });
  if (/Mac|iPhone|iPad/.test(navigator.platform)) document.querySelectorAll(".search kbd").forEach((k) => { k.textContent = "⌘ K"; });

  addEventListener("hashchange", show);
  show();
})();
