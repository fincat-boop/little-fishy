"""Installs the built app and uses it like a person would: real windows, real keys, the real model.
Takes over the mouse and keyboard, so it is for a build machine. Leaves pictures and results in check/."""
import ctypes, ctypes.wintypes, glob, json, os, subprocess, sys, tempfile, threading, time, traceback, urllib.request
import psutil
import uiautomation as ui
from PIL import ImageGrab

OUT = os.path.abspath("check")
os.makedirs(OUT, exist_ok=True)
user = ctypes.windll.user32
sys.stdout.reconfigure(encoding="utf-8")
ctypes.windll.shcore.SetProcessDpiAwareness(2)
APP = None
results, started = [], time.time()
NAMES = ("fishy", "little fishy")


def note(what, ok, more=""):
    results.append({"what": what, "ok": bool(ok), "more": str(more)})
    print(("ok   " if ok else "FAIL ") + what, more, flush=True)


def picture(name):
    ImageGrab.grab(all_screens=True).save(f"{OUT}/{len(os.listdir(OUT)):02}-{name}.png")


def until(f, seconds=10, every=0.1):
    end = time.time() + seconds
    while time.time() < end:
        try:
            got = f()
        except Exception:
            got = None
        if got:
            return got
        time.sleep(every)


def key(vk, down=None):
    for up in ([0, 2] if down is None else [0 if down else 2]):
        user.keybd_event(vk, user.MapVirtualKeyW(vk, 0), up, 0)
        time.sleep(0.02)


def combo(*vks):
    for v in vks:
        key(v, True)
    for v in reversed(vks):
        key(v, False)


CTRL, ALT, SHIFT, SPACE, ESC = 0x11, 0x12, 0x10, 0x20, 0x1B


def write(text):
    """Characters, whatever the keyboard layout is."""
    for c in text:
        units = c.encode("utf-16-le")
        for i in range(0, len(units), 2):
            key(0x0D) if c == "\n" else ui.SendUnicodeChar(chr(int.from_bytes(units[i:i + 2], "little")))
        time.sleep(0.01)


def press(keys):
    """Keys by their place on a US keyboard, as a person with the wrong layout presses them."""
    for c in keys:
        vk = {" ": SPACE, ",": 0xBC, ".": 0xBE, ";": 0xBA, "/": 0xBF, "'": 0xDE}.get(c, ord(c.upper()))
        key(vk)
        time.sleep(0.03)


def app_windows():
    found = []
    def one(h, _):
        pid = ctypes.c_ulong()
        user.GetWindowThreadProcessId(h, ctypes.byref(pid))
        name = ctypes.create_unicode_buffer(200)
        user.GetWindowTextW(h, name, 200)
        if user.IsWindowVisible(h) and pid.value == APP.pid and name.value in NAMES:
            r = ctypes.wintypes.RECT()
            user.GetWindowRect(h, ctypes.byref(r))
            found.append((h, r.right - r.left, r.bottom - r.top, r.left, r.top))
        return True
    user.EnumWindows(ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)(one), 0)
    return found


def panel():
    return next((w for w in app_windows() if w[1] < 700 and w[2] < 600), None)


def words(window):
    """All the text that the page in a window shows."""
    def walk(c, depth=0):
        if depth > 14:
            return []
        own = [c.Name] if c.ControlTypeName == "TextControl" and c.Name else []
        return own + [t for x in c.GetChildren() for t in walk(x, depth + 1)]
    return " ".join(walk(ui.ControlFromHandle(window)))


def engine_runs():
    return b"llama-server.exe" in subprocess.run(["tasklist"], capture_output=True).stdout


def clipboard(text=None):
    if text is not None:
        ui.SetClipboardText(text)
    return ui.GetClipboardText()


def by_id(window, name, depth=25):
    return ui.ControlFromHandle(window).Control(searchDepth=depth, AutomationId=name)


def click(c):
    """With the real mouse."""
    b = c.BoundingRectangle
    user.SetCursorPos((b.left + b.right) // 2, (b.top + b.bottom) // 2)
    time.sleep(0.2)
    user.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.05)
    user.mouse_event(4, 0, 0, 0, 0)


PAGE = """<!DOCTYPE html><meta charset=utf-8><title>fishy check page</title><style>*{font:18px sans-serif}textarea,[contenteditable],input{display:block;width:600px;min-height:90px;border:1px solid;margin:12px}</style>
<textarea id=area aria-label=area></textarea>
<div id=rich contenteditable role=textbox aria-multiline=true aria-label=rich></div>
<input id=secret type=password aria-label=secret>"""
# A program of its own: in PowerShell's process the fields count as a terminal, where the app keeps quiet.
FORM = """Add-Type -ReferencedAssemblies System.Windows.Forms -OutputType WindowsApplication -OutputAssembly fishy-form.exe -TypeDefinition '
using System.Windows.Forms;
class F { [System.STAThread] static void Main() {
  var f = new Form { Text = "fishy check form", Width = 700, Height = 420, StartPosition = FormStartPosition.CenterScreen };
  f.Controls.Add(new RichTextBox { Name = "rtf", Dock = DockStyle.Fill });
  f.Controls.Add(new TextBox { Name = "plain", Multiline = true, Dock = DockStyle.Top, Height = 150 });
  Application.Run(f);
} }'"""


def text_of(c):
    p = c.GetPattern(ui.PatternId.TextPattern)
    if not p:
        size = user.SendMessageW(c.NativeWindowHandle, 0x0E, 0, 0) + 1
        out = ctypes.create_unicode_buffer(size)
        user.SendMessageW(c.NativeWindowHandle, 0x0D, size, out)
        return out.value.replace("\r\n", "\n").replace("\r", "\n").rstrip("\n")
    return p.DocumentRange.GetText(-1).replace("\r\n", "\n").replace("\r", "\n").replace("\xa0", " ").rstrip("\n")


def front_title():
    return ui.GetForegroundControl().Name


def start_in(c):
    """Puts the keyboard in a field and empties it."""
    c.GetTopLevelControl().SetActive()
    c.SetFocus()
    time.sleep(0.3)
    combo(CTRL, ord("A"))
    if "edit" in c.ClassName.lower():
        # Ctrl+A does nothing in an old text box of several lines.
        user.SendMessageW(c.NativeWindowHandle, 0xB1, 0, -1)
    key(0x2E)
    time.sleep(0.3)


def translated(seconds=90):
    """The panel, once its translation is finished: then it names the replace shortcut. For a moment it may still hold the
    translation of the field before."""
    def look():
        p = panel()
        t = p and words(p[0])
        return t if t and "Ctrl" in t and t != translated.last else None
    t = translated.last = until(look, seconds)
    time.sleep(0.6)
    return t


translated.last = None


def one_field(name, c, source, keep=None):
    start_in(c)
    write(source)
    began = time.time()
    shown = translated()
    note(f"{name}: translation", shown, f"{time.time() - began:.1f}s {shown!r}")
    picture(name)
    if not shown:
        return
    clipboard("KEEP ME")
    front = user.GetForegroundWindow()
    combo(CTRL, ALT, ord("R"))
    done = until(lambda: "?" in text_of(c) and not any("א" <= x <= "ת" for x in text_of(c).split("\n")[-1]) and text_of(c), 6)
    note(f"{name}: replaced", done, repr(text_of(c)))
    if keep:
        note(f"{name}: the line above stays", text_of(c).startswith(keep))
    time.sleep(0.5)
    note(f"{name}: clipboard back", clipboard() == "KEEP ME", repr(clipboard()))
    note(f"{name}: same window in front", user.GetForegroundWindow() == front)
    picture(name + "-replaced")
    combo(CTRL, ord("Z"))
    time.sleep(0.5)
    note(f"{name}: the app's own undo", source.split("\n")[-1] in text_of(c), repr(text_of(c)))


outside = set()


def watch():
    """Every connection of the app and of all it started that leaves this computer, except the download of the model."""
    while True:
        try:
            for p in [psutil.Process(APP.pid), *psutil.Process(APP.pid).children(recursive=True)] if APP else []:
                for c in p.net_connections("inet"):
                    if c.raddr and not c.raddr.ip.startswith(("127.", "::1")):
                        outside.add((p.name(), c.raddr.ip, c.raddr.port))
        except psutil.Error:
            pass
        time.sleep(0.2)


def stage(f):
    try:
        f()
    except Exception:
        note(f.__name__, False, traceback.format_exc()[-900:])
        picture(f.__name__ + "-error")


def install():
    global APP
    setup = glob.glob("target/x86_64-pc-windows-msvc/release/bundle/nsis/*.exe")[0]
    subprocess.run([setup, "/S"], check=True, timeout=120)
    home = next(d for d in (os.path.expandvars(rf"%LOCALAPPDATA%\{n}") for n in NAMES) if os.path.isdir(d))
    exe = next(e for e in glob.glob(home + r"\*.exe") if "uninst" not in e.lower())
    note("installed", True, exe)
    saved = '{ "language": "he", "target": "en", "tone": "casual", "words": 2 }'
    for name, more in (("he", ["--answer", "he"]), ("en", ["--answer", "en"]), ("close", ["--answer", "close"]), ("all", [])):
        d = tempfile.mkdtemp()
        if not more:
            open(d + "/settings.json", "w").write(saved)
        got = subprocess.run([exe, "--start-check", d, *more], capture_output=True, timeout=120)
        note(f"start check, {name}", got.returncode == 0, got.stdout.decode(errors="replace").strip())
    APP = subprocess.Popen([exe])
    first = until(app_windows, 30)
    note("opens its first window", first, first)
    time.sleep(2)
    picture("welcome")
    click(ui.ControlFromHandle(first[0][0]).ButtonControl(Name="עברית"))
    note("then the settings", until(lambda: app_windows() and app_windows()[0][0] != first[0][0], 10), app_windows())
    note("still runs", APP.poll() is None, APP.poll())
    note("the page is drawn", until(lambda: len(words(app_windows()[0][0])) > 60, 20))
    picture("settings")


def model():
    w = app_windows()[0][0]
    by_id(w, "agree").GetPattern(ui.PatternId.TogglePattern).Toggle()
    time.sleep(0.5)
    by_id(w, "get").GetPattern(ui.PatternId.InvokePattern).Invoke()
    time.sleep(5)
    picture("download")
    began = time.time()
    note("model arrives and the engine starts", until(engine_runs, 900, 2), f"{time.time() - began:.0f}s")
    time.sleep(8)
    for tab in ("fix", "keys", "names", "more", "live"):
        by_id(w, "tab-" + tab).GetPattern(ui.PatternId.SelectionItemPattern).Select()
        time.sleep(0.5)
        picture("tab-" + tab)


def second_start():
    user.PostMessageW(app_windows()[0][0], 0x10, 0, 0)
    note("closing the window leaves the app", until(lambda: not app_windows(), 5) and APP.poll() is None)
    subprocess.run([APP.args[0]], timeout=10)
    began = time.time()
    note("starting it again opens the settings", until(app_windows, 20), f"{time.time() - began:.1f}s")
    user.PostMessageW(app_windows()[0][0], 0x10, 0, 0)
    time.sleep(1)


def form():
    global FORMS
    open("fishy-form.ps1", "w").write(FORM)
    subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "fishy-form.ps1"], check=True, timeout=60)
    FORMS = subprocess.Popen([os.path.abspath("fishy-form.exe")])
    w = ui.WindowControl(searchDepth=1, Name="fishy check form")
    assert w.Exists(30)
    combo(CTRL, ALT, ord("T"))
    one_field("edit", w.Control(AutomationId="plain"), "שלום דנה,\nמתי נוח לך לדבר מחר?", "שלום דנה,\n")
    one_field("richedit", w.Control(AutomationId="rtf"), "היי 😀 אפשר לקבל את הקובץ עד יום שלישי?")


def web():
    path = os.path.abspath("check-page.html")
    open(path, "w", encoding="utf-8").write(PAGE)
    edge = os.path.expandvars(r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe")
    subprocess.Popen([edge, "--no-first-run", f"--user-data-dir={os.environ['TEMP']}\\fishy-edge", "--app=file:///" + path.replace("\\", "/")])
    w = ui.Control(searchDepth=1, SubName="fishy check page")
    assert w.Exists(40)
    time.sleep(3)
    one_field("web-area", w.Control(AutomationId="area"), "היי,\nמתי המשלוח יוצא אלינו?", "היי,\n")
    one_field("web-rich", w.Control(AutomationId="rich"), "אפשר להזיז את הפגישה לארבע?")
    start_in(w.Control(AutomationId="secret"))
    write("סיסמה שלי כאן")
    time.sleep(3)
    note("password: nothing shown", not panel())


def short():
    """The model once made a letter out of a greeting."""
    c = ui.WindowControl(searchDepth=1, Name="fishy check form").Control(AutomationId="plain")
    start_in(c)
    write("היי שלו")
    time.sleep(12)
    p = panel()
    t = words(p[0]) if p else ""
    note("a greeting stays a greeting", len(t) < 60, repr(t))


def the_panel():
    """Dragging, clicking and Escape, none of which may take the keyboard from the app."""
    w = ui.WindowControl(searchDepth=1, Name="fishy check form")
    c = w.Control(AutomationId="plain")
    start_in(c)
    write("נדבר אחר כך?")
    assert translated()
    front, p = user.GetForegroundWindow(), panel()
    x, y = p[3] + p[1] // 2, p[4] + p[2] // 2
    user.SetCursorPos(x, y)
    user.mouse_event(2, 0, 0, 0, 0)
    for i in range(20):
        user.SetCursorPos(x - 10 * i, y + 5 * i)
        time.sleep(0.02)
    user.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.5)
    now = panel()
    note("drag moves the panel", now and abs(now[3] - p[3] + 190) < 12, (p, now))
    note("drag leaves the keyboard", user.GetForegroundWindow() == front)
    picture("dragged")
    key(ESC)
    note("Escape hides it", until(lambda: not panel(), 3))


def layout():
    found = (ctypes.c_void_p * 20)()
    count = user.GetKeyboardLayoutList(20, found)
    print("layouts", [hex(found[i] & 0xFFFFFFFF) for i in range(count)])
    w = ui.WindowControl(searchDepth=1, Name="fishy check form")
    c = w.Control(AutomationId="plain")
    def english():
        # The layout may be Hebrew by now, and then the keys need no correction at all.
        start_in(c)
        user.PostMessageW(c.NativeWindowHandle, 0x50, 0, 0x04090409)
        time.sleep(0.5)
    english()
    press("akuo nv akunl")
    time.sleep(0.5)
    note("layout: typed in the wrong one", text_of(c) == "akuo nv akunl", repr(text_of(c)))
    combo(CTRL, SHIFT, ord("H"))
    note("layout: by shortcut", until(lambda: text_of(c) == "שלום מה שלומך", 5), repr(text_of(c)))
    front = user.GetWindowThreadProcessId(user.GetForegroundWindow(), None)
    count = user.GetKeyboardLayoutList(20, found)
    print("now", hex(user.GetKeyboardLayout(front) & 0xFFFFFFFF), "of", [hex(found[i] & 0xFFFFFFFF) for i in range(count)])
    # The correction gives the clipboard back first.
    time.sleep(1)
    combo(CTRL, ord("Z"))
    note("layout: undo", until(lambda: text_of(c) == "akuo nv akunl", 5), repr(text_of(c)))
    picture("layout-undo")
    if os.environ.get("DICTIONARY") != "true":
        return print("not checked: correcting by itself, which needs the Hebrew dictionary", flush=True)
    english()
    press("akuo nv akunl ")
    note("layout: by itself", until(lambda: text_of(c).strip() == "שלום מה שלומך", 5), repr(text_of(c)))
    picture("layout")


def ends():
    time.sleep(60)
    print("connections", sorted(outside))
    note("the download is seen leaving this computer", any(o[0].lower() == "curl.exe" for o in outside))
    note("nothing else leaves it", all(o[0].lower() == "curl.exe" for o in outside), sorted(o for o in outside if o[0].lower() != "curl.exe"))
    APP.kill()
    note("a crash takes the engine along", until(lambda: not engine_runs(), 5))


def speed():
    """How long the engine takes without a graphics card, with and without keeping the instructions between texts."""
    home = os.path.dirname(APP.args[0])
    model = glob.glob(os.path.expandvars(r"%APPDATA%\local.fishy.translate\models\*.gguf"))[0]
    rules = ("Translate this message from Hebrew to English. It is for a customer or a colleague: clear, polite and warm, in plain everyday English, with no slang. "
             "The Hebrew may have typos and missing punctuation. Keep every detail exactly: who does what, what is asked, things, times and amounts. Do not replace a word "
             "with a vaguer one. Keep names as they are. Add nothing, not even a greeting, and leave nothing out. Give only the translation.\n\n")
    said = ["מתי נוח לך", "מתי נוח לך לדבר מחר", "מתי נוח לך לדבר מחר? אני פנוי אחרי ארבע.", "שלחתי לך את החשבונית אתמול, תוכלי לבדוק שהיא הגיעה?"]
    for name, more in (("as it is", []), ("--swa-full", ["--swa-full"])):
        log = open(f"{OUT}/engine.log", "w")
        p = subprocess.Popen([home + r"\engine\llama-server.exe", "--model", model, "--host", "127.0.0.1", "--port", "18080", "--ctx-size", "4096", "--parallel", "1", "--offline", "--no-slots", "--cache-ram", "0", "--device", "none", *more], stdout=log, stderr=log)
        try:
            health = lambda: urllib.request.urlopen("http://127.0.0.1:18080/health", timeout=2).status == 200
            if not until(health, 90, 0.5):
                note(f"speed, {name}", False, f"ended {p.poll()}: {open(log.name, errors='replace').read()[-1500:]}")
                continue
            for text in said:
                body = {"prompt": f"<start_of_turn>user\n{rules}{text}<end_of_turn>\n<start_of_turn>model\n", "n_predict": 80, "temperature": 0, "cache_prompt": True, "stop": ["<end_of_turn>"]}
                began = time.time()
                got = json.load(urllib.request.urlopen(urllib.request.Request("http://127.0.0.1:18080/completion", json.dumps(body).encode(), {"Content-Type": "application/json"}), timeout=120))
                t = got["timings"]
                note(f"speed, {name}", True, f"{time.time() - began:.1f}s; read {t['prompt_n']} in {t['prompt_ms'] / 1000:.1f}s, wrote {t['predicted_n']} in {t['predicted_ms'] / 1000:.1f}s: {got['content'].strip()!r}")
        finally:
            p.kill()
            p.wait()


threading.Thread(target=watch, daemon=True).start()
for f in (install, model, second_start, form, web, short, the_panel, layout, ends, speed):
    print("==", f.__name__, f"{time.time() - started:.0f}s", flush=True)
    stage(f)
    if f is install and not results[-1]["ok"]:
        break
json.dump(results, open(f"{OUT}/results.json", "w", encoding="utf-8"), ensure_ascii=False, indent=1)
bad = [r["what"] for r in results if not r["ok"]]
print(f"{len(results) - len(bad)} ok, {len(bad)} failed: {bad}")
with open(os.environ.get("GITHUB_STEP_SUMMARY", os.devnull), "a", encoding="utf-8") as f:
    f.write("\n".join(f"- {'ok' if r['ok'] else '**FAILED**'} {r['what']}" for r in results) + "\n")
sys.exit(bool(bad))
