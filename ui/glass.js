/* Progress screen while Steam starts the game. It mirrors the real launch status. */
(() => {
  const el = (tag, cls, text) => { const n = document.createElement(tag); if (cls) n.className = cls; if (text) n.textContent = text; return n; };
  let takeoff = null;
  function close() {
    if (!takeoff) return;
    takeoff.watch.disconnect();
    removeEventListener("keydown", takeoff.key);
    takeoff.node.remove();
    takeoff = null;
  }
  function open(modded) {
    close();
    const node = el("div", "takeoff");
    node.setAttribute("role", "status");
    const title = el("h2", "", modded ? "Starting with mods" : "Starting without mods");
    const status = el("p");
    const hide = el("button", "btn secondary", "Hide");
    hide.addEventListener("click", close);
    node.append(el("div", "spinner"), title, status, hide);
    document.body.append(node);
    const source = document.getElementById("play-msg");
    const mirror = () => {
      status.textContent = source.textContent;
      if (source.classList.contains("fail")) { title.textContent = "VTOL VR did not start"; node.classList.add("done"); }
    };
    const watch = new MutationObserver(mirror);
    watch.observe(source, { childList: true, characterData: true, subtree: true, attributes: true });
    const key = (e) => { if (e.key === "Escape") close(); };
    addEventListener("keydown", key);
    takeoff = { node, watch, key, title };
    mirror();
    hide.focus();
  }

  const realPlay = window.play;
  window.play = (modded) => { open(modded); return realPlay(modded); };

  window.__TAURI__?.event?.listen("game-state", (ev) => {
    if (ev.payload.game && takeoff) {
      takeoff.node.classList.add("done");
      takeoff.title.textContent = "VTOL VR is running";
      setTimeout(close, 1000);
    }
  });
})();
