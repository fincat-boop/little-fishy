const $ = (id) => document.getElementById(id);
const invoke = window.__TAURI__?.core.invoke ?? (async () => null);
const KEYS = ["toggle", "approve", "fix", "undo"];
const HELD = { Control: 0, Alt: 1, Shift: 2, Meta: 3 };
const STORED = ["Ctrl", "Alt", "Shift", "Super"];
// "How are you?" in each target language, for the example line.
const SAMPLE = { he: "מה שלומך?", en: "How are you?", es: "¿Cómo estás?", fr: "Comment ça va ?", ru: "Как дела?", ar: "كيف حالك؟", de: "Wie geht's?", pt: "Como vai?", it: "Come stai?" };
let symbols = ["⌃", "⌥", "⇧", "⌘"];
// The button that is recording, and the key whose release must not press that button again.
let recording = null, spent = null;

// The texts of "my language", from texts/. A text may have {places} to fill.
let texts = null, mine = "";
const t = (key, values = {}) => (texts[key] ?? "").replace(/\{(\w+)\}/g, (all, name) => values[name] ?? all);
// Keys and names keep their own direction inside a sentence.
const apart = (text) => `\u2066${text}\u2069`;
async function speak(language) {
  ({ texts } = await invoke("texts"));
  mine = language;
  document.documentElement.lang = mine;
  document.documentElement.dir = mine === "he" ? "rtl" : "ltr";
  for (const e of document.querySelectorAll("[data-t]")) e.textContent = t(e.dataset.t);
  for (const a of ["aria-label", "placeholder"]) for (const e of document.querySelectorAll(`[data-t-${a}]`)) e.setAttribute(a, t(e.getAttribute(`data-t-${a}`)));
  for (const e of document.querySelectorAll(".switch")) Object.assign(e.dataset, { on: t("on"), off: t("off") });
  // What is built below is built again.
  $("words").replaceChildren();
  listed = offered = paired = targets = "";
}

/// Replaces the choices only when they changed: an open list would close.
function options(select, all, seen) {
  const key = JSON.stringify(all);
  if (key !== seen) select.replaceChildren(...all.map(([code, name]) => new Option(name, code)));
  return key;
}

let moved = "", targets = "", owns = "", turn = 0;
async function refresh() {
  const own = ++turn, s = await invoke("setup_state");
  if (!s) return;
  if (s.language !== mine) await speak(s.language);
  // A newer answer is on its way, or already here.
  if (own !== turn) return;
  owns = options($("mine"), s.my_languages, owns);
  $("mine").value = mine;
  $("permission").hidden = s.trusted;
  $("granted").hidden = !s.trusted;
  $("granted-row").hidden = s.asks === false;
  $("engine").textContent = t(s.engine ? "engine.on" : "engine.off");
  $("engine").classList.toggle("off", !s.engine);
  $("engine-note").textContent = s.engine ? "" : t(s.model ? "engine.loading" : "engine.none");
  model(s);
  symbols = s.modifiers;
  KEYS.forEach((id, i) => {
    const [label, spoken] = s.shortcuts[i], warning = $(`${id}-warning`);
    if (warning) warning.textContent = s.warnings?.[i] ?? "";
    if (recording === $(id)) return;
    // New text in the middle of a click would swallow the click.
    if ($(id).textContent !== label) $(id).textContent = label;
    $(id).setAttribute("aria-label", t("keys.change", { name: t(`keys.${id}`), keys: spoken }));
  });
  $("live").checked = s.live;
  correction(s);
  names(s.names);
  teach(s.guess, s.teach);
  targets = options($("target"), s.languages, targets);
  $("target").value = s.target;
  $("sample").textContent = SAMPLE[s.target] ?? "";
  $("sample").parentElement.hidden = !$("sample").textContent;
  $("tone-row").hidden = !s.tone_matters;
  const tone = s.tone === "casual" ? "casual" : "professional";
  $("tone").querySelector(`[value="${tone}"]`).checked = true;
  $("tone-note").textContent = t(`tone.${tone}.note`);
  // A language may carry a third value: a short warning about its quality.
  const [, name, weak] = s.languages.find(([code]) => code === s.target) ?? [];
  $("target-note").textContent = weak || t("target.note", { name });
  $("mine-note").textContent = moved === `${mine} ${s.target}` ? t("mine.target", { name }) : t("mineNote");
}

const gb = (n) => `${(n / 1e9).toFixed(1)}GB`;
let getting = false;
function model(s) {
  const { stage, done, total, size, error } = s.install;
  getting = !!stage;
  $("model").hidden = s.model;
  $("model-size").textContent = gb(size);
  $("terms").hidden = getting;
  $("going").hidden = !getting;
  $("bar").value = total ? done / total : 0;
  $("stage").textContent = stage ? t(`model.${stage}`, { done: apart(gb(done)), total: apart(gb(total)) }) : "";
  if ($("model-error").textContent !== (error ?? "")) $("model-error").textContent = error ?? "";
  $("get").textContent = t(getting ? "model.stop" : error ? "model.again" : "get");
  $("get").disabled = !getting && !$("agree").checked;
}

const count = (n) => t(n === 1 ? "words.one" : "words.many", { n });
let chosen = null, paired = "";
function correction(s) {
  const k = s.keyboard;
  // With no fitting pair of keyboards, this half shrinks to one calm line.
  document.querySelector("main").classList.toggle("solo", !k.pairs.length);
  chosen = { correct: s.correct, auto: s.auto, words: s.words, pair: s.pair };
  $("correct").checked = s.correct;
  $("auto").checked = s.auto;
  $("auto").disabled = !s.correct;
  $("words").disabled = !s.correct || !s.auto;
  if (!$("words").childElementCount) $("words").append(...[1, 2, 3, 4, 5, 6].map((n) => {
    const label = document.createElement("label"), input = document.createElement("input");
    Object.assign(input, { type: "radio", name: "words", value: n });
    input.setAttribute("aria-label", count(n));
    label.append(input, n);
    return label;
  }));
  $("words").querySelector(`[value="${s.words}"]`).checked = true;
  const stopped = k.other_running ? "auto.other" : k.pairs.length && !k.reliable ? "auto.dictionary" : "";
  $("auto-note").classList.toggle("stopped", !!stopped && s.correct && s.auto);
  $("auto-note").textContent = stopped ? t(stopped) : t("auto.note", { undo: apart(s.shortcuts[3][0]) });
  $("fix-note").textContent = s.correct ? "" : t("fix.off");
  $("words-note").textContent = s.words === 1 ? t("words.note.one") : t("words.note.many");
  $("pair-row").hidden = k.pairs.length < 2;
  paired = options($("pair"), k.pairs, paired);
  $("pair").value = k.pair;
}
const choose = (change) => send("save_correction", { ...chosen, ...change });

let listed = "", offered = "";
function names(all) {
  if (listed === (listed = JSON.stringify(all))) return;
  $("names").replaceChildren(...all.map(([he, en]) => {
    // Kept with the Hebrew first, and shown with the person's own way first.
    const [own, other] = mine !== "he" && /[א-ת]/.test(he) ? [en, he] : [he, en];
    const row = document.createElement("li"), a = document.createElement("span"), b = document.createElement("span"), out = document.createElement("button");
    a.textContent = own;
    b.textContent = other;
    a.dir = b.dir = "auto";
    out.className = "quiet";
    out.textContent = t("names.remove");
    out.setAttribute("aria-label", t("names.remove.one", { name: own }));
    out.onclick = () => send("remove_name", { he });
    row.append(a, b, out);
    return row;
  }));
}

// Offers the last doubtful word, and never writes over something that is being typed.
function teach(guess, asked) {
  const key = JSON.stringify(guess), empty = !$("name-he").value && !$("name-en").value;
  if (guess && (asked || (key !== offered && empty))) {
    offered = key;
    $("name-he").value = guess[0];
    if (asked) $("name-en").value = "";
    $("name-en").placeholder = guess[1] ? t("names.instead", { name: apart(guess[1]) }) : t("nameTo");
  }
  if (!asked) return;
  $("tab-names").checked = true;
  (guess?.[0] ? $("name-en") : $("name-he")).focus();
}

async function send(command, args) {
  $("error").textContent = "";
  try {
    await invoke(command, args);
    return true;
  } catch (e) {
    $("error").textContent = e;
  } finally {
    await refresh();
  }
}

function start(button) {
  stop();
  $("error").textContent = "";
  recording = button;
  button.classList.add("on");
  // Safari's engine does not focus a button on a click.
  button.focus();
  held([]);
  button.setAttribute("aria-label", t("keys.press.one", { name: t(`keys.${button.id}`) }));
  $("said").textContent = t("keys.cancel");
  invoke("record", { on: true });
}

function stop() {
  const button = recording;
  recording = null;
  button?.classList.remove("on", "wait");
  $("said").textContent = "";
  return button;
}

function cancel() {
  if (!stop()) return;
  invoke("record", { on: false });
  refresh();
}

function held(on) {
  recording.classList.toggle("wait", !on.length);
  recording.textContent = on.length ? on.map((i) => symbols[i]).join(symbols[0].length > 1 ? "+" : "") : t("keys.press");
}

const pressed = (e) => [e.ctrlKey, e.altKey, e.shiftKey, e.metaKey].flatMap((on, i) => (on ? [i] : []));

addEventListener("keydown", (e) => {
  if (!recording) {
    if (spent === e.code && e.repeat) e.preventDefault();
    else spent = null;
    return;
  }
  const mods = pressed(e);
  // Plain Tab still moves on, and losing the focus cancels.
  if (e.code === "Tab" && !mods.some((i) => i !== 2)) return;
  e.preventDefault();
  e.stopPropagation();
  if (e.key in HELD) return held(mods);
  if (e.repeat || !e.code || e.code === "Unidentified") return;
  spent = e.code;
  if (e.code === "Escape") return cancel();
  const button = stop();
  const keys = [...mods.map((i) => STORED[i]), e.code].join("+");
  send("save_shortcut", { which: button.id, keys }).then((ok) => {
    if (ok) $("said").textContent = button.getAttribute("aria-label");
  });
}, true);

addEventListener("keyup", (e) => {
  if (spent === e.code) {
    spent = null;
    e.preventDefault();
  } else if (recording) {
    e.preventDefault();
    if (e.key in HELD) held(pressed(e));
  }
}, true);

addEventListener("pointerdown", (e) => recording && !recording.contains(e.target) && cancel(), true);
addEventListener("blur", cancel);
for (const id of KEYS) {
  $(id).onclick = () => (recording === $(id) ? cancel() : start($(id)));
  $(id).onblur = () => recording === $(id) && cancel();
}
$("reset").onclick = () => send("reset_shortcuts");
$("name-form").onsubmit = async (e) => {
  e.preventDefault();
  if (!(await send("add_name", { he: $("name-he").value, en: $("name-en").value }))) return;
  $("name-he").value = $("name-en").value = "";
  $("name-en").placeholder = t("nameTo");
  $("name-he").focus();
  $("said").textContent = t("names.added");
};
$("get").onclick = () => (getting ? send("stop_model") : send("get_model", { agreed: $("agree").checked }));
$("agree").onchange = () => ($("get").disabled = !getting && !$("agree").checked);
for (const b of document.querySelectorAll("[data-page]")) b.onclick = () => invoke("open_page", { which: b.dataset.page });
$("grant").onclick = () => invoke("open_accessibility");
$("live").onchange = async () => {
  await invoke("toggle_live");
  setTimeout(refresh, 250);
};
$("correct").onchange = (e) => choose({ correct: e.target.checked });
$("auto").onchange = (e) => choose({ auto: e.target.checked });
$("words").onchange = (e) => choose({ words: Number(e.target.value) });
// WebKit moves the choice the wrong way in a row that runs from right to left.
for (const row of [$("words"), $("tabs")]) row.onkeydown = (e) => {
  const step = { ArrowLeft: 1, ArrowRight: -1 }[e.key];
  if (!step || document.documentElement.dir !== "rtl") return;
  e.preventDefault();
  const all = [...row.querySelectorAll("input")], next = all[all.findIndex((i) => i.checked) + step];
  next?.focus();
  next?.click();
};
// What went wrong belongs to the page where it happened.
$("tabs").onchange = () => ($("error").textContent = "");
$("tone").onchange = (e) => send("save_tone", { tone: e.target.value });
$("pair").onchange = (e) => choose({ pair: e.target.value });
// The target may change with it, when it would be the same language. That is said.
$("mine").onchange = async (e) => {
  cancel();
  const before = $("target").value;
  if (!(await send("save_language", { language: e.target.value })) || $("target").value === before) return;
  moved = `${mine} ${$("target").value}`;
  $("said").textContent = t("mine.target", { name: $("target").selectedOptions[0].text });
  await refresh();
};
$("target").onchange = () => send("save_target", { target: $("target").value });
refresh();
setInterval(refresh, 1500);
