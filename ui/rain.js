// Letters of the languages fishy knows fall behind the title for a few seconds, then stand still.
(() => {
  const LETTERS = "אבגדהוזחטיכלמנסעפצקרשתABCDEFGHKLMNRSTUXYZЖДИЛФЯЩЮسكعقنو0123456789";
  const canvas = document.getElementById("rain"), pen = canvas.getContext("2d");
  const W = 430, H = 92, STEP = 13, scale = devicePixelRatio || 1;
  canvas.width = W * scale;
  canvas.height = H * scale;
  const columns = Array.from({ length: Math.ceil(W / STEP) }, () => ({
    at: -Math.random() * 14, speed: 0.1 + Math.random() * 0.16, size: 4 + Math.random() * 6,
    letters: Array.from({ length: 12 }, pick),
  }));
  function pick() { return LETTERS[(Math.random() * LETTERS.length) | 0]; }
  function draw() {
    pen.setTransform(scale, 0, 0, scale, 0, 0);
    pen.clearRect(0, 0, W, H);
    pen.font = "500 15px Handjet, monospace";
    pen.textAlign = "center";
    columns.forEach((c, x) => c.letters.forEach((letter, y) => {
      const behind = c.at - y;
      if (behind < 0 || behind > c.size) return;
      pen.fillStyle = behind < 1 ? "#c9ffda" : `rgb(63 198 116 / ${0.75 * (1 - behind / c.size)})`;
      pen.fillText(letter, x * STEP + STEP / 2, y * STEP + 11);
    }));
  }
  function move() {
    for (const c of columns) {
      c.at += c.speed;
      if (c.at > 8 + c.size) c.at = -Math.random() * 4;
      if (Math.random() < 0.06) c.letters[(Math.random() * 12) | 0] = pick();
    }
  }
  const ready = document.fonts.load("500 15px Handjet").catch(() => {});
  ready.then(() => {
    for (let i = 0; i < 60; i++) move();
    draw();
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let frames = 150;
    const timer = setInterval(() => {
      move();
      draw();
      if (!--frames) clearInterval(timer);
    }, 40);
  });
})();
