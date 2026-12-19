"use strict";
(() => {
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  let button;
  let tx,
    ty,
    x,
    y,
    frame = 0,
    last = 0;
  function follow(now) {
    const k = 1 - Math.exp(-Math.min(60, now - last) / 47);
    last = now;
    x += (tx - x) * k;
    y += (ty - y) * k;
    const moving = Math.abs(tx - x) + Math.abs(ty - y) > 0.4;
    if (!moving) {
      x = tx;
      y = ty;
    }
    const rect = button.getBoundingClientRect();
    button.style.backgroundImage = `radial-gradient(circle 62px at ${x - rect.left}px ${y - rect.top}px, #ffe68180, #bba8ff38 55%, transparent)`;
    frame = moving ? requestAnimationFrame(follow) : 0;
  }
  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    button?.style.removeProperty("background-image");
    button = null;
    x = undefined;
  }
  document.addEventListener(
    "pointermove",
    (e) => {
      if (reduce.matches || e.pointerType === "touch") return;
      const target = e.target.closest("button:enabled:not([data-win])");
      if (target !== button) {
        stop();
        button = target;
      }
      if (!button) return;
      tx = e.clientX;
      ty = e.clientY;
      if (x === undefined) {
        x = tx;
        y = ty;
      }
      if (!frame) {
        last = performance.now();
        frame = requestAnimationFrame(follow);
      }
    },
    { passive: true },
  );
  document.addEventListener("pointerout", (e) => {
    if (button && !button.contains(e.relatedTarget)) stop();
  });
  document.addEventListener("scroll", stop, true);
  document.documentElement.addEventListener("pointerleave", stop);
  window.addEventListener("blur", stop);
  document.addEventListener("visibilitychange", stop);
  reduce.addEventListener("change", stop);
})();
