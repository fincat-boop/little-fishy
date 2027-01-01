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
  card.dataset.phase = s.phase;
  const note = NOTES[s.note];
  // While the next translation is on its way the last one stays, dimmed, so nothing jumps.
  if (s.phase === "failed") text.textContent = note;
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

let last = "";
function resize() {
  // The card is as wide as its text, up to 320 px, whatever the window's current size is.
  const box = card.getBoundingClientRect(), width = Math.ceil(box.width), height = Math.ceil(box.height);
  if (last !== (last = `${width}x${height}`)) window.__TAURI__?.core.invoke("panel_size", { width, height });
}

window.__TAURI__?.event.listen("state", (e) => show(e.payload));
window.showState = show;
