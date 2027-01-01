const $ = (id) => document.getElementById(id);
const invoke = window.__TAURI__?.core.invoke ?? (async () => null);
const NAMES = { toggle: "הפעלת התרגום", approve: "החלפה בתרגום", fix: "תיקון שפה עכשיו", undo: "ביטול תיקון" };
const KEYS = Object.keys(NAMES);
const HELD = { Control: 0, Alt: 1, Shift: 2, Meta: 3 };
const STORED = ["Ctrl", "Alt", "Shift", "Super"];
// "How are you?" in each target language, for the example line.
const SAMPLE = { en: "How are you?", es: "¿Cómo estás?", fr: "Comment ça va ?", ru: "Как дела?", ar: "كيف حالك؟", de: "Wie geht's?", pt: "Como vai?", it: "Come stai?" };
let loaded = false, symbols = ["⌃", "⌥", "⇧", "⌘"];
// The button that is recording, and the key whose release must not press that button again.
let recording = null, spent = null;

async function refresh() {
  const s = await invoke("setup_state");
  if (!s) return;
  $("permission").hidden = s.trusted;
  $("granted").hidden = !s.trusted;
  $("engine").textContent = s.engine ? "פועל" : "לא פועל";
  $("engine").classList.toggle("off", !s.engine);
  $("engine-note").textContent = s.engine ? "" : s.model ? "המודל עוד נטען, או שהטעינה נכשלה." : "המודל עוד לא הותקן. אפשר להוריד אותו למעלה.";
  model(s);
  symbols = s.modifiers;
  KEYS.forEach((id, i) => {
    const [label, spoken] = s.shortcuts[i], warning = $(`${id}-warning`);
    if (warning) warning.textContent = s.warnings?.[i] ?? "";
    if (recording === $(id)) return;
    // New text in the middle of a click would swallow the click.
    if ($(id).textContent !== label) $(id).textContent = label;
    $(id).setAttribute("aria-label", `${NAMES[id]}: ${spoken}. לחצו לשינוי`);
  });
  $("live").checked = s.live;
  correction(s);
  names(s.names);
  teach(s.guess, s.teach);
  if (!loaded) $("target").replaceChildren(...s.languages.map(([code, name]) => new Option(name, code, false, code === s.target)));
  loaded = true;
  $("sample").textContent = SAMPLE[$("target").value] ?? "";
  $("sample").parentElement.hidden = !$("sample").textContent;
  $("tone-row").hidden = $("target").value !== "en";
  const tone = s.tone in TONES ? s.tone : "professional";
  $("tone").querySelector(`[value="${tone}"]`).checked = true;
  $("tone-note").textContent = TONES[tone];
  // A language may carry a third value: a short warning about its quality.
  const [, name, weak] = s.languages.find(([code]) => code === $("target").value) ?? [, "השפה הזאת"];
  $("target-note").textContent = `הודעה ב${name} שתסמנו תופיע בחלונית בעברית.${weak ? ` ${weak}` : ""}`;
}

const gb = (n) => (n / 1e9).toFixed(1);
let getting = false;
function model(s) {
  const { stage, done, total, size, error } = s.install;
  getting = !!stage;
  $("model").hidden = s.model;
  $("model-size").textContent = `${gb(size)}GB`;
  $("terms").hidden = getting;
  $("going").hidden = !getting;
  $("bar").value = total ? done / total : 0;
  $("stage").textContent = { downloading: `יורד: ${gb(done)} מתוך ${gb(total)}GB`, checking: "בודק שהקובץ זהה למקור", preparing: "מכין את המודל לעבודה" }[stage] ?? "";
  if ($("model-error").textContent !== (error ?? "")) $("model-error").textContent = error ?? "";
  $("get").textContent = getting ? "עצירה" : error ? "לנסות שוב" : "להורדה";
  $("get").disabled = !getting && !$("agree").checked;
}

const TONES = { professional: "ברור ואדיב, בלי סלנג. מתאים ללקוחות ולעבודה.", casual: "כמו הודעה לחבר, גם עם סלנג." };
const count = (n) => (n === 1 ? "מילה אחת" : `${n} מילים`);
let chosen = null, paired = "";
function correction(s) {
  const k = s.keyboard, undo = `\u2066${s.shortcuts[3][0]}\u2069`;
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
  const stopped = k.other_running
    ? "כבוי כרגע, כי האפליקציה \"מתקן שפה\" פתוחה והתיקון היה קורה פעמיים. כשתסגרו אותה, הוא יתחיל לפעול כאן."
    : !k.pairs.length
      ? "צריך שתי מקלדות, למשל עברית ואנגלית. מוסיפים אותן בהגדרות המערכת, תחת מקלדת."
      : !k.reliable
        ? "לא פועל, כי במחשב חסר מילון לאחת השפות. התיקון בקיצור כן פועל."
        : "";
  $("auto-note").classList.toggle("stopped", !!stopped && s.correct && s.auto);
  $("auto-note").textContent = stopped || `הטקסט משתנה בלי לשאול, וגם שפת המקלדת מתחלפת. ${undo} מיד אחרי זה מבטל. לא פועל בעורכי קוד, בטרמינל ובשדות סיסמה. המילים האחרונות נשמרות רק בזיכרון.`;
  $("fix-note").textContent = s.correct ? "את הטקסט המסומן, או את הפסקה שהסמן בה." : "לא פועל כשתיקון שפת המקלדת כבוי.";
  $("words-note").textContent = s.words === 1
    ? "מתקן כבר אחרי מילה אחת בשפה הלא נכונה. הכי מהיר, אבל עלול לטעות בקיצורים ובשמות."
    : `מתקן אחרי ${count(s.words)} ברצף בשפה הלא נכונה. פחות מילים: מהיר יותר, וטועה יותר.`;
  $("pair-row").hidden = k.pairs.length < 2;
  if (paired !== (paired = JSON.stringify(k.pairs))) $("pair").replaceChildren(...k.pairs.map(([id, name]) => new Option(name, id)));
  $("pair").value = k.pair;
}
const choose = (change) => send("save_correction", { ...chosen, ...change });

let listed = "", offered = "";
function names(all) {
  if (listed === (listed = JSON.stringify(all))) return;
  $("names").replaceChildren(...all.map(([he, en]) => {
    const row = document.createElement("li"), a = document.createElement("span"), b = document.createElement("span"), out = document.createElement("button");
    a.textContent = he;
    b.textContent = en;
    b.dir = "ltr";
    b.style.textAlign = "right";
    out.className = "quiet";
    out.textContent = "הסרה";
    out.setAttribute("aria-label", `הסרת השם ${he}`);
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
    $("name-en").placeholder = guess[1] ? `\u2067במקום ${guess[1]}\u2069` : "בתרגום";
  }
  if (!asked) return;
  $("name-form").scrollIntoView({ block: "center" });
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
  button.setAttribute("aria-label", `${NAMES[button.id]}: לחצו על המקשים`);
  $("said").textContent = "לחצו על המקשים. Escape מבטל.";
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
  recording.textContent = on.length ? on.map((i) => symbols[i]).join(symbols[0].length > 1 ? "+" : "") : "לחצו על המקשים";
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
  $("name-en").placeholder = "בתרגום";
  $("name-he").focus();
  $("said").textContent = "השם נוסף";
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
$("words").onkeydown = (e) => {
  const words = chosen.words + ({ ArrowLeft: 1, ArrowRight: -1 }[e.key] ?? 0);
  if (words === chosen.words) return;
  e.preventDefault();
  if (words < 1 || words > 6) return;
  $("words").querySelector(`[value="${words}"]`).focus();
  choose({ words });
};
$("tone").onchange = (e) => send("save_tone", { tone: e.target.value });
$("pair").onchange = (e) => choose({ pair: e.target.value });
$("target").onchange = () => send("save_target", { target: $("target").value });
refresh();
setInterval(refresh, 1500);
