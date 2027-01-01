const invoke = window.__TAURI__?.core.invoke ?? (async () => null);
const svg = document.getElementById("fish"), [body, eye] = svg.children, fish = swimmer(innerWidth);
const calm = matchMedia("(prefers-reduced-motion: reduce)");
let before = performance.now(), mouse = null, moved = -Infinity;
addEventListener("mousemove", (e) => { mouse = [e.clientX, e.clientY]; moved = performance.now(); });
document.documentElement.addEventListener("mouseleave", () => { mouse = null; });
function frame(now) {
  if (calm.matches) fish.rest();
  else fish.step(Math.max(0, now - before) / 1000, now - moved < LINGER ? mouse : null);
  before = now;
  const p = fish.pose();
  body.setAttribute("d", p.d);
  eye.setAttribute("cx", p.eye[0]);
  eye.setAttribute("cy", p.eye[1]);
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);

const buttons = [...document.querySelectorAll("[data-mine]")], error = document.getElementById("error");
for (const button of buttons) button.onclick = async () => {
  for (const b of buttons) b.disabled = true;
  button.classList.add("on");
  error.textContent = "";
  try {
    await invoke("choose_language", { language: button.dataset.mine });
    if (!calm.matches) {
      fish.leave();
      await new Promise((done) => setTimeout(done, 500));
    }
    // The app closes this window and opens the settings.
    await invoke("welcome_done");
  } catch (e) {
    error.textContent = typeof e === "string" ? e : e?.message ?? String(e);
    button.classList.remove("on");
    for (const b of buttons) b.disabled = false;
    fish.stay();
  }
};
