// Preview-only stand-in so the UI can be opened in a plain browser. Does nothing inside Tauri.
if (!window.__TAURI__) {
  const G = "C:\\Program Files (x86)\\Steam\\steamapps\\common\\VTOL VR";
  const checks = [
    { id: "steam", label: "Steam client", state: "ok", detail: "Running" },
    { id: "game", label: "VTOL VR", state: "ok", detail: G },
    { id: "loader", label: "VTOL VR Mod Loader", state: "ok", detail: G + " Mod Loader" },
    { id: "queries", label: "SteamQueries helper", state: "ok", detail: "Present" },
    { id: "winhttp", label: "Doorstop loader (winhttp.dll)", state: "warn", detail: "Differs from the Mod Loader's copy." },
    { id: "doorstop", label: "Doorstop config", state: "ok", detail: "Points to the installed Mod Loader" },
    { id: "pathfile", label: "modloaderpath.txt", state: "fail", detail: "Points to the wrong folder" },
    { id: "los", label: "Load on Start settings", state: "ok", detail: "Found" },
  ];
  const names = ["2000lb Bombs", "A-10C RWR/MWS", "A-10D Warthog", "A320 GPWS", "Admiral Kuznetsov Aircraft Carrier", "AG radar for fixed wing aircraft", "AH-6 Little Bird", "AH-6 Rotational Stick", "Aircraft Damage Systems", "Aircraft Speed Boost", "Ammo Cook Off", "AQ-39 Attack Drone"];
  const mods = names.map((n, i) => ({ id: String(3324865001 + i * 90917), name: n, source: i === 3 ? "local" : "workshop", enabled: i % 3 !== 1, allowed: i !== 5, dll: n.replace(/\W/g, "") + ".dll", description: "Adds " + n + " to the game.\n\nSupports all aircraft.", updated: 1740500000 + i * 86400, deps: i === 4 ? ["3302037511"] : [] }));
  let profiles = [{ id: "p1", name: "Dogfight night", notes: "Everything for the squad server", icon: "plane", created: 1, last_used: 1765400000, workshop: ["1", "2"], local: [] }];
  let backups = [
    { name: "snapshot-1.json", kind: "manual", created: 1765450000, enabled: 49, size: 18200 },
    { name: "Load on Start.1.json", kind: "auto", created: 1765440000, enabled: 48, size: 18000 },
  ];
  const log = ["C:\\Users\\me\\AppData\\Roaming\\VTOL Launcher\\logs\\app-1.log", "(last written 0 min ago)", "", "[2026-12-11 16:50:51] [INFO] Launcher started", "[2026-12-11 16:50:52] [INFO] Launch requested: modded / steamvr", "[2026-12-11 16:50:53] [WARN] Steam was not running, starting it", "[2026-12-11 16:50:58] [ERROR] Could not read Load on Start", "[2026-12-11 16:51:02] [INFO] Asked Steam to start VTOL VR (modded)."].join("\n");
  window.__TAURI__ = {
    core: {
      invoke: async (cmd, a) => {
        await new Promise((r) => setTimeout(r, 70));
        switch (cmd) {
          case "diagnose": return checks;
          case "get_state": return { game: G, loader: G + " Mod Loader", steam_exe: "C:\\Program Files (x86)\\Steam\\steam.exe", load_on_start: "...\\3018410\\remote\\Load on Start" };
          case "app_info": return { version: "0.1.0", data: "C:\\Users\\me\\AppData\\Roaming\\VTOL Launcher" };
          case "list_mods": return mods;
          case "missing_mods": return [];
          case "mod_preview": return null;
          case "mod_size": return 4640000;
          case "workshop_details": return Object.fromEntries((a.ids||[]).map((id)=>[id,{id,title:"Mock "+id,preview_url:"",description:"Adds a day/night cycle and realistic weather patterns based on historical weather data. ".repeat(12),creator:"1",subscriptions:1234,updated:1790000000,file_size:15200000,missing:false}]));
          case "update_profile": return {id:a.id,name:a.name};
          case "unsubscribe_mods": return a.ids;
          case "check_update": return window.__update || null;
          case "install_update": return window.__update?.version || "0.0.0";
          case "steam_version": return window.__ver || "original";
          case "set_steam_version": window.__ver = a.replace ? "replaced" : "original"; return null;
          case "steam_user_name": return "MockAuthor";
          case "create_profile_ids": return {id:"px",name:a.name};
          case "load_servers": return {steam_running:true,status:"Found 3 public joinable server(s).",servers:[
            {lobby_id:"1",name:"1154's lobby",creator_name:"1154",creator_steam_id:"1",scenario_name:"DEAD Islands",current_players:2,max_players:3,is_modded:true,is_password_protected:false,is_dedicated:false,thumb:"",requirements:[{workshop_id:"1",title:"x"}]},
            {lobby_id:"2",name:"Open Skies",creator_name:"Jax",creator_steam_id:"2",scenario_name:"Hunter Killer",current_players:7,max_players:11,is_modded:false,is_password_protected:false,is_dedicated:true,thumb:"",requirements:[]},
            {lobby_id:"3",name:"Private ops",creator_name:"Mo",creator_steam_id:"3",scenario_name:"Night Raid",current_players:1,max_players:4,is_modded:false,is_password_protected:true,thumb:"",requirements:[]}]};
          case "list_profiles": return profiles;
          case "create_profile": { const p = { id: "p" + Date.now(), name: a.name, notes: a.notes, icon: a.icon, created: 1, last_used: 0, workshop: [], local: [] }; profiles.push(p); return p; }
          case "delete_profiles": profiles = profiles.filter((p) => !a.ids.includes(p.id)); return a.ids.length;
          case "apply_profile": { const p = profiles.find((x) => x.id === a.id); p.last_used = Math.floor(Date.now() / 1000); return `Profile "${p.name}" applied: 2 mods will load on start.`; }
          case "list_backups": return backups;
          case "create_backup": return "snapshot-new.json";
          case "restore_backup": return "Restored " + a.name + ".";
          case "delete_backup": backups = backups.filter((b) => b.name !== a.name); return null;
          case "read_log": return log;
          case "launch_game": return "Asked Steam to start VTOL VR (modded).";
          case "repair": return ["Wrote modloaderpath.txt", "Copied winhttp.dll"];
          case "set_load_on_start": return null;
          default: return null;
        }
      },
    },
    event: { listen: async (_n, cb) => { setTimeout(() => cb({ payload: { steam: true, game: false } }), 100); } },
  };
}
