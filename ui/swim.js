// The logo fish, drawn again on every frame so that its body follows the way it swam and its tail beats.
// Plain geometry, no page access: swimmer(w) is a fish in a window w wide; step(seconds, mouse) moves it, pose() gives the strokes.
const SCALE = 0.82, BEAT = 58, WAVE = 120, TURN = 28, TOP = 46, LOW = 94, SIDE = 48;
function swimmer(w) {
  let x = -4, y = TOP, way = 0, speed = 330, s = 0, lap = 0, gone = false;
  // Where the head has been, newest last: [distance, x, y, direction]. Starts as a straight line from outside the window.
  const trail = [[-120, x - 120, y, 0], [0, x, y, 0]];
  const within = (v, a, b) => Math.min(b, Math.max(a, v));
  function step(time, mouse) {
    for (let left = Math.min(time, 0.05); left > 0; left -= 0.008) {
      const dt = Math.min(left, 0.008);
      let want = 900;
      if (!gone) {
        // With no mouse to follow, it chases a point that goes round a wide figure of eight.
        lap += 0.62 * dt;
        // It stays above the words and the buttons, also when the mouse is on them.
        const tx = mouse ? within(mouse[0], SIDE, w - SIDE) : w / 2 + (w / 2 - SIDE - 12) * Math.sin(lap + 0.6);
        const ty = mouse ? within(mouse[1], TOP, LOW) : (TOP + LOW) / 2 - ((LOW - TOP) / 2) * Math.sin(2 * (lap + 0.6));
        const far = Math.hypot(tx - x, ty - y), off = Math.atan2(ty - y, tx - x) - way;
        const turn = Math.atan2(Math.sin(off), Math.cos(off)), most = (speed / TURN) * dt;
        way += within(turn * 7 * dt, -most, most);
        want = mouse ? within(60 + 2.2 * far, 80, 340) : within(40 + 1.1 * far, 70, 150);
      }
      speed += (want - speed) * Math.min(1, dt * (gone ? 12 : 3));
      x += Math.cos(way) * speed * dt;
      y += Math.sin(way) * speed * dt;
      s += speed * dt;
      trail.push([s, x, y, way]);
    }
    while (trail.length > 2 && trail[1][0] < s - 120) trail.shift();
  }
  function at(d) {
    let a = 0, b = trail.length - 1;
    while (b - a > 1) { const m = (a + b) >> 1; trail[m][0] <= d ? (a = m) : (b = m); }
    const p = trail[a], q = trail[b], k = (d - p[0]) / (q[0] - p[0] || 1), turn = p[3] + (q[3] - p[3]) * k;
    return [p[1] + (q[1] - p[1]) * k, p[2] + (q[2] - p[2]) * k, Math.cos(turn), Math.sin(turn)];
  }
  function pose() {
    const put = (u, v) => {
      const back = (110 - u) * SCALE, [px, py, cx, cy] = at(s - back), tail = (110 - u) / 105;
      const side = (v - 20) * SCALE + (1 + 7 * tail * tail) * Math.sin(2 * Math.PI * (s / BEAT - back / WAVE));
      return [px - cy * side, py + cx * side];
    };
    const draw = (f, n = 8) => Array.from({ length: n + 1 }, (_, i) => put(...f(i / n)).map((v) => v.toFixed(2)).join(" "));
    const line = (x0, y0, x1, y1) => draw((k) => [x0 + (x1 - x0) * k, y0 + (y1 - y0) * k]);
    const strokes = [line(5, 9, 31, 31), line(31, 9, 5, 31), ...[44, 57, 70].map((u) => draw((k) => [u - 5 * (1 - (2 * k - 1) ** 2), 6 + 28 * k])), [...line(96, 9, 110, 20), ...line(110, 20, 96, 31)]];
    const [ex, ey] = put(84, 20);
    return { d: strokes.map((p) => "M" + p.join("L")).join(""), eye: [ex.toFixed(2), ey.toFixed(2)], head: [x, y] };
  }
  return { step, pose, leave: () => { gone = true; }, stay: () => { gone = false; },
    // Still, in the middle: for people who asked for less motion.
    rest: () => { x = w / 2 + 45; y = TOP; way = 0; s = 0; trail.splice(0, Infinity, [-120, x - 120, y, 0], [0, x, y, 0]); } };
}
// The mouse counts while it is in the window and moved in the last three seconds; then the fish goes its own way.
const LINGER = 3000;
