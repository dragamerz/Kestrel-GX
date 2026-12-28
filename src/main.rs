use std::cell::{Cell, RefCell};
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gio::prelude::*;
use gtk::prelude::*;
use javascriptcore::ValueExt;
use serde::{Deserialize, Serialize};
use soup::prelude::*;
use webkit2gtk::{
    CacheModel, ContextMenuAction, ContextMenuExt, ContextMenuItem, ContextMenuItemExt,
    CookieManagerExt, CookiePersistentStorage, HitTestResultExt, LoadEvent,
    NavigationPolicyDecisionExt, NetworkError, PermissionRequestExt,
    PolicyDecisionExt, PolicyDecisionType, Settings, SettingsExt, URIRequestExt,
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt,
    WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

const CHROME_HEIGHT: i32 = 80;
const WINDOW_WIDTH: i32 = 1360;
const WINDOW_HEIGHT: i32 = 860;
const MOD_FORMAT: &str = "kestrel-gx-mod";
const MOD_FILE_LIMIT: u64 = 64 * 1024;
// Picks the biggest, sharpest site icon (apple-touch-icon first), like Opera GX does.
const FAVICON_SCRIPT: &str = r#"(function () {
  try {
    if (window.top !== window) return;
    var bridge = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.kestrel_fav;
    if (!bridge) return;
    var posted = "";
    function pick() {
      var best = "";
      var bestScore = -1;
      var links = document.querySelectorAll('link[rel~="icon"], link[rel="apple-touch-icon"], link[rel="apple-touch-icon-precomposed"], link[rel="mask-icon"]');
      for (var i = 0; i < links.length; i++) {
        var rel = (links[i].getAttribute("rel") || "").toLowerCase();
        var href = links[i].getAttribute("href");
        if (!href) continue;
        var abs;
        try { abs = new URL(href, document.baseURI).href; } catch (err) { continue; }
        if (!/^https?:/i.test(abs)) continue;
        var score = 1;
        if (rel.indexOf("apple-touch-icon") >= 0) score = 3;
        else if (rel === "icon" || rel === "shortcut icon") score = 2;
        var sizes = (links[i].getAttribute("sizes") || "").split(/\s+/);
        for (var s = 0; s < sizes.length; s++) {
          var n = parseInt(sizes[s], 10);
          if (n > 0) score += Math.min(n, 512) / 1024;
        }
        if (/\.svg(\?|$)/i.test(abs)) score += 0.5;
        if (score > bestScore) { bestScore = score; best = abs; }
      }
      var fallback = /^https?:/i.test(location.href) ? location.origin + "/favicon.ico" : "";
      var chosen = best || fallback;
      if (chosen && chosen !== posted) {
        posted = chosen;
        bridge.postMessage(JSON.stringify({ icon: best, fallback: fallback }));
      }
      return !!best;
    }
    if (pick()) return;
    // Many sites add their icon later; keep checking for a short while.
    var tries = 0;
    var timer = setInterval(function () {
      if (pick() || ++tries > 40) clearInterval(timer);
    }, 250);
  } catch (err) {}
})();"#;

// Opera GX style right-click menu for links and images, drawn inside the page.
const CONTEXT_MENU_SCRIPT: &str = r#"(function () {
  try {
    if (window.top !== window) return;
    if (window.__kestrelMenuInstalled) return;
    window.__kestrelMenuInstalled = true;
    var bridge = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.kestrel_ctx;
    var ICON = {
      tab: '<svg viewBox="0 0 24 24"><path d="M14 4h6v6"/><path d="M20 4l-9 9"/><path d="M19 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1h5"/></svg>',
      window: '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18"/></svg>',
      private: '<svg viewBox="0 0 24 24"><path d="M3 13h18"/><path d="M5 13l1.4-5.2A2 2 0 0 1 8.3 6.4h7.4a2 2 0 0 1 1.9 1.4L19 13"/><circle cx="7.5" cy="16.5" r="2.5"/><circle cx="16.5" cy="16.5" r="2.5"/><path d="M10 16.5h4"/></svg>',
      copy: '<svg viewBox="0 0 24 24"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a1 1 0 0 1 1-1h9"/></svg>',
      open: '<svg viewBox="0 0 24 24"><path d="M4 12h15"/><path d="M13 6l6 6-6 6"/></svg>',
      image: '<svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="8.5" cy="9.5" r="1.5"/><path d="M21 15l-5-5L5 20"/></svg>',
      video: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="M10 9.5l5 2.5-5 2.5z"/></svg>',
      play: '<svg viewBox="0 0 24 24"><path d="M7 5l12 7-12 7z"/></svg>',
      pause: '<svg viewBox="0 0 24 24"><path d="M8 5v14"/><path d="M16 5v14"/></svg>',
      mute: '<svg viewBox="0 0 24 24"><path d="M4 9v6h4l5 4V5L8 9H4z"/><path d="M17 9l4 6"/><path d="M21 9l-4 6"/></svg>',
      volume: '<svg viewBox="0 0 24 24"><path d="M4 9v6h4l5 4V5L8 9H4z"/><path d="M16.5 8.5a5 5 0 0 1 0 7"/><path d="M19 6a8.5 8.5 0 0 1 0 12"/></svg>',
      controls: '<svg viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 15h10"/></svg>',
      fullscreen: '<svg viewBox="0 0 24 24"><path d="M4 9V4h5"/><path d="M20 9V4h-5"/><path d="M4 15v5h5"/><path d="M20 15v5h-5"/></svg>'
    };
    var CSS = '.menu{position:fixed;min-width:248px;max-width:340px;padding:6px;border-radius:12px;background:#1c2025;border:1px solid rgba(255,255,255,.09);box-shadow:0 12px 34px rgba(0,0,0,.6),0 2px 6px rgba(0,0,0,.45);font:13px/1.2 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;color:#e8eaed;user-select:none;-webkit-user-select:none}'
      + '.item{display:flex;align-items:center;gap:10px;width:100%;box-sizing:border-box;height:32px;padding:0 10px;border:0;border-radius:8px;background:transparent;color:#e8eaed;font:inherit;text-align:left;cursor:pointer;white-space:nowrap}'
      + '.item:hover,.item:focus{background:#2e343c;color:#fff;outline:none}'
      + '.item svg{width:16px;height:16px;flex:none;stroke:currentColor;fill:none;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round;opacity:.85}'
      + '.sep{height:1px;margin:5px 8px;background:rgba(255,255,255,.08)}';
    var host = null, root = null, itemsRef = null;
    function close() {
      if (host && host.parentNode) host.parentNode.removeChild(host);
      host = null; root = null; itemsRef = null;
      document.removeEventListener("mousedown", onDocDown, true);
      document.removeEventListener("keydown", onKey, true);
      window.removeEventListener("scroll", close, true);
      window.removeEventListener("resize", close, true);
      window.removeEventListener("blur", close, false);
    }
    function onDocDown(ev) {
      var path = ev.composedPath ? ev.composedPath() : [];
      if (!host || path.indexOf(host) === -1) close();
    }
    function onKey(ev) {
      if (!root) return;
      if (ev.key === "Escape") {
        ev.preventDefault();
        close();
        return;
      }
      if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
        ev.preventDefault();
        var btns = root.querySelectorAll(".item");
        if (!btns.length) return;
        var cur = -1;
        for (var i = 0; i < btns.length; i++) if (btns[i] === (root.activeElement || document.activeElement)) cur = i;
        var next = ev.key === "ArrowDown" ? (cur + 1 + btns.length) % btns.length : (cur <= 0 ? btns.length - 1 : cur - 1);
        btns[next].focus();
      }
    }
    function activate(idx) {
      var it = itemsRef && itemsRef[idx];
      close();
      if (!it) return;
      if (it.run) {
        try { it.run(); } catch (err) {}
        return;
      }
      if (!bridge) return;
      try { bridge.postMessage(JSON.stringify({ action: it.action, url: it.url })); } catch (err) {}
    }
    function show(items, x, y) {
      close();
      itemsRef = items;
      host = document.createElement("div");
      host.style.cssText = "all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647";
      root = host.attachShadow({ mode: "closed" });
      var html = "<style>" + CSS + "</style><div class='menu' role='menu'>";
      for (var i = 0; i < items.length; i++) {
        if (items[i].sep) {
          html += "<div class='sep'></div>";
        } else {
          html += "<button class='item' type='button' role='menuitem' data-i='" + i + "'>" + (ICON[items[i].icon] || "") + "<span>" + items[i].label + "</span></button>";
        }
      }
      html += "</div>";
      root.innerHTML = html;
      (document.documentElement || document.body).appendChild(host);
      var menu = root.querySelector(".menu");
      var w = menu.offsetWidth, h = menu.offsetHeight;
      var left = Math.max(6, Math.min(x, window.innerWidth - w - 6));
      var top = Math.max(6, Math.min(y, window.innerHeight - h - 6));
      menu.style.left = left + "px";
      menu.style.top = top + "px";
      var btns = root.querySelectorAll(".item");
      for (var b = 0; b < btns.length; b++) {
        btns[b].addEventListener("click", function (ev) {
          ev.preventDefault();
          ev.stopPropagation();
          activate(parseInt(this.getAttribute("data-i"), 10));
        });
      }
      document.addEventListener("mousedown", onDocDown, true);
      document.addEventListener("keydown", onKey, true);
      window.addEventListener("scroll", close, true);
      window.addEventListener("resize", close, true);
      window.addEventListener("blur", close, false);
    }
    window.addEventListener("contextmenu", function (ev) {
      if (ev.defaultPrevented) return;
      var t = ev.target;
      if (!t || !t.closest) return;
      var linkEl = t.closest("a[href]");
      var imgEl = t.closest("img");
      var videoEl = t.closest("video");
      var link = linkEl ? String(linkEl.href || "") : "";
      var img = imgEl ? String(imgEl.currentSrc || imgEl.src || "") : "";
      var videoUrl = "";
      if (videoEl) {
        videoUrl = String(videoEl.currentSrc || videoEl.src || "");
        if (!videoUrl) {
          var srcEl = videoEl.querySelector("source[src]");
          if (srcEl) videoUrl = String(srcEl.src || "");
        }
      }
      var okLink = /^https?:\/\//i.test(link);
      var okImg = /^https?:\/\//i.test(img);
      var okVideoUrl = /^https?:\/\//i.test(videoUrl);
      if (!okLink && !okImg && !videoEl) return;
      ev.preventDefault();
      ev.stopImmediatePropagation();
      var items = [];
      if (okLink) {
        items.push({ label: "Open link in new tab", icon: "tab", action: "open-tab", url: link });
        items.push({ label: "Open link in new window", icon: "window", action: "open-window", url: link });
        items.push({ label: "Open link in private window", icon: "private", action: "open-private", url: link });
        items.push({ sep: true });
        items.push({ label: "Copy link address", icon: "copy", action: "copy", url: link });
        items.push({ label: "Open link", icon: "open", action: "open-here", url: link });
      }
      if (okImg) {
        if (items.length) items.push({ sep: true });
        items.push({ label: "Open image in new tab", icon: "image", action: "open-tab", url: img });
        items.push({ label: "Open image in new window", icon: "window", action: "open-window", url: img });
        items.push({ label: "Open image in private window", icon: "private", action: "open-private", url: img });
        items.push({ label: "Open image", icon: "open", action: "open-here", url: img });
        items.push({ sep: true });
        items.push({ label: "Copy image", icon: "image", action: "copy-image", url: img });
        items.push({ label: "Copy image address", icon: "copy", action: "copy", url: img });
      }
      if (videoEl) {
        if (items.length) items.push({ sep: true });
        if (okVideoUrl) {
          items.push({ label: "Open video in new tab", icon: "video", action: "open-tab", url: videoUrl });
          items.push({ label: "Open video in new window", icon: "window", action: "open-window", url: videoUrl });
          items.push({ label: "Open video in private window", icon: "private", action: "open-private", url: videoUrl });
          items.push({ label: "Copy video address", icon: "copy", action: "copy", url: videoUrl });
          items.push({ sep: true });
        }
        (function (v) {
          var paused = v.paused;
          items.push({
            label: paused ? "Play" : "Pause",
            icon: paused ? "play" : "pause",
            run: function () {
              if (v.paused) { var p = v.play(); if (p && p.catch) p.catch(function () {}); } else { v.pause(); }
            }
          });
          items.push({
            label: v.muted ? "Unmute" : "Mute",
            icon: v.muted ? "volume" : "mute",
            run: function () { v.muted = !v.muted; }
          });
          items.push({
            label: v.controls ? "Hide controls" : "Show controls",
            icon: "controls",
            run: function () { v.controls = !v.controls; }
          });
          items.push({
            label: "Fullscreen",
            icon: "fullscreen",
            run: function () {
              if (document.fullscreenElement) { document.exitFullscreen(); }
              else if (v.requestFullscreen) { v.requestFullscreen(); }
              else if (v.webkitEnterFullscreen) { v.webkitEnterFullscreen(); }
            }
          });
        })(videoEl);
      }
      show(items, ev.clientX, ev.clientY);
    }, true);
  } catch (err) {}
})();"#;

const ADBLOCK_SCRIPT: &str = r#"(function (enable) {
  try {
    var ID = "kestrel-adblock";
    var old = document.getElementById(ID);
    if (!enable) { if (old) old.remove(); return; }
    function apply() {
      var root = document.head || document.documentElement;
      if (!root) return false;
      if (!document.getElementById(ID)) {
        var style = document.createElement("style");
        style.id = ID;
        style.textContent = CSS;
        root.appendChild(style);
      }
      return true;
    }
    if (apply()) return;
    var tries = 0;
    var timer = setInterval(function () {
      if (apply() || ++tries > 100) clearInterval(timer);
    }, 20);
  } catch (err) {}
})(ENABLE);"#;

const ADBLOCK_CSS: &str = r#"ins.adsbygoogle,
iframe[id^="google_ads_iframe"],
iframe[src*="doubleclick.net"],
iframe[src*="googlesyndication.com"],
iframe[src*="googleadservices.com"],
iframe[src*="amazon-adsystem.com"],
iframe[src*="adnxs.com"],
iframe[src*="taboola.com"],
iframe[src*="outbrain.com"],
iframe[src*="criteo"],
div[id^="google_ads_"],
div[id^="div-gpt-ad"],
div[id^="ad-slot"],
div[id^="adslot"],
div[id^="ad-banner"],
div[id^="ad-wrapper"],
div[class*="adsbygoogle"],
div[class*="ad-banner"],
div[class*="ad-container"],
div[class*="ad-wrapper"],
div[class*="advertisement"],
div[aria-label="Advertisement"],
a[href*="doubleclick.net"],
[data-ad],
[data-ad-slot],
[data-ad-unit],
[data-google-query-id],
[id^="taboola-"],
[class*="trc_rbox"],
[id^="ad-position"],
[class*="ad-slot"],
[class*="ad-unit"] {
  display: none !important;
}"#;

fn adblock_js(enabled: bool) -> String {
    let css = serde_json::to_string(ADBLOCK_CSS).unwrap_or_else(|_| "\"\"".to_string());
    ADBLOCK_SCRIPT
        .replace("CSS", &css)
        .replace("ENABLE", if enabled { "true" } else { "false" })
}

#[derive(Clone, Copy)]
struct EngineDef {
    id: &'static str,
    prefix: &'static str,
}

const ENGINES: [EngineDef; 6] = [
    EngineDef {
        id: "google",
        prefix: "https://www.google.com/search?q=",
    },
    EngineDef {
        id: "bing",
        prefix: "https://www.bing.com/search?q=",
    },
    EngineDef {
        id: "yahoo",
        prefix: "https://search.yahoo.com/search?p=",
    },
    EngineDef {
        id: "yandex",
        prefix: "https://yandex.com/search/?text=",
    },
    EngineDef {
        id: "duckduckgo",
        prefix: "https://duckduckgo.com/?q=",
    },
    EngineDef {
        id: "baidu",
        prefix: "https://www.baidu.com/s?wd=",
    },
];

fn find_engine(id: &str) -> Option<EngineDef> {
    ENGINES.iter().copied().find(|engine| engine.id == id)
}

fn encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn search_url(engine_id: &str, query: &str) -> String {
    let engine = find_engine(engine_id).unwrap_or(ENGINES[0]);
    format!("{}{}", engine.prefix, encode_query(query))
}

fn config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("kestrel-gx");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config").join("kestrel-gx")
}

fn config_file() -> PathBuf {
    config_dir().join("settings.json")
}

fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        if !dir.is_empty() {
            return PathBuf::from(dir).join("kestrel-gx");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".local").join("share").join("kestrel-gx")
}

fn mods_dir() -> PathBuf {
    config_dir().join("mods")
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThemeColors {
    #[serde(default)]
    bg: String,
    #[serde(default)]
    surface: String,
    #[serde(default)]
    panel: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    muted: String,
    #[serde(default)]
    line: String,
    #[serde(default)]
    accent: String,
    #[serde(default)]
    accent2: String,
    #[serde(default)]
    on_accent: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GxMod {
    #[serde(default)]
    format: String,
    #[serde(default = "mod_version")]
    version: u32,
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    colors: ThemeColors,
}

fn mod_version() -> u32 {
    1
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct StoredSettings {
    #[serde(default)]
    engine: String,
    #[serde(default)]
    theme: String,
    #[serde(default)]
    appearance: String,
    #[serde(default = "default_true")]
    adblock: bool,
}

impl Default for StoredSettings {
    fn default() -> Self {
        Self {
            engine: String::new(),
            theme: String::new(),
            appearance: String::new(),
            adblock: true,
        }
    }
}

fn load_settings() -> StoredSettings {
    fs::read_to_string(config_file())
        .ok()
        .and_then(|text| serde_json::from_str::<StoredSettings>(&text).ok())
        .unwrap_or_default()
}

fn session_file() -> PathBuf {
    config_dir().join("session.json")
}

#[derive(Serialize, Deserialize, Default)]
struct StoredSession {
    #[serde(default)]
    tabs: Vec<String>,
    #[serde(default)]
    active: usize,
}

fn load_session() -> Option<StoredSession> {
    fs::read_to_string(session_file())
        .ok()
        .and_then(|text| serde_json::from_str::<StoredSession>(&text).ok())
        .filter(|session| !session.tabs.is_empty())
}

fn save_session(state: &Rc<RefCell<AppState>>) {
    if state.borrow().incognito_only {
        return;
    }
    let (tabs, active) = {
        let app = state.borrow();
        let mut urls = Vec::new();
        for tab in &app.tabs {
            if tab.incognito {
                continue;
            }
            if tab.is_new_tab {
                urls.push(String::new());
            } else if tab.is_mods {
                urls.push(app.mods_url.clone());
            } else {
                urls.push(tab.url.clone());
            }
        }
        let mut active_index = 0usize;
        if let Some(id) = app.active {
            let mut idx = 0usize;
            for tab in &app.tabs {
                if tab.incognito {
                    continue;
                }
                if tab.id == id {
                    active_index = idx;
                    break;
                }
                idx += 1;
            }
        }
        (urls, active_index)
    };
            if tabs.is_empty() {
            let _ = fs::remove_file(session_file());
            return;
        }
    let session = StoredSession { tabs, active };
    let path = session_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(data) = serde_json::to_string_pretty(&session) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, data).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
    persist_settings(state);
}

fn find_mod<'a>(mods: &'a [GxMod], id: &str) -> Option<&'a GxMod> {
    mods.iter().find(|item| item.id == id)
}

impl ThemeColors {
    fn validated(self) -> Result<Self, String> {
        Ok(Self {
            bg: normalize_hex(&self.bg, "bg")?,
            surface: normalize_hex(&self.surface, "surface")?,
            panel: normalize_hex(&self.panel, "panel")?,
            text: normalize_hex(&self.text, "text")?,
            muted: normalize_hex(&self.muted, "muted")?,
            line: normalize_hex(&self.line, "line")?,
            accent: normalize_hex(&self.accent, "accent")?,
            accent2: normalize_hex(&self.accent2, "accent2")?,
            on_accent: normalize_hex(&self.on_accent, "onAccent")?,
        })
    }
}

fn normalize_hex(value: &str, field: &str) -> Result<String, String> {
    let raw = value.trim().trim_start_matches('#').to_ascii_lowercase();
    let expanded = match raw.len() {
        3 if raw.chars().all(|c| c.is_ascii_hexdigit()) => raw
            .chars()
            .flat_map(|c| [c, c])
            .collect::<String>(),
        6 if raw.chars().all(|c| c.is_ascii_hexdigit()) => raw,
        _ => {
            return Err(format!(
                "Color \"{field}\" must be a hex value like #1a1d24."
            ))
        }
    };
    Ok(format!("#{expanded}"))
}

fn make_mod(id: &str, name: &str, description: &str, c: [&str; 9]) -> GxMod {
    GxMod {
        format: MOD_FORMAT.to_string(),
        version: 1,
        id: id.to_string(),
        name: name.to_string(),
        author: "Kestrel GX".to_string(),
        description: description.to_string(),
        colors: ThemeColors {
            bg: c[0].to_string(),
            surface: c[1].to_string(),
            panel: c[2].to_string(),
            text: c[3].to_string(),
            muted: c[4].to_string(),
            line: c[5].to_string(),
            accent: c[6].to_string(),
            accent2: c[7].to_string(),
            on_accent: c[8].to_string(),
        },
    }
}

fn builtin_mods() -> Vec<GxMod> {
    vec![
        make_mod(
            "crimson-core",
            "Crimson Core",
            "Classic red and black GX look.",
            [
                "#08090c", "#101218", "#161922", "#f2f3f6", "#8a90a2", "#252a35", "#ff2d55",
                "#ff7a45", "#ffffff",
            ],
        ),
        make_mod(
            "midnight",
            "Midnight",
            "Deep blue with cyan highlights.",
            [
                "#070b14", "#0e1524", "#131d30", "#eef3ff", "#8b9bb8", "#22304a", "#3b82f6",
                "#22d3ee", "#ffffff",
            ],
        ),
        make_mod(
            "emerald",
            "Emerald",
            "Green on a dark forest base.",
            [
                "#07100c", "#0d1813", "#12221a", "#eef8f1", "#88a394", "#20382b", "#22c55e",
                "#a3e635", "#04140a",
            ],
        ),
        make_mod(
            "amethyst",
            "Amethyst",
            "Purple and pink low-light theme.",
            [
                "#0d0916", "#161024", "#1e1630", "#f5f0ff", "#a193bd", "#32264b", "#a855f7",
                "#ec4899", "#ffffff",
            ],
        ),
        make_mod(
            "graphite",
            "Graphite",
            "Minimal monochrome theme.",
            [
                "#0b0c0e", "#131519", "#1a1d22", "#f1f2f4", "#9297a1", "#2a2e36", "#d7dce3",
                "#9ca3af", "#0b0c0e",
            ],
        ),
    ]
}

fn default_mod() -> GxMod {
    builtin_mods().remove(0)
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.chars().take(32).collect()
}

fn parse_mod(text: &str) -> Result<GxMod, String> {
    let mut gx: GxMod =
        serde_json::from_str(text).map_err(|err| format!("Could not read mod file: {err}"))?;
    if gx.format.trim() != MOD_FORMAT {
        return Err("Not a Kestrel GX mod: \"format\" must be \"kestrel-gx-mod\".".to_string());
    }
    if gx.version != 1 {
        return Err("Unsupported mod version. This browser supports version 1.".to_string());
    }
    gx.name = gx.name.trim().to_string();
    if gx.name.is_empty() {
        return Err("The mod needs a \"name\".".to_string());
    }
    if gx.name.chars().count() > 48 {
        return Err("The mod name is too long (maximum 48 characters).".to_string());
    }
    let mut id = gx.id.trim().to_ascii_lowercase();
    if id.is_empty() {
        id = slugify(&gx.name);
    }
    if id.len() < 2
        || id.len() > 32
        || !id
            .chars()
            .next()
            .map(|c| c.is_ascii_alphanumeric())
            .unwrap_or(false)
        || !id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        return Err(
            "The mod \"id\" must be 2-32 characters: lowercase letters, numbers, \"-\" or \"_\"."
                .to_string(),
        );
    }
    gx.id = id;
    gx.author = gx.author.trim().to_string();
    if gx.author.is_empty() {
        gx.author = "Unknown".to_string();
    }
    gx.author = gx.author.chars().take(48).collect();
    gx.description = gx.description.trim().chars().take(160).collect();
    gx.colors = gx.colors.validated()?;
    gx.format = MOD_FORMAT.to_string();
    gx.version = 1;
    Ok(gx)
}

fn load_installed_mods() -> Vec<GxMod> {
    let dir = mods_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let builtin = builtin_mods();
    let mut mods: Vec<GxMod> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_mod_file = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("gxmod"))
            .unwrap_or(false);
        if !is_mod_file {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.len() > MOD_FILE_LIMIT {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(gx) = parse_mod(&text) else {
            continue;
        };
        if builtin.iter().any(|item| item.id == gx.id)
            || mods.iter().any(|item| item.id == gx.id)
        {
            continue;
        }
        mods.push(gx);
    }
    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    mods
}

fn install_mod_from_path(path: &Path) -> Result<GxMod, String> {
    let meta = fs::metadata(path).map_err(|_| "Could not open the mod file.".to_string())?;
    if meta.len() > MOD_FILE_LIMIT {
        return Err("The mod file is too large (limit 64 KB).".to_string());
    }
    let text = fs::read_to_string(path)
        .map_err(|_| "Could not read the mod file as text.".to_string())?;
    let gx = parse_mod(&text)?;
    if builtin_mods().iter().any(|item| item.id == gx.id) {
        return Err(format!(
            "The id \"{}\" belongs to a built-in theme. Change \"id\" in the mod file.",
            gx.id
        ));
    }

    let dir = mods_dir();
    fs::create_dir_all(&dir).map_err(|_| "Could not create the mods folder.".to_string())?;
    let target = dir.join(format!("{}.gxmod", gx.id));

    // If the same mod id was installed from another file name, remove the old copy.
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let old = entry.path();
            if old == target {
                continue;
            }
            let is_mod_file = old
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("gxmod"))
                .unwrap_or(false);
            if !is_mod_file {
                continue;
            }
            if let Ok(old_text) = fs::read_to_string(&old) {
                if let Ok(old_mod) = parse_mod(&old_text) {
                    if old_mod.id == gx.id {
                        let _ = fs::remove_file(&old);
                    }
                }
            }
        }
    }

    let data = serde_json::to_string_pretty(&gx)
        .map_err(|_| "Could not save the mod.".to_string())?;
    let tmp = dir.join(format!(".{}.gxmod.tmp", gx.id));
    fs::write(&tmp, format!("{data}\n"))
        .map_err(|_| "Could not write the mod into the mods folder.".to_string())?;
    fs::rename(&tmp, &target)
        .map_err(|_| "Could not finish saving the mod.".to_string())?;
    Ok(gx)
}

fn asset_path(name: &str) -> PathBuf {
    let manifest_assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    if let Ok(exe) = std::env::current_exe() {
        // Packaged layout: <prefix>/bin/kestrel-gx uses <prefix>/share/kestrel-gx.
        if let Some(prefix) = exe.parent().and_then(|bin| bin.parent()) {
            let packaged = prefix.join("share").join("kestrel-gx").join(name);
            if packaged.exists() {
                return packaged;
            }
        }
        // Source-tree binary: target/<profile>/kestrel-gx uses the project assets.
        if exe.starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("target")) {
            let dev = manifest_assets.join(name);
            if dev.exists() {
                return dev;
            }
        }
    }
    let installed = PathBuf::from("/usr/share/kestrel-gx").join(name);
    if installed.exists() {
        return installed;
    }
    manifest_assets.join(name)
}

fn path_to_file_url(path: &Path) -> String {
    glib::filename_to_uri(path, None::<&str>)
        .map(|uri| uri.to_string())
        .unwrap_or_else(|_| format!("file://{}", path.to_string_lossy()))
}

/// Turns what the user typed into a URL or a search query.
fn resolve_input(raw: &str, engine_id: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }

    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("file://")
    {
        return Some(text.to_string());
    }
    if lower.starts_with("about:") {
        return Some(text.to_string());
    }
    if lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
        || lower.starts_with("data:")
    {
        return None;
    }
    if let Some(rest) = text.strip_prefix("//") {
        if !rest.is_empty() {
            return Some(format!("https://{rest}"));
        }
    }

    if !text.chars().any(char::is_whitespace) {
        let authority = text.split(['/', '?', '#']).next().unwrap_or("");
        let host_port = authority.rsplit('@').next().unwrap_or(authority);
        let host = if host_port.starts_with('[') {
            host_port
        } else {
            host_port.split(':').next().unwrap_or(host_port)
        };

        let is_localhost = host.eq_ignore_ascii_case("localhost");
        let is_ipv4 = host.parse::<Ipv4Addr>().is_ok();
        let is_ipv6 = host.starts_with('[') && host.contains(']');
        let has_valid_tld = host.contains('.')
            && !host.starts_with('.')
            && !host.ends_with('.')
            && host
                .rsplit('.')
                .next()
                .map(|tld| {
                    tld.len() >= 2
                        && tld
                            .chars()
                            .all(|c| c.is_alphanumeric() || c == '-' || !c.is_ascii())
                })
                .unwrap_or(false);

        if is_localhost || is_ipv4 || is_ipv6 {
            return Some(format!("http://{text}"));
        }
        if has_valid_tld {
            return Some(format!("https://{text}"));
        }
    }

    Some(search_url(engine_id, text))
}

fn is_web_url(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn is_google_search_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return false;
    }
    let rest = &url[lower.find("://").unwrap_or(0) + 3..];
    let host_end = rest.find('/').unwrap_or(rest.len());
    let host = &rest[..host_end];
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    if host != "www.google.com" && host != "google.com" {
        return false;
    }
    let path_and_query = &rest[host_end..];
    let path = path_and_query.split('?').next().unwrap_or("");
    path == "/search" || path.starts_with("/search/")
}

/// True for any google.com page, so Google never opens by itself at startup.
fn is_google_domain(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return false;
    }
    let rest = &lower[lower.find("://").unwrap_or(0) + 3..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split(':').next().unwrap_or(host);
    host == "google.com" || host.ends_with(".google.com")
}

fn load_webview_url(webview: &WebView, url: &str, dark: bool) {
    if dark && is_google_search_url(url) {
        let request = webkit2gtk::URIRequest::new(url);
        if let Some(headers) = request.http_headers() {
            if headers.one("Sec-CH-Prefers-Color-Scheme").is_none() {
                headers.append("Sec-CH-Prefers-Color-Scheme", "dark");
            }
        }
        webview.load_request(&request);
    } else {
        webview.load_uri(url);
    }
}

fn meminfo_kb(field: &str) -> Option<u64> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(field) {
            let rest = rest.strip_prefix(':')?.trim();
            return rest.split_whitespace().next().and_then(|value| value.parse().ok());
        }
    }
    None
}

fn total_memory_mb() -> u64 {
    meminfo_kb("MemTotal")
        .map(|kb| kb / 1024)
        .unwrap_or(4096)
}

/// How many web pages may stay loaded at once. Older background tabs are unloaded to save RAM.
fn loaded_tab_limit() -> usize {
    let total = total_memory_mb();
    let available = meminfo_kb("MemAvailable")
        .map(|kb| kb / 1024)
        .unwrap_or(total);
    if available.saturating_mul(8) < total {
        return 1;
    }
    if total <= 4096 {
        4
    } else if total <= 8192 {
        7
    } else {
        10
    }
}

fn tab_load_target(tab: &Tab, newtab_url: &str, mods_url: &str) -> String {
    if tab.is_mods {
        mods_url.to_string()
    } else if tab.is_new_tab || tab.url.trim().is_empty() {
        newtab_url.to_string()
    } else {
        tab.url.clone()
    }
}

fn display_host(url: &str) -> String {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    if host.is_empty() {
        "New Tab".to_string()
    } else {
        host.to_string()
    }
}

struct Tab {
    id: u64,
    webview: WebView,
    title: String,
    url: String,
    favicon: String,
    is_new_tab: bool,
    is_mods: bool,
    incognito: bool,
    /// Icon URL already requested for this tab, so the same icon is not fetched twice.
    favicon_src: String,
    loading: bool,
    progress: f64,
    /// The page was unloaded to save RAM and loads again when the tab is opened.
    discarded: bool,
    last_used: u64,
    crashes: u32,
}

/// Data shared by all windows of the running app.
struct SharedState {
    windows: RefCell<Vec<Weak<RefCell<AppState>>>>,
    incognito_ctx: RefCell<Option<WebContext>>,
    next_id: Cell<u64>,
    use_counter: Cell<u64>,
}

struct AppState {
    ui_webview: WebView,
    content_box: gtk::Box,
    tabs: Vec<Tab>,
    active: Option<u64>,
    engine: String,
    theme: GxMod,
    appearance: String,
    adblock: bool,
    installed_mods: Vec<GxMod>,
    mods_notice: Option<(bool, String)>,
    newtab_url: String,
    mods_url: String,
    content_ctx: WebContext,
    content_settings: Settings,
    shared: Rc<SharedState>,
    /// True for a private window: every tab in it is private and nothing is saved.
    incognito_only: bool,
    sync_scheduled: bool,
    sync_focus: bool,
}

struct WindowConfig {
    engine: String,
    theme: GxMod,
    appearance: String,
    adblock: bool,
    installed_mods: Vec<GxMod>,
    mods_notice: Option<(bool, String)>,
    newtab_url: String,
    mods_url: String,
    content_ctx: WebContext,
    content_settings: Settings,
    shared: Rc<SharedState>,
    incognito_only: bool,
}

impl AppState {
    fn active_tab(&self) -> Option<&Tab> {
        let id = self.active?;
        self.tabs.iter().find(|tab| tab.id == id)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiTab {
    id: u64,
    title: String,
    url: String,
    favicon: String,
    loading: bool,
    active: bool,
    incognito: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiSnapshot {
    tabs: Vec<UiTab>,
    active: Option<u64>,
    url: String,
    engine: String,
    loading: bool,
    progress: f64,
    can_back: bool,
    can_forward: bool,
    focus_address: bool,
    appearance: String,
    incognito: bool,
    adblock: bool,
}

#[derive(Deserialize)]
struct UiMessage {
    action: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    id: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ModCard {
    id: String,
    name: String,
    author: String,
    description: String,
    colors: ThemeColors,
    builtin: bool,
    active: bool,
}

#[derive(Serialize)]
struct ModsNotice {
    error: bool,
    text: String,
}

#[derive(Serialize)]
struct ModsView {
    active: String,
    appearance: String,
    mods: Vec<ModCard>,
    notice: Option<ModsNotice>,
}

fn run_js(webview: &WebView, script: &str) {
    webview.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
}

fn persist_settings(state: &Rc<RefCell<AppState>>) {
    let (engine, theme, appearance, adblock) = {
        let app = state.borrow();
        (
            app.engine.clone(),
            app.theme.id.clone(),
            app.appearance.clone(),
            app.adblock,
        )
    };
    let path = config_file();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let settings = StoredSettings {
        engine,
        theme,
        appearance,
        adblock,
    };
    let Ok(data) = serde_json::to_string_pretty(&settings) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, data).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

/// Dark keeps the theme colors. Light uses a clean light palette with the theme accent.
fn resolved_colors(theme: &GxMod, appearance: &str) -> ThemeColors {
    if appearance == "light" {
        ThemeColors {
            bg: "#f3f4f7".to_string(),
            surface: "#ffffff".to_string(),
            panel: "#e8eaf0".to_string(),
            text: "#14161b".to_string(),
            muted: "#5b6272".to_string(),
            line: "#d3d7e0".to_string(),
            accent: theme.colors.accent.clone(),
            accent2: theme.colors.accent2.clone(),
            on_accent: theme.colors.on_accent.clone(),
        }
    } else {
        theme.colors.clone()
    }
}

fn hex_to_rgba(hex: &str) -> gdk::RGBA {
    let raw = hex.trim().trim_start_matches('#');
    let channel = |start: usize| {
        u8::from_str_radix(raw.get(start..start + 2).unwrap_or("00"), 16).unwrap_or(0)
    };
    gdk::RGBA::new(
        channel(0) as f64 / 255.0,
        channel(2) as f64 / 255.0,
        channel(4) as f64 / 255.0,
        1.0,
    )
}

fn theme_script(theme: &GxMod, appearance: &str) -> String {
    let colors = resolved_colors(theme, appearance);
    let json = serde_json::to_string(&colors).unwrap_or_else(|_| "{}".to_string());
    let mode = if appearance == "light" {
        "\"light\""
    } else {
        "\"dark\""
    };
    format!("window.__kestrelTheme && window.__kestrelTheme({json}, {mode});")
}

fn push_theme_to_ui(state: &Rc<RefCell<AppState>>) {
    let (ui, script) = {
        let app = state.borrow();
        (
            app.ui_webview.clone(),
            theme_script(&app.theme, &app.appearance),
        )
    };
    run_js(&ui, &script);
}

fn mods_view(app: &AppState) -> ModsView {
    let mut mods = Vec::new();
    for gx in builtin_mods() {
        mods.push(ModCard {
            active: app.theme.id == gx.id,
            builtin: true,
            id: gx.id,
            name: gx.name,
            author: gx.author,
            description: gx.description,
            colors: gx.colors,
        });
    }
    for gx in &app.installed_mods {
        mods.push(ModCard {
            active: app.theme.id == gx.id,
            builtin: false,
            id: gx.id.clone(),
            name: gx.name.clone(),
            author: gx.author.clone(),
            description: gx.description.clone(),
            colors: gx.colors.clone(),
        });
    }
    ModsView {
        active: app.theme.id.clone(),
        appearance: app.appearance.clone(),
        mods,
        notice: app.mods_notice.as_ref().map(|(error, text)| ModsNotice {
            error: *error,
            text: text.clone(),
        }),
    }
}

fn push_mods_pages(state: &Rc<RefCell<AppState>>) {
    for win in live_states(state) {
        push_mods_pages_for(&win);
    }
}

fn push_mods_pages_for(state: &Rc<RefCell<AppState>>) {
    let (script, views) = {
        let app = state.borrow();
        let view = mods_view(&app);
        let json = serde_json::to_string(&view).unwrap_or_else(|_| "{}".to_string());
        let script = format!("window.__kestrelMods && window.__kestrelMods({json});");
        let views: Vec<WebView> = app
            .tabs
            .iter()
            .filter(|tab| tab.is_mods)
            .map(|tab| tab.webview.clone())
            .collect();
        (script, views)
    };
    for view in views {
        run_js(&view, &script);
    }
}

fn apply_native_appearance(appearance: &str) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(appearance != "light");
    }
}

fn apply_theme(state: &Rc<RefCell<AppState>>) {
    for win in live_states(state) {
        apply_theme_for_window(&win);
    }
    push_mods_pages(state);
}

fn apply_theme_for_window(state: &Rc<RefCell<AppState>>) {
    let (ui, script, views, bg) = {
        let app = state.borrow();
        let colors = resolved_colors(&app.theme, &app.appearance);
        let script = theme_script(&app.theme, &app.appearance);
        let views: Vec<WebView> = app
            .tabs
            .iter()
            .filter(|tab| tab.is_new_tab || tab.is_mods)
            .map(|tab| tab.webview.clone())
            .collect();
        (app.ui_webview.clone(), script, views, hex_to_rgba(&colors.bg))
    };
    ui.set_background_color(&bg);
    for view in &views {
        view.set_background_color(&bg);
    }
    run_js(&ui, &script);
    for view in views {
        run_js(&view, &script);
    }
    sync_state(state, false);
}

fn apply_adblock_to_tabs(state: &Rc<RefCell<AppState>>) {
    for win in live_states(state) {
        apply_adblock_for_window(&win);
    }
}

fn apply_adblock_for_window(state: &Rc<RefCell<AppState>>) {
    let (views, enabled) = {
        let app = state.borrow();
        let views: Vec<WebView> = app
            .tabs
            .iter()
            .filter(|tab| !tab.is_new_tab && !tab.is_mods && is_web_url(&tab.url))
            .map(|tab| tab.webview.clone())
            .collect();
        (views, app.adblock)
    };
    let script = adblock_js(enabled);
    for view in views {
        run_js(&view, &script);
    }
    sync_state(state, false);
}

fn toggle_adblock(state: &Rc<RefCell<AppState>>) {
    let enabled = !state.borrow().adblock;
    for win in live_states(state) {
        win.borrow_mut().adblock = enabled;
    }
    persist_settings(state);
    apply_adblock_to_tabs(state);
}

fn set_appearance(state: &Rc<RefCell<AppState>>, value: &str) {
    let next = if value == "light" { "light" } else { "dark" };
    if state.borrow().appearance == next {
        return;
    }
    for win in live_states(state) {
        win.borrow_mut().appearance = next.to_string();
    }
    persist_settings(state);
    apply_native_appearance(next);
    apply_theme(state);
}

fn toggle_appearance(state: &Rc<RefCell<AppState>>) {
    let next = if state.borrow().appearance == "light" {
        "dark"
    } else {
        "light"
    };
    set_appearance(state, next);
}

fn tab_index(tabs: &[Tab], id: u64) -> Option<usize> {
    tabs.iter().position(|tab| tab.id == id)
}

fn build_snapshot(state: &AppState, focus_address: bool) -> (UiSnapshot, String) {
    let tabs = state
        .tabs
        .iter()
        .map(|tab| UiTab {
            id: tab.id,
            title: if tab.title.trim().is_empty() {
                "New Tab".to_string()
            } else {
                tab.title.clone()
            },
            url: if tab.is_new_tab || tab.is_mods {
                String::new()
            } else {
                tab.url.clone()
            },
            favicon: if tab.is_new_tab || tab.is_mods {
                "kestrel-gx.png".to_string()
            } else {
                tab.favicon.clone()
            },
            loading: tab.loading,
            active: state.active == Some(tab.id),
            incognito: tab.incognito,
        })
        .collect();

    let active = state.active_tab();
    let (url, loading, progress, can_back, can_forward, incognito) = match active {
        Some(tab) => (
            if tab.is_new_tab || tab.is_mods {
                String::new()
            } else {
                tab.url.clone()
            },
            tab.loading,
            tab.progress,
            tab.webview.can_go_back(),
            tab.webview.can_go_forward(),
            tab.incognito,
        ),
        None => (String::new(), false, 0.0, false, false, false),
    };

    let window_title = if state.incognito_only {
        match active {
            Some(tab) if !tab.is_new_tab => {
                let title = if tab.title.trim().is_empty() {
                    "Private"
                } else {
                    tab.title.as_str()
                };
                format!("{title} — Kestrel GX Private")
            }
            _ => "Kestrel GX Private".to_string(),
        }
    } else {
        match active {
            Some(tab) if !tab.is_new_tab => {
                let title = if tab.title.trim().is_empty() {
                    "Kestrel GX"
                } else {
                    tab.title.as_str()
                };
                format!("{title} — Kestrel GX")
            }
            _ => "Kestrel GX".to_string(),
        }
    };

    (
        UiSnapshot {
            tabs,
            active: state.active,
            url,
            engine: state.engine.clone(),
            loading,
            progress,
            can_back,
            can_forward,
            focus_address,
            appearance: state.appearance.clone(),
            incognito,
            adblock: state.adblock,
        },
        window_title,
    )
}

/// Coalesce page events into one UI update per main-loop pass.
fn schedule_sync(state: &Rc<RefCell<AppState>>, focus_address: bool) {
    {
        let mut app = state.borrow_mut();
        app.sync_focus = app.sync_focus || focus_address;
        if app.sync_scheduled {
            return;
        }
        app.sync_scheduled = true;
    }
    let weak = Rc::downgrade(state);
    glib::idle_add_local(move || {
        if let Some(state) = weak.upgrade() {
            let focus = {
                let mut app = state.borrow_mut();
                app.sync_scheduled = false;
                std::mem::replace(&mut app.sync_focus, false)
            };
            sync_state(&state, focus);
        }
        glib::ControlFlow::Break
    });
}

fn sync_state(state: &Rc<RefCell<AppState>>, focus_address: bool) {
    let (json, window_title, ui) = {
        let app = state.borrow();
        let (snapshot, window_title) = build_snapshot(&app, focus_address);
        let json = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".to_string());
        (json, window_title, app.ui_webview.clone())
    };

    let script = format!("window.__kestrelUpdate && window.__kestrelUpdate({json});");
    ui.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});

    if let Some(window) = ui
        .toplevel()
        .and_then(|widget| widget.downcast::<gtk::Window>().ok())
    {
        window.set_title(&window_title);
    }
}

fn active_webview(state: &Rc<RefCell<AppState>>) -> Option<WebView> {
    let app = state.borrow();
    app.active_tab().map(|tab| tab.webview.clone())
}

fn focus_address_bar(state: &Rc<RefCell<AppState>>) {
    let ui = state.borrow().ui_webview.clone();
    if let Some(window) = ui
        .toplevel()
        .and_then(|widget| widget.downcast::<gtk::Window>().ok())
    {
        window.set_focus(Some(&ui));
    }
    ui.grab_focus();
    ui.evaluate_javascript(
        "window.__kestrelFocusAddress && window.__kestrelFocusAddress();",
        None,
        None,
        None::<&gio::Cancellable>,
        |_| {},
    );
}

fn favicon_fallback(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        "https"
    } else if lower.starts_with("http://") {
        "http"
    } else {
        return None;
    };
    let rest = &url[scheme.len() + 3..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        None
    } else {
        Some(format!("{scheme}://{host}/favicon.ico"))
    }
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn image_mime(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("image/webp")
    } else if data.starts_with(&[0x00, 0x00, 0x01, 0x00]) || data.starts_with(&[0x00, 0x00, 0x02, 0x00]) {
        Some("image/x-icon")
    } else {
        let head = String::from_utf8_lossy(&data[..data.len().min(512)]);
        let lower = head.trim_start().to_ascii_lowercase();
        if lower.starts_with("<svg") || lower.starts_with("<?xml") || lower.contains("<svg") {
            Some("image/svg+xml")
        } else {
            None
        }
    }
}

/// Download the site icon and store it as a data URL, so the tab bar shows the real logo
/// even when the page is closed or the icon host is not reachable from the local UI page.
/// Fetch an image and put it on the clipboard as a picture, like Copy Image in Opera GX.
fn copy_image_to_clipboard(url: &str) {
    const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;
    let session = soup::Session::new();
    let Ok(message) = soup::Message::new("GET", url) else {
        return;
    };
    if let Some(headers) = message.request_headers() {
        headers.replace("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) KestrelGX/1.0.0");
        headers.replace("Accept", "image/png,image/webp,image/jpeg,image/gif,image/*,*/*;q=0.8");
    }
    let keep = session.clone();
    session.send_and_read_async(
        &message,
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        move |result| {
            let _keep = &keep;
            let Ok(bytes) = result else {
                return;
            };
            let data: &[u8] = bytes.as_ref();
            if data.is_empty() || data.len() > MAX_IMAGE_BYTES {
                return;
            }
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(data));
            if let Ok(pixbuf) =
                gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gio::Cancellable>)
            {
                gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_image(&pixbuf);
            }
        },
    );
}

fn fetch_favicon(state: &Rc<RefCell<AppState>>, id: u64, url: String) {
    const MAX_ICON_BYTES: usize = 96 * 1024;
    let session = soup::Session::new();
    let Ok(message) = soup::Message::new("GET", &url) else {
        return;
    };
    if let Some(headers) = message.request_headers() {
        headers.replace("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) KestrelGX/1.0.0");
        headers.replace("Accept", "image/png,image/webp,image/svg+xml,image/*,*/*;q=0.8");
    }
    let weak = Rc::downgrade(state);
    session.send_and_read_async(
        &message,
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(bytes) = result else {
                return;
            };
            let Some(state) = weak.upgrade() else {
                return;
            };
            let data: &[u8] = bytes.as_ref();
            if data.is_empty() || data.len() > MAX_ICON_BYTES {
                return;
            }
            let Some(mime) = image_mime(data) else {
                return;
            };
            let data_url = format!("data:{mime};base64,{}", base64_encode(data));
            let changed = {
                let mut app = state.borrow_mut();
                match app.tabs.iter_mut().find(|tab| tab.id == id) {
                    Some(tab) if !tab.is_new_tab && !tab.is_mods && !tab.incognito => {
                        if tab.favicon != data_url {
                            tab.favicon = data_url;
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            };
            if changed {
                schedule_sync(&state, false);
            }
        },
    );
}

fn url_origin(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        "https"
    } else if lower.starts_with("http://") {
        "http"
    } else {
        return None;
    };
    let rest = &url[scheme.len() + 3..];
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        None
    } else {
        Some(format!("{scheme}://{host}"))
    }
}

fn refresh_tab(tab: &mut Tab, newtab_url: &str, mods_url: &str) {
    let uri = tab
        .webview
        .uri()
        .map(|value| value.to_string())
        .unwrap_or_default();

    if uri == mods_url {
        tab.is_new_tab = false;
        tab.is_mods = true;
        tab.url.clear();
        tab.title = "GX Mods".to_string();
        tab.favicon = "kestrel-gx.png".to_string();
        return;
    }

    if uri == newtab_url {
        tab.is_new_tab = true;
        tab.is_mods = false;
        tab.url.clear();
        tab.title = if tab.incognito {
            "Private Tab".to_string()
        } else {
            "New Tab".to_string()
        };
        tab.favicon = if tab.incognito {
            String::new()
        } else {
            "kestrel-gx.png".to_string()
        };
        return;
    }

    if uri.is_empty() {
        return;
    }

    tab.is_new_tab = false;
    tab.is_mods = false;
    if tab.url != uri {
        let same_origin = match (url_origin(&tab.url), url_origin(&uri)) {
            (Some(old), Some(new)) => old == new,
            _ => false,
        };
        tab.url = uri;
        if tab.url.starts_with("file://") {
            tab.favicon.clear();
        } else if !same_origin {
            tab.favicon = favicon_fallback(&tab.url).unwrap_or_default();
        }
    }

    let page_title = tab
        .webview
        .title()
        .map(|value| value.to_string())
        .unwrap_or_default();
    if !page_title.trim().is_empty() {
        tab.title = page_title;
    } else if tab.title.is_empty()
        || tab.title == "New Tab"
        || tab.title == "Loading…"
        || tab.title == display_host(&tab.url)
    {
        tab.title = display_host(&tab.url);
    }
}

fn update_tab_from_view(state: &Rc<RefCell<AppState>>, id: u64, view: &WebView, committed: bool) {
    let (newtab_url, mods_url, engine_json, theme_js) = {
        let app = state.borrow();
        (
            app.newtab_url.clone(),
            app.mods_url.clone(),
            serde_json::to_string(&app.engine).unwrap_or_else(|_| "\"google\"".to_string()),
            theme_script(&app.theme, &app.appearance),
        )
    };

    let start_script = {
        let mut app = state.borrow_mut();
        let mut script = None;

        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) {
            if committed {
                refresh_tab(tab, &newtab_url, &mods_url);
            }
            tab.loading = view.is_loading();
            tab.progress = view.estimated_load_progress();

            if tab.is_new_tab {
                script = Some(format!(
                    "{theme_js} window.__engineChanged && window.__engineChanged({engine_json});"
                ));
            } else if tab.is_mods {
                script = Some(theme_js);
            }
        }

        script
    };

    // The borrow of `app` ends before JavaScript runs or signals are emitted.
    if let Some(script) = start_script {
        run_js(view, &script);
    }
}

fn build_content_webview(
    state: &Rc<RefCell<AppState>>,
    id: u64,
    ctx: &WebContext,
    settings: &Settings,
    newtab_url: &str,
    mods_url: &str,
) -> WebView {
    let ucm = UserContentManager::new();
    ucm.register_script_message_handler("kestrel");
    ucm.register_script_message_handler("kestrel_fav");
    ucm.register_script_message_handler("kestrel_ctx");
    let adblock_enabled = state.borrow().adblock;
    ucm.add_script(&UserScript::new(
        &adblock_js(adblock_enabled),
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        &[],
        &[],
    ));
    ucm.add_script(&UserScript::new(
        FAVICON_SCRIPT,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        &[],
        &[],
    ));
    ucm.add_script(&UserScript::new(
        CONTEXT_MENU_SCRIPT,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        &[],
        &[],
    ));

    let webview = WebView::builder()
        .web_context(ctx)
        .settings(settings)
        .user_content_manager(&ucm)
        .build();
    let background = {
        let app = state.borrow();
        hex_to_rgba(&resolved_colors(&app.theme, &app.appearance).bg)
    };
    webview.set_background_color(&background);
    webview.set_hexpand(true);
    webview.set_vexpand(true);

    // Messages from the local start page and GX Mods page only. Remote pages cannot use this bridge.
    {
        let weak_state = Rc::downgrade(state);
        let weak_view = webview.downgrade();
        let expected_newtab = newtab_url.to_string();
        let expected_mods = mods_url.to_string();
        ucm.connect_script_message_received(Some("kestrel"), move |_, result| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let Some(view) = weak_view.upgrade() else {
                return;
            };
            let uri = view
                .uri()
                .map(|value| value.to_string())
                .unwrap_or_default();
            if uri != expected_newtab && uri != expected_mods {
                return;
            }
            let Some(value) = result.js_value() else {
                return;
            };
            if !value.is_string() {
                return;
            }
            if uri == expected_mods {
                handle_mods_message(&state, &value.to_str());
            } else {
                handle_newtab_message(&state, &value.to_str());
            }
        });
    }

    // Favicons reported by the page's icon link, or the site's /favicon.ico fallback.
    {
        let weak_state = Rc::downgrade(state);
        let weak_view = webview.downgrade();
        ucm.connect_script_message_received(Some("kestrel_fav"), move |_, result| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let Some(view) = weak_view.upgrade() else {
                return;
            };
            let Some(value) = result.js_value() else {
                return;
            };
            if !value.is_string() {
                return;
            }
            let Ok(message) = serde_json::from_str::<serde_json::Value>(&value.to_str()) else {
                return;
            };
            let icon = message.get("icon").and_then(|item| item.as_str()).unwrap_or("");
            let fallback = message
                .get("fallback")
                .and_then(|item| item.as_str())
                .unwrap_or("");
            let chosen = if is_web_url(icon) {
                icon.to_string()
            } else if is_web_url(fallback) {
                fallback.to_string()
            } else {
                return;
            };
            let Some(uri) = view.uri().map(|item| item.to_string()) else {
                return;
            };
            let wanted = {
                let mut app = state.borrow_mut();
                let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                if tab.is_new_tab
                    || tab.is_mods
                    || tab.incognito
                    || tab.url != uri
                    || tab.favicon_src == chosen
                {
                    false
                } else {
                    tab.favicon_src = chosen.clone();
                    true
                }
            };
            if wanted {
                fetch_favicon(&state, id, chosen);
            }
        });
    }

    // Actions from the in-page right-click menu for links and images.
    {
        let weak_state = Rc::downgrade(state);
        let weak_view = webview.downgrade();
        ucm.connect_script_message_received(Some("kestrel_ctx"), move |_, result| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let Some(view) = weak_view.upgrade() else {
                return;
            };
            let Some(value) = result.js_value() else {
                return;
            };
            if !value.is_string() {
                return;
            }
            let Ok(message) = serde_json::from_str::<serde_json::Value>(&value.to_str()) else {
                return;
            };
            let action = message
                .get("action")
                .and_then(|item| item.as_str())
                .unwrap_or("");
            let url = message.get("url").and_then(|item| item.as_str()).unwrap_or("");
            if !is_web_url(url) {
                return;
            }
            let url = url.to_string();
            match action {
                "open-tab" => {
                    let incognito = state.borrow().incognito_only;
                    create_tab_mode(&state, Some(url), false, incognito, true);
                }
                "open-window" => open_new_window(&state, Some(url)),
                "open-private" => open_incognito_window(&state, Some(url)),
                "copy" => {
                    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&url);
                }
                "copy-image" => copy_image_to_clipboard(&url),
                "open-here" => {
                    let dark = state.borrow().appearance != "light";
                    load_webview_url(&view, &url, dark);
                }
                _ => {}
            }
        });
    }

    // Right-click actions: open a link in a new tab, a new window or a private window, copy it.
    {
        let link_slot: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let image_slot: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let group = gio::SimpleActionGroup::new();

        let new_tab = gio::SimpleAction::new("open-link-new-tab", None);
        {
            let weak_state = Rc::downgrade(state);
            let slot = Rc::clone(&link_slot);
            new_tab.connect_activate(move |_, _| {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                let url = slot.borrow().clone();
                if url.is_empty() {
                    return;
                }
                // Loads in the background, so the current page stays open.
                let incognito = state.borrow().incognito_only;
                create_tab_mode(&state, Some(url), false, incognito, true);
            });
        }
        group.add_action(&new_tab);

        let new_window = gio::SimpleAction::new("open-link-new-window", None);
        {
            let weak_state = Rc::downgrade(state);
            let slot = Rc::clone(&link_slot);
            new_window.connect_activate(move |_, _| {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                let url = slot.borrow().clone();
                if !url.is_empty() {
                    open_new_window(&state, Some(url));
                }
            });
        }
        group.add_action(&new_window);

        let private_window = gio::SimpleAction::new("open-link-private-window", None);
        {
            let weak_state = Rc::downgrade(state);
            let slot = Rc::clone(&link_slot);
            private_window.connect_activate(move |_, _| {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                let url = slot.borrow().clone();
                if !url.is_empty() {
                    open_incognito_window(&state, Some(url));
                }
            });
        }
        group.add_action(&private_window);

        let copy_link = gio::SimpleAction::new("copy-link-address", None);
        {
            let slot = Rc::clone(&link_slot);
            copy_link.connect_activate(move |_, _| {
                let url = slot.borrow().clone();
                if !url.is_empty() {
                    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(&url);
                }
            });
        }
        group.add_action(&copy_link);

        let image_tab = gio::SimpleAction::new("open-image-new-tab", None);
        {
            let weak_state = Rc::downgrade(state);
            let slot = Rc::clone(&image_slot);
            image_tab.connect_activate(move |_, _| {
                let Some(state) = weak_state.upgrade() else {
                    return;
                };
                let url = slot.borrow().clone();
                if !url.is_empty() {
                    let incognito = state.borrow().incognito_only;
                    create_tab_mode(&state, Some(url), false, incognito, true);
                }
            });
        }
        group.add_action(&image_tab);

        webview.insert_action_group("kctx", Some(&group));
        webview.connect_context_menu(move |_, menu, _event, hit| {
            let link = hit
                .link_uri()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let image = hit
                .image_uri()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let is_link = hit.context_is_link() && is_web_url(&link);
            let is_image = hit.context_is_image() && is_web_url(&image);
            *link_slot.borrow_mut() = if is_link { link } else { String::new() };
            *image_slot.borrow_mut() = if is_image { image } else { String::new() };
            if !is_link && !is_image {
                return false;
            }

            // Use our own labels and order instead of the default link items.
            for item in menu.items() {
                if item.is_separator() {
                    continue;
                }
                match item.stock_action() {
                    ContextMenuAction::OpenLinkInNewWindow
                    | ContextMenuAction::CopyLinkToClipboard
                    | ContextMenuAction::OpenImageInNewWindow
                    | ContextMenuAction::CopyImageUrlToClipboard => menu.remove(&item),
                    _ => {}
                }
            }

            let mut position = 0;
            if is_link {
                for (action, label) in [
                    ("open-link-new-tab", "Open link in new tab"),
                    ("open-link-new-window", "Open link in new window"),
                    ("open-link-private-window", "Open link in private window"),
                    ("copy-link-address", "Copy link address"),
                ] {
                    let Some(act) = group.lookup_action(action) else {
                        continue;
                    };
                    let item = ContextMenuItem::from_gaction(&act, label, None);
                    menu.insert(&item, position);
                    position += 1;
                }
            }
            if is_image {
                let item = ContextMenuItem::from_gaction(&image_tab, "Open image in new tab", None);
                menu.insert(&item, position);
            }
            false
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_load_changed(move |view, event| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            match event {
                LoadEvent::Started => {
                    {
                        let mut app = state.borrow_mut();
                        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) {
                            tab.loading = true;
                            tab.progress = 0.05;
                        }
                    }
                    schedule_sync(&state, false);
                }
                LoadEvent::Redirected => {
                    update_tab_from_view(&state, id, view, true);
                    schedule_sync(&state, false);
                }
                LoadEvent::Committed => {
                    update_tab_from_view(&state, id, view, true);
                    schedule_sync(&state, false);
                }
                LoadEvent::Finished => {
                    {
                        let mut app = state.borrow_mut();
                        if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) {
                            tab.loading = false;
                            tab.progress = 1.0;
                            tab.crashes = 0;
                        }
                    }
                    update_tab_from_view(&state, id, view, true);
                    schedule_sync(&state, false);
                    let (is_mods, is_page, adblock_enabled) = {
                        let app = state.borrow();
                        let tab = app.tabs.iter().find(|tab| tab.id == id);
                        (
                            tab.map(|tab| tab.is_mods).unwrap_or(false),
                            tab.map(|tab| !tab.is_new_tab && !tab.is_mods && is_web_url(&tab.url))
                                .unwrap_or(false),
                            app.adblock,
                        )
                    };
                    if is_mods {
                        push_mods_pages(&state);
                    }
                    if is_page {
                        run_js(view, &adblock_js(adblock_enabled));
                    }
                }
                _ => {}
            }
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_title_notify(move |view| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let changed = {
                let mut app = state.borrow_mut();
                let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                if tab.is_new_tab || tab.is_mods {
                    false
                } else {
                    let title = view
                        .title()
                        .map(|value| value.to_string())
                        .unwrap_or_default();
                    if !title.trim().is_empty() && title != tab.title {
                        tab.title = title;
                        true
                    } else {
                        false
                    }
                }
            };
            if changed {
                schedule_sync(&state, false);
            }
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_uri_notify(move |view| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let (newtab_url, mods_url) = {
                let app = state.borrow();
                (app.newtab_url.clone(), app.mods_url.clone())
            };
            {
                let mut app = state.borrow_mut();
                let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                refresh_tab(tab, &newtab_url, &mods_url);
                tab.loading = view.is_loading();
                tab.progress = view.estimated_load_progress();
            }
            schedule_sync(&state, false);
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_estimated_load_progress_notify(move |view| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let changed = {
                let mut app = state.borrow_mut();
                let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                let loading = view.is_loading();
                let progress = view.estimated_load_progress();
                if tab.loading != loading || (tab.progress - progress).abs() > 0.1 {
                    tab.loading = loading;
                    tab.progress = progress;
                    true
                } else {
                    false
                }
            };
            if changed {
                schedule_sync(&state, false);
            }
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_load_failed(move |_view, _event, failing_uri, error| {
            let Some(state) = weak_state.upgrade() else {
                return false;
            };
            let cancelled = error.matches(NetworkError::Cancelled);
            {
                let mut app = state.borrow_mut();
                if let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) {
                    tab.loading = false;
                    tab.progress = 0.0;
                    if !tab.is_new_tab && (tab.url.is_empty() || tab.url == "about:blank") {
                        tab.url = failing_uri.to_string();
                    }
                }
            }
            schedule_sync(&state, false);
            // A user stop is not an error; do not let WebKit replace the page.
            cancelled
        });
    }

    {
        let weak_state = Rc::downgrade(state);
        webview.connect_decide_policy(move |view, decision, decision_type| {
            if matches!(decision_type, PolicyDecisionType::NavigationAction) {
                let (uri, has_header) = {
                    let nav = decision.downcast_ref::<webkit2gtk::NavigationPolicyDecision>();
                    let action = nav.and_then(|n| n.navigation_action());
                    let request = action.as_ref().and_then(|a| a.request());
                    let uri = request
                        .as_ref()
                        .and_then(|r| r.uri())
                        .map(|v| v.to_string());
                    let has_header = request
                        .as_ref()
                        .and_then(|r| r.http_headers())
                        .map(|h| h.one("Sec-CH-Prefers-Color-Scheme").is_some())
                        .unwrap_or(false);
                    (uri, has_header)
                };

                if let Some(uri) = uri {
                    let dark = weak_state
                        .upgrade()
                        .map(|s| s.borrow().appearance != "light")
                        .unwrap_or(false);
                    if dark && is_google_search_url(&uri) && !has_header {
                        decision.ignore();
                        load_webview_url(view, &uri, true);
                        return true;
                    }
                }
                return false;
            }

            if !matches!(decision_type, PolicyDecisionType::NewWindowAction) {
                return false;
            }

            let uri = decision
                .downcast_ref::<webkit2gtk::NavigationPolicyDecision>()
                .and_then(|nav| nav.navigation_action())
                .and_then(|action| action.request())
                .and_then(|request| request.uri())
                .map(|value| value.to_string());
            decision.ignore();

            if let Some(uri) = uri {
                if is_web_url(&uri) {
                    if let Some(state) = weak_state.upgrade() {
                        create_tab(&state, Some(uri), false);
                    }
                }
            }
            true
        });
    }

    // A tab that crashes or hits the memory limit reloads by itself. Background tabs unload and reload on open.
    {
        let weak_state = Rc::downgrade(state);
        webview.connect_web_process_terminated(move |view, _reason| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let reload = {
                let mut app = state.borrow_mut();
                let active_id = app.active;
                let newtab_url = app.newtab_url.clone();
                let mods_url = app.mods_url.clone();
                let dark = app.appearance != "light";
                let Some(tab) = app.tabs.iter_mut().find(|tab| tab.id == id) else {
                    return;
                };
                if tab.discarded {
                    // This termination was asked for by the tab manager.
                    return;
                }
                tab.loading = false;
                tab.progress = 0.0;
                if active_id == Some(id) && tab.crashes < 2 {
                    tab.crashes += 1;
                    tab.loading = true;
                    tab.progress = 0.05;
                    Some((tab_load_target(tab, &newtab_url, &mods_url), dark))
                } else {
                    tab.discarded = true;
                    None
                }
            };
            if let Some((target, dark)) = reload {
                load_webview_url(view, &target, dark);
                discard_background_tabs(&state);
            }
            schedule_sync(&state, false);
        });
    }

    webview.connect_permission_request(|_, request| {
        request.deny();
        true
    });

    webview.connect_create(|_, _| None);

    webview
}

/// Unload the least recently used background pages while more than the RAM budget stay loaded.
fn discard_background_tabs(state: &Rc<RefCell<AppState>>) {
    let limit = loaded_tab_limit();
    let mut terminate: Vec<WebView> = Vec::new();
    {
        let mut app = state.borrow_mut();
        let active_id = app.active;
        let mut loaded: Vec<(u64, usize)> = app
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, tab)| {
                !tab.discarded
                    && !tab.is_new_tab
                    && !tab.is_mods
                    && is_web_url(&tab.url)
                    && tab.webview.uri().is_some()
            })
            .map(|(index, tab)| (tab.last_used, index))
            .collect();
        if loaded.len() <= limit {
            return;
        }
        loaded.sort_by_key(|(used, _)| *used);
        let mut excess = loaded.len() - limit;
        for (_, index) in loaded {
            if excess == 0 {
                break;
            }
            if Some(app.tabs[index].id) == active_id {
                continue;
            }
            excess -= 1;
            let tab = &mut app.tabs[index];
            tab.discarded = true;
            tab.loading = false;
            tab.progress = 0.0;
            terminate.push(tab.webview.clone());
        }
    }
    for webview in terminate {
        webview.terminate_web_process();
    }
}

/// Load a tab again when it was unloaded to save RAM.
fn load_discarded_tab(state: &Rc<RefCell<AppState>>, id: u64) {
    let pending = {
        let mut app = state.borrow_mut();
        let Some(index) = tab_index(&app.tabs, id) else {
            return;
        };
        if !app.tabs[index].discarded {
            return;
        }
        let newtab_url = app.newtab_url.clone();
        let mods_url = app.mods_url.clone();
        let target = tab_load_target(&app.tabs[index], &newtab_url, &mods_url);
        let tab = &mut app.tabs[index];
        tab.discarded = false;
        tab.loading = true;
        tab.progress = 0.05;
        (tab.webview.clone(), target, app.appearance != "light")
    };
    load_webview_url(&pending.0, &pending.1, pending.2);
}

fn create_tab_mode(
    state: &Rc<RefCell<AppState>>,
    url: Option<String>,
    focus_address: bool,
    incognito: bool,
    deferred: bool,
) {
    let id = {
        let app = state.borrow();
        let id = app.shared.next_id.get();
        app.shared.next_id.set(id + 1);
        id
    };
    let (ctx, settings, newtab_url, mods_url) = {
        let app = state.borrow();
        let ctx = if incognito {
            let mut slot = app.shared.incognito_ctx.borrow_mut();
            if slot.is_none() {
                // Private windows are rare; start their separate engine only when first needed.
                let ctx = WebContext::new_ephemeral();
                ctx.set_preferred_languages(&["en-US", "en", "bn"]);
                // Private cookies stay in memory only: never set persistent cookie storage
                // on this context, and start it with no cookies left over.
                if let Some(manager) = ctx.cookie_manager() {
                    manager.delete_all_cookies();
                }
                *slot = Some(ctx);
            }
            slot.clone().unwrap_or_else(WebContext::new_ephemeral)
        } else {
            app.content_ctx.clone()
        };
        (
            ctx,
            app.content_settings.clone(),
            app.newtab_url.clone(),
            app.mods_url.clone(),
        )
    };

    let webview = build_content_webview(
        state,
        id,
        &ctx,
        &settings,
        &newtab_url,
        &mods_url,
    );

    let (title, display_url, favicon, is_new_tab, is_mods, load_target) = match url {
        Some(target) if target == mods_url => (
            "GX Mods".to_string(),
            String::new(),
            "kestrel-gx.png".to_string(),
            false,
            true,
            mods_url.clone(),
        ),
        Some(target) if !target.trim().is_empty() => {
            let target = target.trim().to_string();
            let icon = favicon_fallback(&target).unwrap_or_default();
            (display_host(&target), target.clone(), icon, false, false, target)
        }
        _ => (
            if incognito {
                "Private Tab".to_string()
            } else {
                "New Tab".to_string()
            },
            String::new(),
            if incognito {
                String::new()
            } else {
                "kestrel-gx.png".to_string()
            },
            true,
            false,
            newtab_url,
        ),
    };

    {
        let mut app = state.borrow_mut();
        // A tab opened in the background must not hide the page that is on screen.
        if !deferred {
            if let Some(old_id) = app.active {
                if let Some(index) = tab_index(&app.tabs, old_id) {
                    app.tabs[index].webview.set_visible(false);
                }
            }
        }

        app.content_box.pack_start(&webview, true, true, 0);
        webview.show_all();
        webview.set_visible(!deferred);

        let used = app.shared.use_counter.get() + 1;
        app.shared.use_counter.set(used);
        app.tabs.push(Tab {
            id,
            webview: webview.clone(),
            title,
            url: display_url,
            favicon,
            is_new_tab,
            is_mods,
            incognito,
            favicon_src: String::new(),
            loading: false,
            progress: 0.0,
            discarded: deferred,
            last_used: used,
            crashes: 0,
        });
        if !deferred {
            app.active = Some(id);
        }
    }

    if deferred {
        schedule_sync(state, false);
        return;
    }

    let dark = state.borrow().appearance != "light";
    load_webview_url(&webview, &load_target, dark);
    discard_background_tabs(state);
    sync_state(state, focus_address);

    if focus_address {
        focus_address_bar(state);
    } else {
        webview.grab_focus();
    }
}

fn create_tab(state: &Rc<RefCell<AppState>>, url: Option<String>, focus_address: bool) {
    // A private window only holds private tabs.
    let incognito = state.borrow().incognito_only;
    create_tab_mode(state, url, focus_address, incognito, false);
}

fn close_tab(state: &Rc<RefCell<AppState>>, id: u64) {
    enum AfterClose {
        Keep,
        Activate(u64),
        CloseWindow,
    }

    let after = {
        let mut app = state.borrow_mut();
        let Some(index) = tab_index(&app.tabs, id) else {
            return;
        };
        let was_active = app.active == Some(id);
        let removed = app.tabs.remove(index);
        app.content_box.remove(&removed.webview);

        if app.tabs.is_empty() {
            app.active = None;
            AfterClose::CloseWindow
        } else if was_active {
            let next_index = if index < app.tabs.len() {
                index
            } else {
                app.tabs.len() - 1
            };
            let next_id = app.tabs[next_index].id;
            app.active = Some(next_id);
            app.tabs[next_index].webview.set_visible(true);
            AfterClose::Activate(next_id)
        } else {
            AfterClose::Keep
        }
    };

    match after {
        AfterClose::CloseWindow => {
            let ui = state.borrow().ui_webview.clone();
            if let Some(window) = ui
                .toplevel()
                .and_then(|widget| widget.downcast::<gtk::Window>().ok())
            {
                window.close();
            }
        }
        AfterClose::Activate(next_id) => {
            load_discarded_tab(state, next_id);
            discard_background_tabs(state);
            sync_state(state, false);
            if let Some(webview) = active_webview(state) {
                webview.grab_focus();
            }
        }
        AfterClose::Keep => sync_state(state, false),
    }
}

fn activate_tab(state: &Rc<RefCell<AppState>>, id: u64, focus_address: bool) {
    let target = {
        let mut app = state.borrow_mut();
        let Some(index) = tab_index(&app.tabs, id) else {
            return;
        };

        if let Some(old_id) = app.active {
            if old_id != id {
                if let Some(old_index) = tab_index(&app.tabs, old_id) {
                    app.tabs[old_index].webview.set_visible(false);
                }
            }
        }
        app.tabs[index].webview.set_visible(true);
        app.active = Some(id);
        let used = app.shared.use_counter.get() + 1;
        app.shared.use_counter.set(used);
        app.tabs[index].last_used = used;
        app.tabs[index].webview.clone()
    };

    load_discarded_tab(state, id);
    discard_background_tabs(state);
    sync_state(state, false);
    if focus_address {
        focus_address_bar(state);
    } else {
        target.grab_focus();
    }
}

fn cycle_tab(state: &Rc<RefCell<AppState>>, delta: isize) {
    let next_id = {
        let app = state.borrow();
        if app.tabs.is_empty() {
            return;
        }
        let current = app
            .active
            .and_then(|id| tab_index(&app.tabs, id))
            .unwrap_or(0) as isize;
        let count = app.tabs.len() as isize;
        let next = ((current + delta) % count + count) % count;
        app.tabs[next as usize].id
    };
    activate_tab(state, next_id, false);
}

fn navigate_active_url(state: &Rc<RefCell<AppState>>, destination: &str) {
    let target = {
        let mut app = state.borrow_mut();
        let Some(id) = app.active else {
            return;
        };
        let Some(index) = tab_index(&app.tabs, id) else {
            return;
        };

        {
            let tab = &mut app.tabs[index];
            tab.is_new_tab = false;
            tab.is_mods = false;
            tab.url = destination.to_string();
            tab.favicon = favicon_fallback(destination).unwrap_or_default();
            tab.title = display_host(destination);
            tab.loading = true;
            tab.progress = 0.05;
            tab.discarded = false;
            tab.crashes = 0;
        }
        let webview = app.tabs[index].webview.clone();
        drop(app);
        sync_state(state, false);
        webview
    };

    let dark = state.borrow().appearance != "light";
    load_webview_url(&target, destination, dark);
    target.grab_focus();
}

fn navigate_active_input(state: &Rc<RefCell<AppState>>, raw: &str) {
    let engine = state.borrow().engine.clone();
    match resolve_input(raw, &engine) {
        Some(destination) => navigate_active_url(state, &destination),
        None => sync_state(state, false),
    }
}

fn search_from_newtab(state: &Rc<RefCell<AppState>>, query: &str) {
    let query = query.trim();
    if query.is_empty() {
        return;
    }
    let destination = {
        let app = state.borrow();
        search_url(&app.engine, query)
    };
    navigate_active_url(state, &destination);
}

fn go_home(state: &Rc<RefCell<AppState>>) {
    let target = {
        let mut app = state.borrow_mut();
        let Some(id) = app.active else {
            return;
        };
        let Some(index) = tab_index(&app.tabs, id) else {
            return;
        };
        let newtab_url = app.newtab_url.clone();
        {
            let tab = &mut app.tabs[index];
            tab.is_new_tab = true;
            tab.is_mods = false;
            tab.url.clear();
            tab.title = if tab.incognito {
                "Private Tab".to_string()
            } else {
                "New Tab".to_string()
            };
            tab.favicon = if tab.incognito {
                String::new()
            } else {
                "kestrel-gx.png".to_string()
            };
            tab.loading = true;
            tab.progress = 0.05;
            tab.discarded = false;
            tab.crashes = 0;
        }
        let webview = app.tabs[index].webview.clone();
        drop(app);
        sync_state(state, false);
        (webview, newtab_url)
    };

    target.0.load_uri(&target.1);
    target.0.grab_focus();
}

fn set_engine(state: &Rc<RefCell<AppState>>, engine_id: &str) {
    let Some(engine) = find_engine(engine_id) else {
        return;
    };

    let mut changed = false;
    let mut start_pages: Vec<(WebView, String)> = Vec::new();
    let engine_json = serde_json::to_string(engine.id).unwrap_or_else(|_| "\"google\"".to_string());
    let script = format!("window.__engineChanged && window.__engineChanged({engine_json});");
    for win in live_states(state) {
        let mut app = win.borrow_mut();
        if app.engine == engine.id {
            continue;
        }
        changed = true;
        app.engine = engine.id.to_string();
        for tab in app.tabs.iter().filter(|tab| tab.is_new_tab) {
            start_pages.push((tab.webview.clone(), script.clone()));
        }
    }
    if !changed {
        return;
    }

    persist_settings(state);

    for (webview, script) in start_pages {
        webview.evaluate_javascript(&script, None, None, None::<&gio::Cancellable>, |_| {});
    }

    for win in live_states(state) {
        sync_state(&win, false);
    }
}

fn handle_newtab_message(state: &Rc<RefCell<AppState>>, json: &str) {
    let Ok(message) = serde_json::from_str::<UiMessage>(json) else {
        return;
    };
    match message.action.as_str() {
        "setEngine" => {
            if let Some(value) = message.value {
                set_engine(state, &value);
            }
        }
        "search" => {
            if let Some(value) = message.value {
                search_from_newtab(state, &value);
            }
        }
        "openMods" => open_mods_page(state),
        "toggleAppearance" => toggle_appearance(state),
        "home" => go_home(state),
        _ => {}
    }
}

fn open_mods_page(state: &Rc<RefCell<AppState>>) {
    let existing = {
        let app = state.borrow();
        app.tabs.iter().find(|tab| tab.is_mods).map(|tab| tab.id)
    };
    if let Some(id) = existing {
        activate_tab(state, id, false);
        return;
    }
    let mods_url = {
        let mut app = state.borrow_mut();
        app.mods_notice = None;
        app.mods_url.clone()
    };
    create_tab(state, Some(mods_url), false);
}

fn set_mod(state: &Rc<RefCell<AppState>>, mod_id: &str) {
    let found = {
        let app = state.borrow();
        let mut all = builtin_mods();
        all.extend(app.installed_mods.iter().cloned());
        all.into_iter().find(|item| item.id == mod_id)
    };
    let Some(gx) = found else {
        let note = Some((true, format!("Theme \"{mod_id}\" was not found.")));
        for win in live_states(state) {
            win.borrow_mut().mods_notice = note.clone();
        }
        push_mods_pages(state);
        return;
    };
    let name = gx.name.clone();
    let mut changed = false;
    for win in live_states(state) {
        let mut app = win.borrow_mut();
        if app.theme.id != gx.id {
            app.theme = gx.clone();
            changed = true;
        }
        app.mods_notice = Some((false, format!("Applied \"{name}\".")));
    }
    if changed {
        persist_settings(state);
    }
    apply_theme(state);
}

fn remove_mod(state: &Rc<RefCell<AppState>>, mod_id: &str) {
    let outcome = {
        let mut app = state.borrow_mut();
        if let Some(pos) = app.installed_mods.iter().position(|item| item.id == mod_id) {
            let removed = app.installed_mods.remove(pos);
            let was_active = app.theme.id == removed.id;
            Some((removed.id, removed.name, was_active))
        } else {
            app.mods_notice = Some((true, "Built-in themes cannot be removed.".to_string()));
            None
        }
    };
    match outcome {
        Some((id, name, was_active)) => {
            let _ = fs::remove_file(mods_dir().join(format!("{id}.gxmod")));
            let fallback = default_mod();
            let note = if was_active {
                format!("Removed \"{name}\". Switched to \"{}\".", fallback.name)
            } else {
                format!("Removed \"{name}\".")
            };
            for win in live_states(state) {
                let mut app = win.borrow_mut();
                app.installed_mods.retain(|item| item.id != id);
                if was_active {
                    app.theme = fallback.clone();
                }
                app.mods_notice = Some((false, note.clone()));
            }
            if was_active {
                persist_settings(state);
                apply_theme(state);
            } else {
                push_mods_pages(state);
            }
        }
        None => push_mods_pages(state),
    }
}

fn install_mod_action(state: &Rc<RefCell<AppState>>) {
    let Some(window) = main_window(state) else {
        return;
    };
    let dialog = gtk::FileChooserDialog::new(
        Some("Install GX Mod"),
        Some(&window),
        gtk::FileChooserAction::Open,
    );
    dialog.add_button("Cancel", gtk::ResponseType::Cancel);
    dialog.add_button("Install", gtk::ResponseType::Accept);
    dialog.set_modal(true);
    dialog.set_default_response(gtk::ResponseType::Accept);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Kestrel GX mods (*.gxmod, *.json)"));
    filter.add_pattern("*.gxmod");
    filter.add_pattern("*.json");
    dialog.add_filter(filter);
    let all_filter = gtk::FileFilter::new();
    all_filter.set_name(Some("All files"));
    all_filter.add_pattern("*");
    dialog.add_filter(all_filter);

    let response = dialog.run();
    let path = if response == gtk::ResponseType::Accept {
        dialog.file().and_then(|file| file.path())
    } else {
        None
    };
    dialog.close();

    let Some(path) = path else {
        return;
    };
    let result = install_mod_from_path(&path);
    for win in live_states(state) {
        let mut app = win.borrow_mut();
        match &result {
            Ok(gx) => {
                if let Some(existing) = app.installed_mods.iter_mut().find(|item| item.id == gx.id) {
                    *existing = gx.clone();
                } else {
                    app.installed_mods.push(gx.clone());
                }
                app.installed_mods
                    .sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                app.mods_notice = Some((
                    false,
                    format!("Installed \"{}\". Click Apply to use it.", gx.name),
                ));
            }
            Err(message) => app.mods_notice = Some((true, message.clone())),
        }
    }
    push_mods_pages(state);
}

fn handle_mods_message(state: &Rc<RefCell<AppState>>, json: &str) {
    let Ok(message) = serde_json::from_str::<UiMessage>(json) else {
        return;
    };
    match message.action.as_str() {
        "refreshMods" => push_mods_pages(state),
        "installMod" => install_mod_action(state),
        "applyMod" => {
            if let Some(value) = message.value {
                set_mod(state, &value);
            }
        }
        "removeMod" => {
            if let Some(value) = message.value {
                remove_mod(state, &value);
            }
        }
        "toggleAppearance" => toggle_appearance(state),
        "home" => go_home(state),
        _ => {}
    }
}

fn main_window(state: &Rc<RefCell<AppState>>) -> Option<gtk::Window> {
    let ui = state.borrow().ui_webview.clone();
    ui.toplevel()
        .and_then(|widget| widget.downcast::<gtk::Window>().ok())
}

fn handle_ui_message(state: &Rc<RefCell<AppState>>, json: &str) {
    let Ok(message) = serde_json::from_str::<UiMessage>(json) else {
        return;
    };

    match message.action.as_str() {
        "navigate" => {
            if let Some(value) = message.value {
                navigate_active_input(state, &value);
            }
        }
        "newTab" => create_tab(state, None, true),
        "closeTab" => {
            if let Some(id) = message.id {
                close_tab(state, id);
            }
        }
        "activateTab" => {
            if let Some(id) = message.id {
                activate_tab(state, id, false);
            }
        }
        "back" => {
            if let Some(webview) = active_webview(state) {
                if webview.can_go_back() {
                    webview.go_back();
                }
            }
        }
        "forward" => {
            if let Some(webview) = active_webview(state) {
                if webview.can_go_forward() {
                    webview.go_forward();
                }
            }
        }
        "reload" => {
            if let Some(webview) = active_webview(state) {
                webview.reload();
            }
        }
        "stop" => {
            if let Some(webview) = active_webview(state) {
                webview.stop_loading();
            }
        }
        "home" => go_home(state),
        "openMods" => open_mods_page(state),
        "newIncognitoTab" => {
            if state.borrow().incognito_only {
                create_tab_mode(state, None, true, true, false);
            } else {
                open_incognito_window(state, None);
            }
        }
        "toggleAdblock" => toggle_adblock(state),
        "toggleAppearance" => toggle_appearance(state),
        "setEngine" => {
            if let Some(value) = message.value {
                set_engine(state, &value);
            }
        }
        "window" => {
            if let Some(window) = main_window(state) {
                match message.value.as_deref() {
                    Some("minimize") => window.iconify(),
                    Some("maximize") => {
                        if window.is_maximized() {
                            window.unmaximize();
                        } else {
                            window.maximize();
                        }
                    }
                    Some("close") => window.close(),
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn install_css() {
    let provider = gtk::CssProvider::new();
    let css = b"window { background-color: #07080b; } eventbox { background-color: transparent; }";
    let _ = provider.load_from_data(css);
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn add_drag_grip(
    overlay: &gtk::Overlay,
    window: &gtk::Window,
    halign: gtk::Align,
    valign: gtk::Align,
    margin_end: i32,
    margin_top: i32,
    width: i32,
    height: i32,
) {
    let grip = gtk::EventBox::new();
    grip.set_size_request(width, height);
    grip.set_halign(halign);
    grip.set_valign(valign);
    if margin_end != 0 {
        grip.set_margin_end(margin_end);
    }
    if margin_top != 0 {
        grip.set_margin_top(margin_top);
    }
    grip.set_visible_window(true);
    grip.set_above_child(true);
    grip.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    overlay.add_overlay(&grip);

    let weak_window = window.downgrade();
    grip.connect_button_press_event(move |_, event| {
        if event.button() != 1 {
            return glib::Propagation::Proceed;
        }
        if let Some(window) = weak_window.upgrade() {
            if let Some(gdk_window) = window.window() {
                let (root_x, root_y) = event.root();
                gdk_window.begin_move_drag(
                    1,
                    root_x as i32,
                    root_y as i32,
                    event.time(),
                );
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
}

fn add_resize_grip(
    overlay: &gtk::Overlay,
    window: &gtk::Window,
    edge: gdk::WindowEdge,
    halign: gtk::Align,
    valign: gtk::Align,
    width: i32,
    height: i32,
) {
    let grip = gtk::EventBox::new();
    grip.set_size_request(width, height);
    grip.set_halign(halign);
    grip.set_valign(valign);
    grip.set_visible_window(true);
    grip.set_above_child(true);
    grip.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    overlay.add_overlay(&grip);

    let weak_window = window.downgrade();
    grip.connect_button_press_event(move |_, event| {
        if event.button() != 1 {
            return glib::Propagation::Proceed;
        }
        if let Some(window) = weak_window.upgrade() {
            if let Some(gdk_window) = window.window() {
                let (root_x, root_y) = event.root();
                gdk_window.begin_resize_drag(
                    edge,
                    1,
                    root_x as i32,
                    root_y as i32,
                    event.time(),
                );
                return glib::Propagation::Stop;
            }
        }
        glib::Propagation::Proceed
    });
}

fn main() {
    // Use the GPU compositor and multi-process rendering for smooth scrolling.
    // Set KESTREL_SOFTWARE_RENDER=1 to fall back to software rendering on broken drivers.
    let software_render = std::env::var_os("KESTREL_SOFTWARE_RENDER").is_some();
    if software_render {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        std::env::set_var("LIBGL_ALWAYS_SOFTWARE", "1");
    }
    if let Err(error) = gtk::init() {
        eprintln!("kestrel-gx: cannot start GTK: {error}");
        std::process::exit(1);
    }

    glib::set_application_name("Kestrel GX");
    glib::set_prgname(Some("kestrel-gx"));

    install_css();

    let stored = load_settings();
    let engine = find_engine(&stored.engine)
        .map(|engine| engine.id.to_string())
        .unwrap_or_else(|| "google".to_string());
    let appearance = if stored.appearance == "light" {
        "light".to_string()
    } else {
        "dark".to_string()
    };
    apply_native_appearance(&appearance);
    let installed_mods = load_installed_mods();
    let theme = {
        let mut all = builtin_mods();
        all.extend(installed_mods.iter().cloned());
        find_mod(&all, &stored.theme)
            .cloned()
            .unwrap_or_else(default_mod)
    };
    let boot_argument = std::env::args().skip(1).find(|arg| !arg.starts_with('-'));
    let start_url = boot_argument
        .as_deref()
        .and_then(|arg| resolve_input(arg, &engine));
    let focus_start = start_url.is_none();

    // Page engine context and settings, shared by all tabs.
    // Keep the engine memory budget in line with the machine RAM so low-end systems stay responsive.
    let mut pressure = webkit2gtk::MemoryPressureSettings::new();
    let pressure_limit = (total_memory_mb() / 3).clamp(768, 2048) as u32;
    pressure.set_memory_limit(pressure_limit);
    pressure.set_poll_interval(15.0);
    let content_ctx = WebContext::builder()
        .memory_pressure_settings(&pressure)
        .build();
    content_ctx.set_cache_model(CacheModel::WebBrowser);
    content_ctx.set_preferred_languages(&["en-US", "en", "bn"]);
    // Save cookies to disk so site logins stay active after the browser closes.
    // The private window uses its own ephemeral context, so its cookies are never written.
    if let Some(manager) = content_ctx.cookie_manager() {
        let dir = data_dir();
        let _ = fs::create_dir_all(&dir);
        manager.set_persistent_storage(
            &dir.join("cookies.sqlite").to_string_lossy(),
            CookiePersistentStorage::Sqlite,
        );
    }
    let content_settings = Settings::builder()
        .enable_javascript(true)
        .enable_webgl(true)
        .enable_html5_local_storage(true)
        .enable_html5_database(false)
        .enable_webaudio(true)
        .enable_smooth_scrolling(true)
        .enable_page_cache(true)
        .enable_developer_extras(false)
        .enable_plugins(false)
        .enable_media_capabilities(false)
        .enable_offline_web_application_cache(false)
        .enable_back_forward_navigation_gestures(true)
        .enable_java(false)
        .enable_encrypted_media(false)
        .enable_media_stream(false)
        .enable_webrtc(false)
        .enable_caret_browsing(false)
        .enable_spatial_navigation(false)
        .enable_tabs_to_links(false)
        .enable_mock_capture_devices(false)
        .hardware_acceleration_policy(if software_render {
            webkit2gtk::HardwareAccelerationPolicy::Never
        } else {
            webkit2gtk::HardwareAccelerationPolicy::Always
        })
        .build();
    content_settings
        .set_user_agent_with_application_details(Some("KestrelGX"), Some("1.0.0"));

    let newtab_url = path_to_file_url(&asset_path("newtab.html"));
    let mods_url = path_to_file_url(&asset_path("mods.html"));

    let shared = Rc::new(SharedState {
        windows: RefCell::new(Vec::new()),
        incognito_ctx: RefCell::new(None),
        next_id: Cell::new(1),
        use_counter: Cell::new(0),
    });

    let state = create_window(WindowConfig {
        engine,
        theme,
        appearance,
        adblock: stored.adblock,
        installed_mods,
        mods_notice: None,
        newtab_url,
        mods_url,
        content_ctx,
        content_settings,
        shared: Rc::clone(&shared),
        incognito_only: false,
    });

    // Restore the previous session, or open the first tab.
    // Restored tabs stay unloaded until they are opened, so a big session starts fast.
    if let Some(session) = load_session() {
        for url in &session.tabs {
            if is_google_domain(url) {
                continue;
            }
            if url.trim().is_empty() {
                create_tab_mode(&state, None, false, false, true);
            } else {
                create_tab_mode(&state, Some(url.clone()), false, false, true);
            }
        }
        if state.borrow().tabs.is_empty() {
            create_tab(&state, start_url.clone(), focus_start);
        } else {
            let active_index = session.active.min(state.borrow().tabs.len().saturating_sub(1));
            let target_id = state.borrow().tabs.get(active_index).map(|tab| tab.id);
            if let Some(id) = target_id {
                activate_tab(&state, id, false);
            }
            if let Some(url) = start_url {
                create_tab(&state, Some(url), focus_start);
            }
        }
    } else {
        create_tab(&state, start_url, focus_start);
    }

    // Unload old background tabs when more than the RAM budget stay loaded.
    {
        let weak_shared = Rc::downgrade(&shared);
        glib::timeout_add_seconds_local(15, move || {
            if let Some(shared) = weak_shared.upgrade() {
                let states: Vec<_> = shared
                    .windows
                    .borrow()
                    .iter()
                    .filter_map(|weak| weak.upgrade())
                    .collect();
                for state in states {
                    discard_background_tabs(&state);
                }
            }
            glib::ControlFlow::Continue
        });
    }

    gtk::main();
}

fn live_states(state: &Rc<RefCell<AppState>>) -> Vec<Rc<RefCell<AppState>>> {
    let shared = state.borrow().shared.clone();
    let list = shared.windows.borrow();
    list.iter().filter_map(|weak| weak.upgrade()).collect()
}

fn clear_incognito(shared: &Rc<SharedState>) {
    let ctx = shared.incognito_ctx.borrow_mut().take();
    if let Some(ctx) = ctx {
        if let Some(manager) = ctx.cookie_manager() {
            manager.delete_all_cookies();
        }
        // Wipe every kind of private data at once: cookies, local storage, session
        // storage, IndexedDB, service workers, HSTS and caches.
        if let Some(data) = ctx.website_data_manager() {
            data.clear(
                WebsiteDataTypes::ALL,
                glib::TimeSpan(0),
                None::<&gio::Cancellable>,
                |_| {},
            );
        }
        ctx.clear_cache();
    }
}

fn close_window_state(state: &Rc<RefCell<AppState>>) {
    let (incognito_only, shared) = {
        let app = state.borrow();
        (app.incognito_only, app.shared.clone())
    };
    if !incognito_only {
        save_session(state);
    }
    {
        let mut list = shared.windows.borrow_mut();
        list.retain(|weak| match weak.upgrade() {
            Some(other) => !Rc::ptr_eq(&other, state),
            None => false,
        });
    }
    // Clear private data when the last private window is gone.
    let any_incognito = shared
        .windows
        .borrow()
        .iter()
        .filter_map(|weak| weak.upgrade())
        .any(|win| win.borrow().incognito_only);
    if !any_incognito {
        clear_incognito(&shared);
    }
    let any_window = shared
        .windows
        .borrow()
        .iter()
        .any(|weak| weak.upgrade().is_some());
    if !any_window {
        gtk::main_quit();
    }
}

fn window_config(state: &Rc<RefCell<AppState>>, incognito_only: bool) -> WindowConfig {
    let app = state.borrow();
    WindowConfig {
        engine: app.engine.clone(),
        theme: app.theme.clone(),
        appearance: app.appearance.clone(),
        adblock: app.adblock,
        installed_mods: app.installed_mods.clone(),
        mods_notice: app.mods_notice.clone(),
        newtab_url: app.newtab_url.clone(),
        mods_url: app.mods_url.clone(),
        content_ctx: app.content_ctx.clone(),
        content_settings: app.content_settings.clone(),
        shared: app.shared.clone(),
        incognito_only,
    }
}

/// Open the private window, or bring it to the front if it is already open.
fn open_incognito_window(state: &Rc<RefCell<AppState>>, url: Option<String>) {
    for other in live_states(state) {
        if other.borrow().incognito_only {
            if let Some(window) = main_window(&other) {
                window.present();
            }
            if let Some(link) = url {
                create_tab_mode(&other, Some(link), false, true, false);
            }
            return;
        }
    }
    let cfg = window_config(state, true);
    let private_state = create_window(cfg);
    let focus = url.is_none();
    create_tab_mode(&private_state, url, focus, true, false);
}

/// Open a new normal window with the given link, or with its own home tab.
fn open_new_window(state: &Rc<RefCell<AppState>>, url: Option<String>) {
    let cfg = window_config(state, false);
    let new_state = create_window(cfg);
    let focus = url.is_none();
    create_tab_mode(&new_state, url, focus, false, false);
}

fn create_window(cfg: WindowConfig) -> Rc<RefCell<AppState>> {
    let WindowConfig {
        engine,
        theme,
        appearance,
        adblock,
        installed_mods,
        mods_notice,
        newtab_url,
        mods_url,
        content_ctx,
        content_settings,
        shared,
        incognito_only,
    } = cfg;

    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(if incognito_only {
        "Kestrel GX Private"
    } else {
        "Kestrel GX"
    });
    window.set_default_size(WINDOW_WIDTH, WINDOW_HEIGHT);
    window.set_size_request(900, 600);
    window.set_decorated(false);
    window.set_position(gtk::WindowPosition::Center);

    let icon_path = asset_path("kestrel-gx.png");
    if icon_path.exists() {
        let _ = window.set_icon_from_file(&icon_path);
    }

    let overlay = gtk::Overlay::new();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    overlay.add(&root);

    let ui_url = path_to_file_url(&asset_path("ui.html"));

    // Chrome UI runs in its own ephemeral web view.
    let ui_ctx = WebContext::new_ephemeral();
    let ui_settings = Settings::builder()
        .enable_javascript(true)
        .enable_webgl(false)
        .enable_html5_local_storage(false)
        .enable_html5_database(false)
        .enable_page_cache(false)
        .enable_developer_extras(false)
        .build();
    let ui_ucm = UserContentManager::new();
    ui_ucm.register_script_message_handler("kestrel_ui");
    let ui_webview = WebView::builder()
        .web_context(&ui_ctx)
        .settings(&ui_settings)
        .user_content_manager(&ui_ucm)
        .build();
    ui_webview.set_size_request(-1, CHROME_HEIGHT);
    ui_webview.set_hexpand(true);
    let boot_bg = hex_to_rgba(&resolved_colors(&theme, &appearance).bg);
    ui_webview.set_background_color(&boot_bg);

    let content_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content_box.set_hexpand(true);
    content_box.set_vexpand(true);

    root.pack_start(&ui_webview, false, false, 0);
    root.pack_start(&content_box, true, true, 0);
    window.add(&overlay);

    let state = Rc::new(RefCell::new(AppState {
        ui_webview: ui_webview.clone(),
        content_box: content_box.clone(),
        tabs: Vec::new(),
        active: None,
        engine,
        theme,
        appearance,
        adblock,
        installed_mods,
        mods_notice,
        newtab_url,
        mods_url,
        content_ctx,
        content_settings,
        shared: Rc::clone(&shared),
        incognito_only,
        sync_scheduled: false,
        sync_focus: false,
    }));
    {
        let mut list = shared.windows.borrow_mut();
        list.retain(|weak| weak.upgrade().is_some());
        list.push(Rc::downgrade(&state));
    }

    // UI bridge.
    {
        let weak_state = Rc::downgrade(&state);
        ui_ucm.connect_script_message_received(Some("kestrel_ui"), move |_, result| {
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let Some(value) = result.js_value() else {
                return;
            };
            if !value.is_string() {
                return;
            }
            handle_ui_message(&state, &value.to_str());
        });
    }

    // UI keeps its local chrome page; it must not navigate like a web tab.
    {
        let allowed_url = ui_url.clone();
        ui_webview.connect_decide_policy(move |_view, decision, decision_type| {
            if !matches!(decision_type, PolicyDecisionType::NavigationAction) {
                return false;
            }
            let uri = decision
                .downcast_ref::<webkit2gtk::NavigationPolicyDecision>()
                .and_then(|nav| nav.navigation_action())
                .and_then(|action| action.request())
                .and_then(|request| request.uri())
                .map(|value| value.to_string());
            if uri.as_deref() != Some(allowed_url.as_str()) {
                decision.ignore();
                return true;
            }
            false
        });
    }
    ui_webview.connect_create(|_, _| None);
    ui_webview.connect_permission_request(|_, request| {
        request.deny();
        true
    });
    ui_webview.connect_load_failed(|_, _, uri, error| {
        eprintln!("kestrel-gx: failed to load chrome UI ({uri}): {error}");
        false
    });
    {
        let weak_state = Rc::downgrade(&state);
        ui_webview.connect_load_changed(move |_view, event| {
            if !matches!(event, LoadEvent::Finished) {
                return;
            }
            let Some(state) = weak_state.upgrade() else {
                return;
            };
            let focus_address = state
                .borrow()
                .active_tab()
                .map(|tab| tab.is_new_tab)
                .unwrap_or(false);
            push_theme_to_ui(&state);
            sync_state(&state, focus_address);
        });
    }

    // Window drag zones and resize borders.
    add_drag_grip(
        &overlay,
        &window,
        gtk::Align::Start,
        gtk::Align::Start,
        0,
        0,
        146,
        38,
    );
    add_drag_grip(
        &overlay,
        &window,
        gtk::Align::End,
        gtk::Align::Start,
        120,
        0,
        44,
        38,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::North,
        gtk::Align::Fill,
        gtk::Align::Start,
        -1,
        3,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::South,
        gtk::Align::Fill,
        gtk::Align::End,
        -1,
        4,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::West,
        gtk::Align::Start,
        gtk::Align::Fill,
        4,
        -1,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::East,
        gtk::Align::End,
        gtk::Align::Fill,
        4,
        -1,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::NorthWest,
        gtk::Align::Start,
        gtk::Align::Start,
        8,
        8,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::NorthEast,
        gtk::Align::End,
        gtk::Align::Start,
        8,
        8,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::SouthWest,
        gtk::Align::Start,
        gtk::Align::End,
        8,
        8,
    );
    add_resize_grip(
        &overlay,
        &window,
        gdk::WindowEdge::SouthEast,
        gtk::Align::End,
        gtk::Align::End,
        8,
        8,
    );

    // Keyboard shortcuts, captured before the focused web view sees the key.
    {
        let state_keys = Rc::clone(&state);
        let fullscreen = Rc::new(Cell::new(false));
        window.connect_key_press_event(move |window, event| {
            let modifiers = event.state();
            let ctrl = modifiers.contains(gdk::ModifierType::CONTROL_MASK);
            let shift = modifiers.contains(gdk::ModifierType::SHIFT_MASK);
            let alt = modifiers.contains(gdk::ModifierType::MOD1_MASK);
            let key = event
                .keyval()
                .name()
                .map(|name| name.to_ascii_lowercase())
                .unwrap_or_default();

            if key == "f11" && !ctrl && !alt {
                if fullscreen.get() {
                    window.unfullscreen();
                    fullscreen.set(false);
                } else {
                    window.fullscreen();
                    fullscreen.set(true);
                }
                return glib::Propagation::Stop;
            }

            if ctrl && !alt {
                match key.as_str() {
                    "t" => {
                        create_tab(&state_keys, None, true);
                        return glib::Propagation::Stop;
                    }
                    "n" if shift => {
                        if state_keys.borrow().incognito_only {
                            create_tab_mode(&state_keys, None, true, true, false);
                        } else {
                            open_incognito_window(&state_keys, None);
                        }
                        return glib::Propagation::Stop;
                    }
                    "w" => {
                        let active = state_keys.borrow().active;
                        if let Some(id) = active {
                            close_tab(&state_keys, id);
                        }
                        return glib::Propagation::Stop;
                    }
                    "l" => {
                        focus_address_bar(&state_keys);
                        return glib::Propagation::Stop;
                    }
                    "r" => {
                        if let Some(webview) = active_webview(&state_keys) {
                            webview.reload();
                        }
                        return glib::Propagation::Stop;
                    }
                    "q" => {
                        window.close();
                        return glib::Propagation::Stop;
                    }
                    "tab" => {
                        cycle_tab(&state_keys, if shift { -1 } else { 1 });
                        return glib::Propagation::Stop;
                    }
                    "iso_left_tab" => {
                        cycle_tab(&state_keys, -1);
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }

            if alt && !ctrl {
                match key.as_str() {
                    "left" => {
                        if let Some(webview) = active_webview(&state_keys) {
                            if webview.can_go_back() {
                                webview.go_back();
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                    "right" => {
                        if let Some(webview) = active_webview(&state_keys) {
                            if webview.can_go_forward() {
                                webview.go_forward();
                            }
                        }
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }

            if key == "f5" && !ctrl && !alt {
                if let Some(webview) = active_webview(&state_keys) {
                    webview.reload();
                }
                return glib::Propagation::Stop;
            }

            if key == "escape" && !ctrl && !alt {
                if let Some(webview) = active_webview(&state_keys) {
                    if webview.is_loading() {
                        webview.stop_loading();
                        return glib::Propagation::Stop;
                    }
                }
            }

            glib::Propagation::Proceed
        });
    }

    {
        let state_for_close = Rc::clone(&state);
        window.connect_destroy(move |_| {
            close_window_state(&state_for_close);
        });
    }

    window.show_all();
    window.present();

    ui_webview.load_uri(&ui_url);

    state
}
