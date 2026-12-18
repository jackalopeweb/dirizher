"use strict";
(() => {
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  const light = document.createElement("div");
  light.ariaHidden = "true";
  light.id = "cursorGlow";
  light.style.cssText =
    "position:fixed;inset:0 auto auto 0;width:164px;height:164px;pointer-events:none;z-index:1100;opacity:0;transition:opacity .24s;background:radial-gradient(circle,#fff6c65e 0%,#ffe39a40 22%,#a49aff26 45%,transparent 71%);border-radius:50%";
  document.body.append(light);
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
    light.style.transform = "translate3d(" + (x - 82) + "px," + (y - 82) + "px,0)";
    frame = moving ? requestAnimationFrame(follow) : 0;
  }
  function stop() {
    cancelAnimationFrame(frame);
    frame = 0;
    light.style.opacity = "0";
    x = undefined;
  }
  document.addEventListener(
    "pointermove",
    (e) => {
      if (reduce.matches || e.pointerType === "touch") return;
      tx = e.clientX;
      ty = e.clientY;
      if (x === undefined) {
        x = tx;
        y = ty;
        light.style.opacity = "1";
      }
      if (!frame) {
        last = performance.now();
        frame = requestAnimationFrame(follow);
      }
    },
    { passive: true },
  );
  document.documentElement.addEventListener("pointerleave", stop);
  window.addEventListener("blur", stop);
  document.addEventListener("visibilitychange", stop);
  reduce.addEventListener("change", stop);
})();
