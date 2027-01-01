const $ = (id) => document.getElementById(id);
const card = $("card"), text = $("text"), hint = $("hint");

const NOTES = {
  tooLong: "הקטע ארוך מדי. סמנו חלק ממנו.",
  engineMissing: "מנוע התרגום לא פועל.",
  engineFailed: "התרגום נכשל. המשיכו לכתוב כדי לנסות שוב.",
  readOnly: "זה טקסט לקריאה בלבד.",
  fieldChanged: "הטקסט השתנה, ולכן לא הוחלף כלום.",
  nothingReady: "התרגום עוד לא מוכן.",
  checkFacts: "בדקו ימים, סכומים ומספרים",
  codeChanged: "קוד או קישור השתנה בתרגום, אי אפשר להחליף.",
  checkName: "בדקו את השם",
  unsure: "לא בטוח שההחלפה הצליחה. בדקו את הטקסט.",
  fixNothing: "לא מצאתי כאן מילים בשפת מקלדת לא נכונה.",
  fixCode: "זה נראה כמו קוד, ולכן לא תיקנתי.",
  writeFailed: "לא הצלחתי להחליף את הטקסט בתוכנה הזאת.",
};

function show(s) {
  settle();
  card.dataset.phase = s.phase;
  // A screen reader waits for the finished translation.
  card.setAttribute("aria-busy", s.phase === "streaming");
  const note = NOTES[s.note];
  // While the next translation is on its way the last one stays, dimmed, so nothing jumps.
  if (s.phase !== "streaming") shown = "";
  if (s.phase === "failed") text.textContent = note;
  else if (s.text && s.phase === "streaming" && !still.matches) stream(s.text);
  else if (s.text) write(s.text, s.phase === "ready" || s.phase === "replaced" ? s.mark : null);
  else if (s.fresh) text.textContent = "";
  text.dir = s.phase === "failed" || s.rtl ? "rtl" : "ltr";
  hint.replaceChildren();
  if (s.phase === "replaced") hint.textContent = "הוחלף";
  else if (note && s.phase !== "failed") {
    const warn = document.createElement("b");
    warn.textContent = note;
    hint.append(warn, " ");
  }
  // A doubtful translation can still be approved, so the note does not hide the shortcut.
  if (s.phase === "ready" && s.replaceable) {
    const key = document.createElement("kbd");
    key.textContent = s.approve;
    hint.append(key);
  }
  if (s.phase === "streaming") text.scrollTop = text.scrollHeight;
  resize();
}

/// The doubtful name gets a dotted line under it.
function write(all, mark) {
  if (!mark) return void (text.textContent = all);
  const [at, length] = mark, name = document.createElement("span");
  name.className = "doubt";
  name.textContent = all.slice(at, at + length);
  text.replaceChildren(all.slice(0, at), name, all.slice(at + length));
}

// Each new letter flickers through a few signs before it settles. The real letter is in the page from
// the start, so the card gets its final size at once and nothing is delayed.
const still = matchMedia("(prefers-reduced-motion: reduce)"), SIGNS = "01<>=+*:/|7i";
let shown = "", ticking = 0;
function stream(all) {
  let same = 0;
  while (same < shown.length && shown[same] === all[same]) same++;
  // Only the newest letters flicker, and never letters that join, such as Arabic.
  const from = Math.max(same, all.length - 6), tail = all.slice(from);
  shown = all;
  if (!tail.trim() || /[\u0300-\u036f\u0600-\u06ff\ud800-\udfff]/.test(tail)) return void (text.textContent = all);
  const cells = [...tail].map((letter) => {
    const cell = document.createElement("span");
    cell.textContent = letter;
    if (letter.trim()) cell.className = "code";
    return cell;
  });
  const roll = () => cells.forEach((c) => (c.dataset.sign = SIGNS[(Math.random() * SIGNS.length) | 0]));
  text.replaceChildren(all.slice(0, from), ...cells);
  roll();
  let left = 4;
  ticking = setInterval(() => (--left ? roll() : settle()), 45);
}
/// Puts the plain text back in place of the flickering letters.
function settle() {
  if (!ticking) return;
  clearInterval(ticking);
  ticking = 0;
  text.textContent = shown;
}

let last = "";
function resize() {
  // The card is as wide as its text, up to 320 px, whatever the window's current size is.
  const box = card.getBoundingClientRect(), width = Math.ceil(box.width), height = Math.ceil(box.height);
  if (last !== (last = `${width}x${height}`)) window.__TAURI__?.core.invoke("panel_size", { width, height });
}

window.__TAURI__?.event.listen("state", (e) => show(e.payload));
window.showState = show;
