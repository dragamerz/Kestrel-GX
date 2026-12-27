# Kestrel GX

Kestrel GX is a tabbed web browser for Linux, written in Rust. It has a custom
browser shell and a clean, Opera GX–inspired interface. The shell
(window, tabs, toolbar, start page, search integration, GX Mods) is built from
scratch. Web pages are rendered by the system WebKitGTK engine; Kestrel GX does
not wrap another browser binary.

## Features

- Clean, compact GX-style chrome (80px) with a flat theme and theme accents
- Dark mode is the default; use the sun/moon button in the toolbar or the GX
  Mods page to switch between dark and light mode
  - The choice is saved in `~/.config/kestrel-gx/settings.json`
  - Dark mode tells web pages to use their own dark theme; pages without a dark
    theme keep their normal colors
- Private window (toolbar mask button or `Ctrl+Shift+N`)
  - Opens in its own window with only private tabs
  - Uses a separate ephemeral session; cookies and site data are cleared when
    the private window closes
- Multiple windows, each with its own tabs and active page
- Session restore for normal tabs; tabs you are not using are unloaded to save
  memory, and background tabs stay open
- Opera GX style right-click menus for links, images and videos
  - Open in new tab / new window / private window, copy link or image address,
    copy image to the clipboard, open image or video, and video controls
    (play/pause, mute, controls, fullscreen)
- Real logos for every search engine in the toolbar switcher and start page
- Real site icons (favicons) in tabs; a letter shows until the icon loads or
  when a site has no icon
- Opera account button (toolbar person button or start page)
  - Opens Opera's official sign-in page in a new tab
  - Kestrel GX has no separate account system of its own
  - Opera does not let other browsers sign in to Opera accounts directly, so
    Kestrel GX cannot sync bookmarks or settings with Opera servers, and
    Opera extensions (which need the Chromium engine) cannot run in it
- Tab strip: new tab, close tab, switch tab, middle-click to close
- Address bar: type a URL or a search query; HTTPS is used automatically for bare domains
- Search engines: Google, Bing, Yahoo, Yandex, DuckDuckGo and Baidu
  - Choose an engine from the toolbar menu or from the start page
  - The choice is saved in `~/.config/kestrel-gx/settings.json`
- GX Mods (themes)
  - Open **GX Mods** from the toolbar palette button or the start page
  - Five built-in themes: Crimson Core, Midnight, Emerald, Amethyst, Graphite
  - Install your own `.gxmod` theme file with **Install .gxmod**
  - Applied theme changes the toolbar, start page and mods page live, and is saved
  - Mods folder: `~/.config/kestrel-gx/mods/*.gxmod` (loaded at startup)
- Navigation: back, forward, reload/stop, home, progress bar
- Links with `target="_blank"` open in a new tab
- Frameless window: drag the logo area or the dotted handle; resize from the window edges
- Keyboard shortcuts:
  - `Ctrl+T` new tab, `Ctrl+W` close tab, `Ctrl+Tab` / `Ctrl+Shift+Tab` switch tabs
  - `Ctrl+L` focus address bar, `Ctrl+R` / `F5` reload, `Esc` stop loading
  - `Alt+Left` / `Alt+Right` back / forward
  - `Ctrl+Q` close window, `F11` fullscreen
- Command-line URL: `kestrel-gx https://example.com`
- Popups and permission requests (camera, microphone, location, notifications) are denied by default
- Lightweight defaults: no page cache, no smooth-scroll animations, flat CSS without heavy effects
- Small package: WebP icons, a stripped Rust binary with size-optimized release
  profile, and xz-compressed `.deb` data

## GX Mods

A GX Mod is a small JSON file with the `.gxmod` extension. It defines a color
theme; no scripts or remote content are loaded.

```json
{
  "format": "kestrel-gx-mod",
  "version": 1,
  "id": "neon-cyan",
  "name": "Neon Cyan",
  "author": "Your name",
  "description": "A cool cyan and mint theme.",
  "colors": {
    "bg": "#061014",
    "surface": "#0b1a20",
    "panel": "#10242c",
    "text": "#eaf7f9",
    "muted": "#7e9aa3",
    "line": "#1c3741",
    "accent": "#16c7d9",
    "accent2": "#52f0b5",
    "onAccent": "#04181c"
  }
}
```

- All color values must be 3- or 6-digit hex colors.
- `id` is optional; if omitted it is made from `name`. IDs are 2-32 lowercase
  letters, numbers, `-` or `_`, and cannot reuse a built-in ID.
- Install from the **GX Mods** page with **Install .gxmod**, then click **Apply**.
- A ready-made sample is in `themes/neon-cyan.gxmod` and, when installed, at
  `/usr/share/kestrel-gx/mods/neon-cyan.gxmod`.
- Installed mods are stored as `~/.config/kestrel-gx/mods/<id>.gxmod` and can be
  removed from the GX Mods page.

## Build from source

Requirements on Debian/Ubuntu:

```bash
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev
# Rust 1.92 or newer (rustup: https://rustup.rs)
```

Build the `.deb`:

```bash
./build-deb.sh
# result: dist/kestrel-gx_1.0.0_amd64.deb
```

Install it:

```bash
sudo apt-get install ./dist/kestrel-gx_1.0.0_amd64.deb
# or: sudo dpkg -i dist/kestrel-gx_1.0.0_amd64.deb
```

Run from the source tree without installing:

```bash
cargo run --release
```

The package installs:
- `/usr/bin/kestrel-gx`
- `/usr/share/kestrel-gx/{ui.html,newtab.html,mods.html,kestrel-gx.png}`
- `/usr/share/kestrel-gx/logos/*.webp` (search engine and speed dial icons)
- `/usr/share/kestrel-gx/mods/neon-cyan.gxmod` (sample GX Mod)
- `/usr/share/applications/kestrel-gx.desktop`
- `/usr/share/icons/hicolor/scalable/apps/kestrel-gx.svg`

## Notes

- The `.deb` depends on the runtime libraries `libgtk-3-0t64` (or `libgtk-3-0`),
  `libwebkit2gtk-4.1-0` and `libjavascriptcoregtk-4.1-0`.
- Internet access is needed for web pages and search engines.
- Page rendering, cookies, cache and local storage use WebKitGTK. Kestrel GX
  keeps its own browser UI, navigation state, tab model, mod system and settings in Rust.
