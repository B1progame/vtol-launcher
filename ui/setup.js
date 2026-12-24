/* Setup window. In a plain browser it shows the install step with stand-in values. */
(() => {
  const $ = (id) => document.getElementById(id);
  const call = window.__TAURI__
    ? window.__TAURI__.core.invoke
    : async (cmd) => (cmd === "setup_info" ? { uninstall: false, version: "0.2.0", steam: "replaced", installed: false, folder: "" } : "");
  const show = (id) => ["choose", "remove", "work", "done"].forEach((s) => { $(s).hidden = s !== id; });
  let busy = false, removed = false;

  const close = () => { if (!busy) call("setup_close", { removeFiles: removed }); };
  const fail = (e, back) => { busy = false; show(back); $("error").textContent = String(e); $("error").hidden = false; };

  async function run(title, command, args, back, doneTitle, doneText) {
    busy = true; $("error").hidden = true; $("work-title").textContent = title; show("work");
    try {
      const note = await call(command, args);
      busy = false;
      $("done-title").textContent = doneTitle;
      $("done-text").textContent = note || doneText;
      show("done");
      return true;
    } catch (e) { fail(e, back); return false; }
  }

  $("go").addEventListener("click", async () => {
    const replaceSteam = document.querySelector("input[name=mode]:checked").value === "replace";
    const ok = await run("Installing", "setup_install", { replaceSteam, desktop: $("desktop").checked }, "choose",
      "Ready to fly", replaceSteam ? "Play on VTOL VR Mod Loader in Steam now opens VTOL Launcher." : "Find VTOL Launcher in the Start menu.");
    $("start").hidden = !ok;
    if (ok) $("start").focus();
  });
  $("drop").addEventListener("click", async () => {
    removed = await run("Uninstalling", "setup_uninstall", {}, "remove", "VTOL Launcher was removed", "Steam's Mod Manager is back to its original.");
  });
  $("start").addEventListener("click", () => call("setup_launch").catch((e) => fail(e, "done")));
  for (const id of ["x", "close", "keep"]) $(id).addEventListener("click", close);
  addEventListener("keydown", (e) => { if (e.key === "Escape") close(); });

  call("setup_info").then((info) => {
    $("ver").textContent = "Version " + info.version + ", free and open source (GPL-3.0)";
    if (info.uninstall) return show("remove");
    const radios = document.querySelectorAll("input[name=mode]");
    radios[info.steam === "replaced" ? 1 : 0].checked = true;
    if (info.steam === "missing") {
      radios[1].disabled = true;
      radios[1].closest(".choice").querySelector("span").textContent = "VTOL VR Mod Loader was not found in Steam, so there is nothing to replace.";
    }
    if (info.installed) { $("go").textContent = "Update"; document.querySelector("#choose h1").textContent = "Update VTOL Launcher"; }
    show("choose");
  }).catch((e) => fail(e, "choose"));
})();
