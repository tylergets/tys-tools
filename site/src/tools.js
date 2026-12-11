// Every tool on the site. The home page and tool pages are all built from this list.
// Keep text short; full details live in each crate's README.

export const repo = "https://github.com/tylergets/tys-tools";
export const license = `${repo}/blob/main/LICENSE`;

const project = (name, url, role) => ({ name, url, role });

export const tools = [
  {
    name: "tyradio",
    desktop: "Internet radio",
    inspirations: [project("RadioTray-NG", "https://github.com/ebruck/radiotray-ng", "tray radio player")],
    tagline: "Play internet radio from the tray.",
    summary: "Choose a station from grouped menus and see the current song. Middle-click to play or stop.",
    features: ["PLS, M3U, ASX and direct streams through mpv", "Toggle auto-mute in the tray while other apps play audio", "Song notifications that replace each other", "Reconnects dropped streams and remembers the last station and volume", "Import radiotray-ng bookmarks", "Control from the command line or hotkeys"],
    requirements: ["mpv, notify-send and a StatusNotifier tray", "For auto-mute: pactl with PulseAudio or PipeWire's PulseAudio service"],
    wayland: "Works on X11 or Wayland with a StatusNotifier tray.",
    usage: `tyradio run
tyradio play "groove salad"
tyradio toggle
tyradio volume +5
tyradio status`,
    config: `groups:
  - group: Chill
    stations:
      - name: Groove Salad
        url: https://somafm.com/groovesalad.pls
# bookmarks_file: ~/.config/radiotray-ng/bookmarks.json
notifications: true`,
    nixSettings: `groups = [
  {
    group = "Chill";
    stations = [
      { name = "Groove Salad"; url = "https://somafm.com/groovesalad.pls"; }
    ];
  }
];
# bookmarks_file = "~/.config/radiotray-ng/bookmarks.json";
notifications = true;`,
  },
  {
    name: "tythermal",
    desktop: "CPU temperature",
    tagline: "See when your CPU runs hot.",
    summary: "A red thermometer marks the configured threshold. Open it to graph a day’s temperatures and inspect CPU-heavy processes.",
    features: ["Record temperature every five seconds", "Get notified after sustained heat", "Save process details and ancestry or terminate a selected process"],
    requirements: ["Linux hwmon sensor and a StatusNotifier tray", "Python with Tk and psutil, procps and psmisc"],
    wayland: "The dashboard requires XWayland on Wayland.",
    usage: "tythermal run",
    config: "warn_c: 98\nclear_c: 90",
    nixSettings: "warn_c = 98;\nclear_c = 90;",
  },
  {
    name: "tycut",
    desktop: "Application shortcuts",
    tagline: "See shortcuts for the focused i3 window.",
    summary: "Open a floating shortcut sheet with an i3 keybinding. Press Escape or switch windows to dismiss it.",
    features: ["Default bindings for Firefox, Chromium, Chrome, VS Code, VSCodium and kitty", "Add or replace sheets by X11 window class"],
    requirements: ["i3 on X11"],
    wayland: "Requires an i3 X11 session.",
    usage: `# i3 config
bindsym $mod+F1 exec --no-startup-id tycut`,
    config: `apps:
  firefox:
    Ctrl+L: Focus address bar`,
    nixSettings: `apps.firefox."Ctrl+L" = "Focus address bar";`,
  },
  {
    name: "tymail",
    desktop: "IMAP inboxes",
    inspirations: [project("Mailnag", "https://github.com/pulb/mailnag", "desktop mail notifications")],
    tagline: "Open unread messages from the tray.",
    summary: "Check several IMAP inboxes and jump straight to a Gmail conversation in the right account.",
    features: ["Open or reply to the newest 30 unread messages per account", "Unsubscribe from the message menu using a header or body link", "New mail notifications with a persistent mute", "Read-only checks over TLS"],
    requirements: ["IMAP accounts with password files (app password for Gmail)", "Python 3, notify-send, xdg-open and a StatusNotifier tray"],
    wayland: "Works on X11 or Wayland with a StatusNotifier tray.",
    usage: `tymail run
tymail status     # unread count
tymail list       # cached inboxes as JSON
tymail refresh`,
    config: `accounts:
  Personal:
    server: imap.gmail.com
    user: me@example.com
    passwordFile: /run/secrets/gmail
    webmailUrl: https://mail.google.com/mail/?authuser=me@example.com#inbox`,
    nixSettings: `accounts.Personal = {
  server = "imap.gmail.com";
  user = "me@example.com";
  passwordFile = "/run/secrets/gmail";
  webmailUrl = "https://mail.google.com/mail/?authuser=me@example.com#inbox";
};`,
  },
  {
    name: "tyvpn",
    desktop: "Tailscale and Mullvad VPN",
    tagline: "Switch tailnets and choose a Mullvad exit location from the tray.",
    summary: "Manage the primary Tailscale instance, the ragtag0 personal instance and Mullvad independently.",
    features: [
      "View all three connections in one window or check their states in the tray",
      "Search saved profiles, online Tailscale exit nodes, and Mullvad countries, cities or individual servers",
      "See online and offline devices on each tailnet and select one to copy its Tailscale IP",
      "Connect, disconnect and switch saved Tailscale profiles on either daemon",
      "Choose a Mullvad country or city and see the active tunnel and remaining account time",
      "Read connection status from the command line without starting the tray",
    ],
    requirements: ["Tailscale or Mullvad CLI and its running daemon", "Tailscale operator permission; a polkit agent and pkexec for a restricted ragtag0 socket"],
    wayland: "Works on X11 or Wayland with a StatusNotifier-compatible tray.",
    usage: `tyvpn run
tyvpn status`,
    config: `ragtag_socket: /run/tailscale-personal/tailscaled.sock`,
    nixSettings: `ragtag_socket = "/run/tailscale-personal/tailscaled.sock";`,
  },
  {
    name: "tyusb",
    desktop: "USBGuard and UDisks2",
    tagline: "Decide which USB devices connect and mount removable drives.",
    summary: "A USBGuard decision popup and a UDisks2-backed removable-drive tray for Linux.",
    inspirations: [
      { name: "udiskie", url: "https://github.com/coldfix/udiskie", role: "removable-drive automounting and tray controls" },
      { name: "USBGuard Qt applet", url: "https://github.com/dkopecek/usbguard-applet-qt", role: "interactive USB authorization" },
      { name: "USBGuard Notifier", url: "https://github.com/Cropi/usbguard-notifier", role: "desktop alerts for USBGuard events" },
    ],
    features: [
      "Allow once, always allow, or always block an unknown USB device",
      "Review pending devices on the same hub together in one live popup",
      "Change device policy directly in the tray, in the expandable USB port tree, or from the CLI",
      "Open the tray's shared device history with last-change times and red, struck-through rows for removed devices",
      "Review and forget saved rules even while devices are unplugged; only new implicit blocks request attention",
      "Automount eligible removable volumes after authorization",
      "Open, mount, unmount, eject or power off drives from their tray submenus, with safe-to-unplug confirmation",
    ],
    requirements: [
      "USBGuard daemon and D-Bus bridge, permission to list devices, apply device policy, list and remove rules, and a writable rule file for permanent decisions",
      "GVfs with its UDisks2 volume monitor, UDisks2, and a file manager for Open",
    ],
    wayland: "GTK windows on X11 or Wayland; the tray needs a StatusNotifier host. To float the device and drive windows in Sway, match the tyusb app ID.",
    usage: `tyusb run      # prompts, automount and tray
tyusb devices  # print the USB tree and device IDs
tyusb approve 42 --permanent
tyusb deny 42  # this connection only
tyusb rules    # list saved rule IDs
tyusb forget 7 # forget rule 7 without changing the current connection
tyusb gui      # expandable device table
tyusb drives   # manage removable volumes`,
    config: `automount: true`,
    nixSettings: `automount = true;`,
    integration: `# Home Manager: use tyusb as the session automounter
services.udiskie.enable = false;`,
    storage: "USBGuard stores persistent decisions in its own policy file. On NixOS, use a writable ruleFile rather than services.usbguard.rules.",
  },
  {
    name: "tybat",
    desktop: "UPower and BlueZ",
    inspirations: [project("batsignal", "https://github.com/electrickite/batsignal", "low and critical battery warnings")],
    tagline: "Battery levels and low-charge warnings.",
    summary:
      "Laptop and connected device batteries in your tray, including Bluetooth devices. " +
      "When the laptop battery is critically low, a focused popup counts down to suspend or hibernate.",
    features: [
      "Tray icon in the shared ty-tools palette and laptop percentage",
      "Optional Framework charge cap with persistent tray overrides and resume reapply",
      "Power profile submenu: Power saver, Balanced and Performance, where supported",
      "Menu with laptop, Bluetooth and other reported device batteries",
      "Measured percentage drain and time remaining in the menu and tybat status; watts when available",
      "Remaining-time tray label, estimated from up to 30 minutes of percentage readings",
      "Daemon learns after a minute and a 1% drop; measurements reset on charging or sampling gaps",
      "UPower discovery with BlueZ Battery1 fallback",
      "Focus-grabbing critical popup with a live countdown",
      "Plugging in cancels; Escape or a button snoozes",
      "Configurable thresholds, countdown, snooze and power action",
      "Safe preview command; peripherals never trigger suspend",
    ],
    wayland: "Exclusive layer-shell keyboard focus on supported compositors; X11 uses an input grab.",
    requirements: [
      "Linux with GTK 3 and UPower on the system D-Bus",
      "A StatusNotifierItem tray for the battery menu",
      "Power profile switching requires power-profiles-daemon or a compatible provider and session PolicyKit permissions; on NixOS enable services.power-profiles-daemon.enable",
      "BlueZ and a device reporting battery levels for Bluetooth batteries",
      "Working logind power actions; hibernate requires system configuration",
      "Replace batsignal and keep UPower's emergency threshold below tybat's",
    ],
    usage: `tybat run
tybat status
tybat preview`,
    config: `warning_percent: 20
critical_percent: 5
countdown_seconds: 60
snooze_seconds: 60
poll_seconds: 5
action: suspend
# Optional; use a privileged, restricted helper:
# charge_limit:
#   percent: 80
#   command: [/run/wrappers/bin/sudo, -n, /path/to/charge-limit-helper]`,
    nixSettings: `warning_percent = 20;
critical_percent = 5;
countdown_seconds = 60;
snooze_seconds = 60;
poll_seconds = 5;
action = "suspend";
# Optional; use a privileged, restricted helper:
# charge_limit = {
#   percent = 80;
#   command = [ "/run/wrappers/bin/sudo" "-n" "/path/to/charge-limit-helper" ];
# };`,
  },
  {
    name: "tynotif",
    desktop: "Desktop notifications",
    inspirations: [project("Dunst", "https://dunst-project.org/", "desktop notifications, history and pausing")],
    tagline: "Desktop notifications with history and snooze.",
    summary:
      "An opt-in notification daemon with popup actions, progress, in-memory history " +
      "and tray controls for history and timed snoozing. Works with notify-send and desktop apps.",
    features: [
      "Standard desktop notification D-Bus API",
      "Action buttons, progress bars and urgency styling",
      "Replacement IDs and app-scoped stack tags",
      "Bounded history with JSON output and replay",
      "Bell tray icon with readable notification history and desktop-themed menu icons",
      "Timed snooze, indefinite pause and instant resume",
      "Do-not-disturb and scriptable dismiss controls",
    ],
    wayland: "Popup surfaces use layer-shell on supported compositors.",
    requirements: [
      "Linux desktop with GTK and a session D-Bus",
      "A StatusNotifierItem tray (optional, for history and sleep controls)",
      "X11 or a Wayland compositor with layer-shell",
      "Stop your current notification daemon before starting tynotif",
    ],
    usage: `tynotif run
tynotif set-paused toggle
tynotif snooze 30
tynotif close
tynotif history
tynotif history-pop
tynotif status`,
    config: `width: 480
limit: 4
timeout_ms: 20000
history_limit: 200`,
    nixSettings: `width = 480;
limit = 4;
timeout_ms = 20000;
history_limit = 200;`,
  },
  {
    name: "tyboard",
    desktop: "Clipboard history",
    inspirations: [project("CopyQ", "https://hluk.github.io/CopyQ/", "searchable clipboard history and tray access")],
    tagline: "Clipboard history in your tray.",
    summary:
      "Remembers the text and images you copy, keeps them across restarts, and puts any " +
      "of them back on the clipboard from the tray menu or a rofi picker.",
    features: [
      "History for text and images",
      "Tray menu with clickable history items",
      "tyboard-rofi for keyboard-driven restore",
      "History survives restarts",
      "Records which window you copied from (Hyprland, sway or xdotool)",
      "Blacklist apps, like password managers, so their copies are never stored",
      "Pause and resume capture from the CLI",
    ],
    wayland:
      "Watches the clipboard with wl-paste (data-control: sway, Hyprland, KDE, …). Source window from Hyprland or sway.",
    requirements: [
      "Linux desktop with GTK",
      "A system tray (eww, waybar, KDE, …)",
      "rofi (optional, for tyboard-rofi)",
      "hyprctl, sway or xdotool (optional, to record the source window)",
    ],
    usage: `tyboard run                 # start the daemon
tyboard history [--json]    # print history
tyboard pause-capture
tyboard resume-capture
tyboard capture-status      # running | paused
tyboard-rofi                # pick an entry and restore it`,
    config: `clipboard:
  backend: auto        # auto | gtk | wl_clipboard
  active_window:
    backend:
      kind: auto        # auto | disabled | command
    blacklist:
      - keepassxc`,
    nixSettings: `clipboard = {
  backend = "auto";
  active_window = {
    backend.kind = "auto";
    blacklist = [ "keepassxc" ];
  };
};`,
  },
  {
    name: "tykey",
    desktop: "Keyboard and text expansion",
    inspirations: [project("Espanso", "https://espanso.org/", "system-wide text expansion")],
    tagline: "Text expansion in every app.",
    summary:
      "Type a short trigger in any window and it's replaced with your text. Expansions can " +
      "include dates, emoji, command output and key presses.",
    features: [
      "Triggers work in any window",
      "Expansions defined in YAML, reloaded on change if you want",
      "Macros: {{KEY:ENTER}}, {{SLEEP_MS:100}}, {{MOVE_CARET:-5}}",
      "Templates: {{DATE}}, {{TIME}}, {{CMD:...}}, {{EMOJI:rocket}}",
      "Your own reusable globals, like a sign-off",
      "Tray menu of snippets that copy to the clipboard",
      "Optional notifications on expansion",
    ],
    wayland:
      "Reads keyboards from /dev/input (join the input group) and types with wtype. Needs the virtual-keyboard protocol (sway, Hyprland, …).",
    requirements: [
      "X11, or a Wayland compositor with virtual-keyboard",
      "On Wayland: the input group and wtype",
      "A system tray (optional, for the snippets menu)",
    ],
    usage: `tykey run                 # start listening
tykey validate-config
tykey status --follow --json   # for bars
tykey -c /path/to/config.yaml run`,
    config: `match_behavior: immediate   # immediate | boundary
watch: true
globals:
  SIGNOFF: "Thanks,{{KEY:ENTER}}Ty"
expansions:
  - trigger: "sig;"
    expansion: "{{SIGNOFF}}"
  - trigger: "date;"
    expansion: "{{DATE}}"
snippets:
  - title: "Ship status"
    content: "Shipped {{EMOJI:rocket}}"`,
    nixSettings: `match_behavior = "immediate";
watch = true;
globals.SIGNOFF = "Thanks,{{KEY:ENTER}}Ty";
expansions = [
  { trigger = "sig;"; expansion = "{{SIGNOFF}}"; }
  { trigger = "date;"; expansion = "{{DATE}}"; }
];
snippets = [
  { title = "Ship status"; content = "Shipped {{EMOJI:rocket}}"; }
];`,
  },
  {
    name: "tycapture",
    desktop: "Screen recording and desktop audio",
    inspirations: [project("SimpleScreenRecorder", "https://www.maartenbaert.be/simplescreenrecorder/", "desktop recording with audio")],
    tagline: "Screen recording from your tray.",
    summary:
      "Record the screen, a region, or one window at an exact size, with mic and system " +
      "audio. It uses GPU encoding when available and can zoom in where you click.",
    features: [
      "Screen: record everything",
      "Window: click a window, pick a size (1080p, 4K, square, vertical, custom). It moves to its own i3 or sway workspace at that size, then goes back when you stop.",
      "Region: drag a rectangle on a dimmed snapshot",
      "Microphone with level meter and optional voice cleanup; system audio",
      "NVENC or VAAPI hardware encoding, libx264 fallback",
      "Zoom on clicks that follows the pointer, saved as a separate copy",
      "Optional intro card with title and logo",
      "Creates the output folder and any missing parent folders when recording starts",
      "Crash-safe: captures losslessly first, compresses in the background",
      "Pauses dunst notifications while recording",
      "Live status output for polybar, eww and other bars",
    ],
    wayland:
      "Records with wf-recorder, one monitor at a time. Window recording needs sway or Hyprland (sway also moves it to its own workspace); zoom needs Hyprland.",
    requirements: [
      "X11, or a wlroots Wayland compositor (sway, Hyprland, …)",
      "Window recording: i3 on X11; sway or Hyprland on Wayland",
      "ffmpeg and PulseAudio, pactl, notify-send",
      "On Wayland: wf-recorder and grim",
      "A system tray (eww, waybar, KDE, …)",
    ],
    usage: `tycapture run                                  # start the tray applet
tycapture start [screen|window|region] [--now] # --now skips the dialog
tycapture stop
tycapture toggle [screen|window|region]
tycapture status --follow --format polybar     # for bars`,
    config: `recording:
  format: mp4         # mkv | mp4
  quality: high       # low | medium | high | lossless
  encoder: auto       # auto | software | nvenc | vaapi
audio:
  microphone: true
  system_audio: false
zoom:
  enabled: true`,
    nixSettings: `recording = {
  format = "mp4";
  quality = "high";
  encoder = "auto";
};
audio = {
  microphone = true;
  system_audio = false;
};
zoom.enabled = true;`,
  },
  {
    name: "tyocr",
    desktop: "Screen text recognition",
    tagline: "Copy text from anywhere on screen.",
    summary: "Drag around text on the frozen screen and release to copy it. Tesseract recognizes the text locally.",
    features: ["Shares tyshot’s region and window selector", "Escape or right-click cancels", "Empty results leave the clipboard unchanged"],
    requirements: ["Tesseract with English language data", "X11, or Wayland with screencopy, layer-shell, grim and wl-copy"],
    usage: `tyocr

# i3 / sway keybinding
bindsym $mod+Shift+t exec tyocr`,
  },
  {
    name: "tyshot",
    desktop: "Screenshots and annotations",
    inspirations: [project("Flameshot", "https://flameshot.org/", "region capture, annotations and pinned screenshots")],
    tagline: "Screenshots you can mark up.",
    summary:
      "Freeze the screen, pick a region or a window, add arrows, text or blur, then copy " +
      "or save it. It can also send the shot straight to an opencode session.",
    features: [
      "Region selection on a frozen snapshot of all monitors",
      "Click a window to select it exactly",
      "Straight line (L), box, arrow, pen, highlighter, text, numbered steps and blur",
      "Measure (M): align endpoints with a magnifier and export their distance in screenshot pixels",
      "Frames: wrap the shot in a browser, phone or window frame",
      "Copy as PNG (stays pasteable after tyshot exits) or save to ~/Pictures/tyshot",
      "Send to an opencode session, or start a new one",
      "Keyboard shortcut for every tool",
      "Full-screen capture with optional delay",
      "Optional tray applet with distinct desktop-themed icons for region, screen, and timed capture; HiDPI aware",
    ],
    wayland:
      "Screenshots with grim; the overlay covers every monitor (layer-shell). Window snapping on sway and Hyprland.",
    requirements: [
      "X11, or a Wayland compositor with layer-shell and screencopy",
      "On Wayland: grim and wl-copy",
      "notify-send, xdg-open",
      "A system tray (optional, for the tray applet)",
    ],
    usage: `tyshot                              # select a region (default)
tyshot full [--delay 3] [--save]    # whole screen
tyshot gui --raw > shot.png         # PNG to stdout
tyshot tray                         # run the tray applet

# i3 / sway keybinding
bindsym Print exec --no-startup-id tyshot`,
    config: `save:
  output_dir: ~/Pictures/tyshot
overlay:
  color: "#e5484d"
  dim: 0.5
annotation:
  line_width: 3
  blur_radius: 10
opencode:
  submit: false`,
    nixSettings: `save.output_dir = "~/Pictures/tyshot";
overlay = {
  color = "#e5484d";
  dim = 0.5;
};
annotation = {
  line_width = 3;
  blur_radius = 10;
};
opencode.submit = false;`,
  },
  {
    name: "tyspeak",
    desktop: "Microphone dictation",
    inspirations: [project("Hex", "https://github.com/anomalyco/hex", "local dictation with transcribe.cpp models")],
    tagline: "Dictation that stays on your machine.",
    summary:
      "Press a key, talk, press it again, and the text is typed where your cursor is. " +
      "The speech models run locally, so your audio never leaves your computer.",
    features: [
      "Toggle or push-to-talk from a hotkey",
      "Pick a model from the tray: Parakeet, Whisper, Qwen3-ASR, SenseVoice",
      "Shared downloader with tytts: resumable .part files, validated HTTP ranges, and cross-process file locking",
      "SHA-256-verified downloads; checksum mismatches automatically retry once from scratch",
      "Daemon checks rejected models and automatically repairs corrupt files when auto_download is enabled; dictation waits until a model is ready",
      "Model switches wait for dictation to finish and retain the working model if the replacement fails to load",
      "Nix builds check native speech-library compatibility before installation",
      "Types into the focused window, copies to the clipboard, or both",
      "D-Bus API for scripts and bars",
      "Live status output for polybar, eww and other bars",
      "Offline transcription of WAV files",
    ],
    wayland:
      "Types with wtype and copies with wl-copy. Needs the virtual-keyboard protocol (sway, Hyprland, …).",
    requirements: [
      "X11, or a Wayland compositor with virtual-keyboard",
      "PulseAudio or PipeWire (pipewire-pulse)",
      "xdotool (X11) or wtype and wl-copy (Wayland), notify-send",
      "A system tray (eww, waybar, KDE, …)",
    ],
    usage: `tyspeak run                       # start the daemon
tyspeak toggle                    # start / stop dictation
tyspeak models                    # list models
tyspeak model parakeet-v3         # switch model
tyspeak transcribe note.wav       # offline

# i3 / sway keybinding
bindsym $mod+d exec --no-startup-id tyspeak toggle`,
    config: `model: parakeet-unified-en
audio:
  source: default
  max_duration: 300
output:
  mode: type          # type | clipboard | both | none
  trailing_space: true`,
    nixSettings: `model = "parakeet-unified-en";
audio = {
  source = "default";
  max_duration = 300;
};
output = {
  mode = "type";
  trailing_space = true;
};`,
  },
  {
    name: "tylight",
    desktop: "Display brightness and night light",
    inspirations: [project("Redshift", "https://github.com/jonls/redshift", "sunrise and sunset color adjustment"), project("Gammastep", "https://gitlab.com/chinstrap/gammastep", "color temperature on Wayland")],
    tagline: "Warmer screen at night.",
    summary:
      "Warms your screen colors after sunset and cools them back at sunrise, like Redshift " +
      "or Gammastep. It also sets your monitors' real brightness, with smooth fades.",
    features: [
      "Color temperature follows the sun, with smooth fades",
      "Location from GeoClue2, or a fixed latitude and longitude in the config",
      "Disable for 30 minutes, 1 hour, 2 hours, or until morning",
      "Monitor brightness: laptop backlights (through logind, no root) and external monitors over DDC/CI",
      "Ambient light sensor reading in the tray",
      "Optional auto brightness from the light sensor, smoothed so it doesn't jump around",
      "Named presets of temperature and brightness",
      "A small graph of the day's temperature and brightness",
      "Works on X11 and wlroots Wayland (Sway, Hyprland, river, niri, …)",
      "Live status output for polybar, eww and other bars",
    ],
    wayland:
      "Uses wlr-gamma-control: sway, Hyprland, river, niri, labwc. Not GNOME or KDE. Monitor brightness works everywhere.",
    requirements: [
      "X11 (RandR 1.3+), or a Wayland compositor with wlr-gamma-control",
      "GeoClue2, unless you set a location",
      "ddcutil (optional, for external monitors) and access to /dev/i2c-*",
      "A system tray (optional, for the tray applet)",
    ],
    usage: `tylight run                     # daemon + tray
tylight toggle                  # on / off, with a fade
tylight disable --for 1h        # or --until-morning
tylight set 3400                # hold a temperature
tylight auto                    # follow the sun again
tylight brightness +10          # monitor brightness
tylight status --follow --format polybar

# i3 / sway keybindings
bindsym $mod+F9 exec tylight toggle
bindsym XF86MonBrightnessUp exec tylight brightness +10
bindsym XF86MonBrightnessDown exec tylight brightness -10`,
    config: `temperature:
  day: 6500          # kelvin; 6500 is neutral
  night: 4000
# location:          # set this to skip GeoClue
#   latitude: 39.10
#   longitude: -84.51
fade_seconds: 2
backend: auto        # auto | x11 | wayland
monitor_brightness:
  backlight: true
  ddc: true`,
    nixSettings: `temperature = {
  day = 6500;
  night = 4000;
};
# Set a location to skip GeoClue:
# location = { latitude = 39.10; longitude = -84.51; };
fade_seconds = 2;
backend = "auto";
monitor_brightness = {
  backlight = true;
  ddc = true;
};`,
  },
  {
    name: "tygesture",
    desktop: "libinput touchpad gestures",
    inspirations: [project("Fusuma", "https://github.com/iberianpig/fusuma", "touchpad gesture bindings"), project("libinput-gestures", "https://github.com/bulletmark/libinput-gestures", "mapping gestures to commands")],
    tagline: "Run commands with mouse buttons and touchpad gestures.",
    summary:
      "Maps touchpad swipes, pinches, twists and holds to shell commands, like fusuma or " +
      "libinput-gestures. It reads libinput directly, so gestures can also work like sliders.",
    features: [
      "Swipe, pinch, rotate and hold, per finger count",
      "Bind G502 X and other libinput mouse buttons by the code shown in tygesture debug",
      "Repeat bindings that fire while you move: a swipe as a volume slider, a twist as a knob",
      "Reads gestures straight from libinput, not debug-events text",
      "A live window that draws each gesture against its threshold",
      "Tray icon that flashes on each gesture, with pause and resume",
      "Works on X11 and Wayland",
    ],
    wayland:
      "Works the same: it reads libinput directly. Bind gestures to wtype and swaymsg or hyprctl instead of xdotool and i3-msg.",
    requirements: [
      "Read access to /dev/input/event* (the input group)",
      "A system tray (optional, for the tray applet and window)",
    ],
    usage: `tygesture run                   # daemon + tray
tygesture debug                 # print gestures as you make them
tygesture check                 # validate the config, list bindings
tygesture show                  # open the gesture window
tygesture status --follow --json  # for bars`,
    config: `mouse:
  275: playerctl play-pause
swipe:
  3:
    left: xdotool key alt+Right
    right: xdotool key alt+Left
    up: { command: "pactl set-sink-volume @DEFAULT_SINK@ +5%", repeat: true }
  4:
    left: i3-msg workspace prev
    right: i3-msg workspace next
pinch:
  2: { in: xdotool key ctrl+minus, out: xdotool key ctrl+plus }`,
    nixSettings: `mouse."275" = "playerctl play-pause";
swipe = {
  "3" = {
    left = "xdotool key alt+Right";
    right = "xdotool key alt+Left";
    up = { command = "pactl set-sink-volume @DEFAULT_SINK@ +5%"; repeat = true; };
  };
  "4" = {
    left = "i3-msg workspace prev";
    right = "i3-msg workspace next";
  };
};
pinch."2" = {
  "in" = "xdotool key ctrl+minus";
  out = "xdotool key ctrl+plus";
};`,
  },
  {
    name: "typort",
    desktop: "Local development servers",
    inspirations: [project("lsof", "https://github.com/lsof-org/lsof", "finding the process behind a listening port")],
    tagline: "Dev servers in your tray.",
    summary:
      "Lists the ports your user is listening on (Vite, Next.js, http.server, …) in the tray. " +
      "Open one in the browser, copy its URL, or stop it.",
    features: [
      "One menu entry per port, with the page title, the server (vite, next) and its project folder",
      "Click the URL to open it, copy it, stop or force kill",
      "Shows whether a port is reachable from other machines",
      "Reads /proc directly: no root, no lsof",
      "Optional typortd system service wakes the tray and status --follow when TCP listeners open or close",
      "CLI and live status output for bars",
    ],
    wayland:
      "Works the same: it only needs a tray.",
    requirements: ["Linux", "A system tray (eww, waybar, KDE, …)", "For event updates on NixOS: import nixosModules.typortd and enable services.typortd.enable"],
    usage: `typort run                 # tray applet
typort list                # your listening ports
typort open 5173           # in the browser
typort kill 5173           # stop it (--force for SIGKILL)
typort status --follow --format polybar`,
    config: `ignore_ports: [631]
ignore_processes: [kdeconnectd]
https_ports: [8443]
browser: [firefox, --new-tab]   # default xdg-open`,
    nixSettings: `ignore_ports = [ 631 ];
ignore_processes = [ "kdeconnectd" ];
https_ports = [ 8443 ];
browser = [ "firefox" "--new-tab" ];`,
  },
  {
    name: "tyci",
    desktop: "GitHub Actions and pull requests",
    inspirations: [project("CCMenu", "https://ccmenu.org/", "CI build status in the desktop menu bar")],
    tagline: "GitHub Actions and pull requests in your tray.",
    summary:
      "Shows running and recently finished GitHub Actions runs, plus " +
      "recently opened pull requests. Click one to open it. Uses the gh CLI you're already logged in to.",
    features: [
      "Running and recently finished CI runs across your repos",
      "Recently opened PRs from any GitHub search (involves:@me by default)",
      "Icon turns yellow while CI runs and red when a run fails",
      "Notification when a run finishes, click to open it",
      "Whitelist and blacklist repos, with owner and * globs",
      "Live status output for polybar, eww and other bars",
    ],
    wayland:
      "Works the same: it only needs a tray.",
    requirements: [
      "gh, logged in",
      "notify-send, xdg-open",
      "A system tray (eww, waybar, KDE, …)",
    ],
    usage: `tyci run                                # tray applet
tyci list [--json]                      # fetch once and print
tyci status --follow --format polybar   # for bars`,
    config: `poll_seconds: 60
repos:
  include: [tylergets, my-org/api-*]   # whitelist (empty: all)
  exclude: [tylergets/old-thing]       # blacklist
pull_requests:
  query: "involves:@me"
  max_age_days: 14
notifications:
  on_finish: true`,
    nixSettings: `poll_seconds = 60;
repos = {
  include = [ "tylergets" "my-org/api-*" ];
  exclude = [ "tylergets/old-thing" ];
};
pull_requests = {
  query = "involves:@me";
  max_age_days = 14;
};
notifications.on_finish = true;`,
  },
  {
    name: "typk",
    desktop: "polkit",
    inspirations: [project("LXQt PolicyKit", "https://github.com/lxqt/lxqt-policykit", "graphical authentication for polkit requests")],
    tagline: "The password prompt for admin actions.",
    summary:
      "A polkit authentication agent: when pkexec, a disk mount or a system setting needs " +
      "your password or fingerprint, typk asks for it in a small, focused window.",
    features: [
      "Password or fingerprint, whatever your PAM setup for polkit asks",
      "Fingerprint readers get a breathing fingerprint shared with tylock, with the password behind a button",
      "typk verify: scripts and AI agents ask you to confirm, and only see the exit code",
      "The asking app is the headline, with its icon and a quiet Kill button",
      "Optionally darkens the screen behind the prompt",
      "Shows PAM messages and allows a few attempts",
      "Account chooser when several users may authenticate",
      "Action id and details on request",
      "Always on top and focused, then out of the way",
    ],
    wayland:
      "The prompt is a layer-shell surface on the overlay layer with the keyboard, so it works on sway, Hyprland, river and KDE.",
    requirements: [
      "polkit and systemd-logind (or elogind)",
      "No other polkit agent in the session",
      "pam_fprintd in the polkit-1 PAM service, for fingerprints (optional)",
    ],
    usage: `typk run                                 # the agent
typk verify --reason "Deploy to prod?"   # exit 0 once you confirmed
typk validate-config`,
    config: `max_attempts: 3
show_details: false
dim_screen: false`,
    nixSettings: `max_attempts = 3;
show_details = false;
dim_screen = false;`,
  },
  {
    name: "tylock",
    desktop: "Session locking and PAM",
    inspirations: [project("i3lock", "https://github.com/i3/i3lock", "X11 screen locking"), project("swaylock", "https://github.com/swaywm/swaylock", "Wayland session locking")],
    tagline: "A screen locker with password and fingerprint support.",
    summary:
      "A screen locker for X11 and Wayland: your wallpaper with a large clock, unlocked " +
      "with your password or fingerprint through PAM. It renders at each monitor's resolution, including 1080p and 4K.",
    features: [
      "Fingerprint and password side by side: touch the reader or start typing",
      "The same breathing fingerprint animation as typk",
      "Unlocks through PAM, with the reader's and PAM's own messages",
      "Your wallpaper, dimmed and optionally blurred, on every monitor",
      "Drawn at each monitor's real resolution, the layout scaled to its size",
      "Caps Lock warning and a hidden cursor",
      "Keeps Dunst, tynotif, menus, and other popups behind the lock screen, including composited X11 notifications",
      "Works with xss-lock (holds sleep until locked) and swayidle (--daemonize)",
      "Show a quote from tyquote or any command, without delaying locking or authentication",
    ],
    wayland:
      "Locks with ext-session-lock-v1 (sway, Hyprland, river, niri, KDE): the compositor keeps the session locked even if tylock crashes.",
    requirements: [
      "PAM services tylock and, for fingers, tylock-fingerprint",
      "fprintd with enrolled prints, for fingerprints (optional)",
    ],
    usage: `tylock                  # lock until unlocked
tylock --daemonize      # return once locked (swayidle before-sleep)
tylock validate-config`,
    config: `wallpaper: ~/.background-image
blur: 0
dim: 0.3
time_format: "%H:%M"
fingerprint: true
quote_command: [tyquote, today]  # optional; install tyquote too`,
    nixSettings: `wallpaper = "~/.background-image";
blur = 0;
dim = 0.3;
time_format = "%H:%M";
fingerprint = true;
# Optional: enable programs.tyquote too (see its page).
quote_command = [ "tyquote" "today" ];`,
  },
  {
    name: "tyquote",
    desktop: "Personal quotes and lock-screen text",
    inspirations: [project("fortune-mod", "https://github.com/shlomif/fortune-mod", "printing a random quotation")],
    tagline: "Your quotes, on every machine.",
    summary:
      "A personal quote collection stored as plain JSON files. Add a thought, pick one at random, " +
      "or show today's quote on your lock screen. Sync the folder with Syncthing; no daemon needed.",
    features: [
      "Add quotes with optional authors, from an argument or stdin",
      "Random picks, the latest addition, or a consistent quote for today",
      "Same collection and local date, same daily quote on every machine",
      "One independently named JSON file per quote, with atomic writes",
      "Sync concurrent additions with Syncthing, without a shared database",
      "Plain-text output for tylock and other scripts",
      "Configurable storage, default author, attribution, and local or UTC daily rollover",
    ],
    requirements: ["Linux", "Syncthing (optional, for syncing between machines)"],
    usage: `tyquote add "Keep going." --author "A reminder"
tyquote add - --author "Author" < quote.txt
tyquote random
tyquote latest
tyquote today
tyquote --directory ~/Quotes today
tyquote --config ~/other-quotes.yaml today
tyquote validate-config`,
    config: `directory: ~/.local/share/tyquote/quotes
default_author: null
show_author: true
author_prefix: "— "
day_boundary: utc   # local (default) | utc`,
    nixSettings: `directory = "~/.local/share/tyquote/quotes";
default_author = null;
show_author = true;
author_prefix = "— ";
day_boundary = "utc";`,
    integration: `imports = [
  inputs.tys-tools.homeManagerModules.tyquote
  inputs.tys-tools.homeManagerModules.tylock
];
programs.tyquote.enable = true;
programs.tylock = {
  enable = true;
  settings.quote_command = [
    "\${config.programs.tyquote.package}/bin/tyquote" "today"
  ];
};`,
    storage:
      "Quotes live in $XDG_DATA_HOME/tyquote/quotes (normally ~/.local/share/tyquote/quotes). " +
      "Sync that folder with Syncthing and ignore .tyquote-*.tmp. Edit or delete the JSON files " +
      "to change your collection. Each file contains text, an optional author, and created_at. " +
      "Use directory in your config or --directory to choose another folder. " +
      "Syncing additions or deletions can change today's selection. Set day_boundary to utc on " +
      "every machine for a shared midnight, or use local (the default) to follow each machine's date.",
  },
  {
    name: "tytts",
    desktop: "Text-to-speech and audio playback",
    inspirations: [project("Pocket TTS", "https://github.com/kyutai-labs/pocket-tts", "local speech generation"), project("Piper", "https://github.com/OHF-Voice/piper1-gpl", "command-line neural speech synthesis")],
    tagline: "Speak text with a local voice.",
    summary:
      "Read text aloud with Pocket TTS, Zonos3-Mini, Kokoro, Piper, or Qwen3-TTS. Clone recordings with Zonos or Qwen, or choose preset voices. " +
      "Pocket streams audio; the other engines finish generation before playback. Models download on first use, then run offline.",
    features: [
      "Text arguments and piped or redirected stdin",
      "Automatic, checksum-verified model downloads (Pocket ~236 MB; full-precision Kokoro ~350 MB; Piper ~67 MB per voice)",
      "Every download resumes from .part files; shared downloader with tyspeak verifies SHA-256 and serializes concurrent writers",
      "Offline CPU inference after the first download",
      "Embedded Pocket streaming; native helper runtimes for Zonos, Kokoro, and Piper",
      "Pitch-preserving speech speed (0.25–4×) and compatible voice embeddings",
      "Download progress bars and loading/synthesis/playback status; --quiet to hide",
      "Stream to playback or save a WAV; stdin is read to EOF before synthesis",
      "Zonos finishes generation before playback to prevent stuttering on slower CPUs",
      "Zonos text-alignment guard reduces extra words and handles short prompts",
      "Zonos3-Mini multilingual voice cloning: --clone recording.wav --name NAME",
      "Aligned voice table with language and gender parsed from Kokoro prefixes; --voices uses the OS locale",
      "Region-aware filtering: US English hides British presets; --language en includes both; --all-languages shows all",
      "Inspect voices with --voice-info; delete saved clones with --remove-voice",
      "Saved voices select their engine automatically; Zonos supports --language and automatically uses a GPU with CPU fallback",
      "Full-precision Kokoro avoids int8 ringing; 48 presets across seven languages",
      "Piper Lessac and Amy voices; local sherpa-onnx Piper bundles support other languages",
      "Kokoro/Piper CPU inference and up to 100,000 UTF-8 bytes per request",
      "Qwen3-TTS 1.7B: nine presets, voice cloning, and --instruct delivery controls for presets",
      "Qwen BF16 talker and full-precision codec (~4.5 GB); native Vulkan GPU acceleration",
    ],
    wayland: "Works on any desktop, or without a display server.",
    requirements: [
      "PulseAudio client libraries (included in the Nix package)",
      "PulseAudio or PipeWire's PulseAudio server for playback; not needed for WAV output",
      "Internet access for the first model download; no login required",
      "Zonos native server, speaker encoder, and FFmpeg (included in Nix); ~1.12 GB synthesis weights plus ~45 MB cloning encoder",
      "Kokoro/Piper: sherpa-onnx, GNU tar, and bzip2 (included in Nix)",
      "Qwen: qwen-tts, qwen-codec, FFmpeg (included in Nix); Vulkan driver for GPU execution",
    ],
    usage: `tytts "Hello, Tyler."
printf 'Your build finished.' | tytts
tytts - < article.txt
tytts --speed 1.25 "A little faster."
tytts --output greeting.wav "Save this."
tytts --voice ~/voices/voice.safetensors "Another compatible voice."
tytts --voices
tytts --clone recording.wav --name tyler
tytts --voice tyler "My cloned voice."
tytts --voice-info tyler
tytts --remove-voice tyler
tytts --engine kokoro "Hello from Kokoro."
tytts --voice bf_emma "A British voice."
tytts --voice ff_siwis "Bonjour."
tytts --engine piper "Hello from Piper."
tytts --voice en_US-amy-low "Another Piper voice."
tytts --voices --engine kokoro
tytts --voices --engine piper
tytts --voices --language fr
tytts --voices --all-languages
tytts --engine qwen "Hello from Qwen."
tytts --voice qwen-aiden --instruct "Speak warmly." "Welcome home."
tytts --engine qwen --clone recording.wav --name my-qwen --transcript "The exact recorded words."
tytts --voice my-qwen "My Qwen voice."
tytts --quiet "Hide progress."`,
    config: `engine: pocket # or zonos, kokoro, piper, qwen
auto_download: true
speed: 1.0
# voice: ~/voices/voice.safetensors
# voice: af_heart # or en_US-lessac-medium; presets select their engine
# model_dir: ~/.local/share/tytts/models
# language: en_us
# gpu: false # force CPU for Zonos/Qwen; GPU is automatic by default
# instruct: "Speak warmly." # Qwen presets only`,
    nixSettings: `engine = "pocket"; # or "zonos", "kokoro", "piper", "qwen"
auto_download = true;
speed = 1.0;
# voice = "~/voices/voice.safetensors";
# voice = "af_heart"; # or "en_US-lessac-medium"; presets select their engine
# model_dir = "~/.local/share/tytts/models";
# language = "en_us";
# gpu = false; # force CPU for Zonos/Qwen; GPU is automatic by default
# instruct = "Speak warmly."; # Qwen presets only`,
    storage:
      "Assets live in $XDG_DATA_HOME/tytts/models/pocket-tts-2026-01/ (normally under ~/.local/share). " +
      "Interrupted downloads retain .part files; rerun to resume. Persistent .download.lock files carry OS locks released on exit. " +
      "Zonos models use a separate revision-pinned subdirectory. Saved voices and reference recordings live in " +
      "$XDG_DATA_HOME/tytts/voices/; persist both directories. Pocket custom model directories contain model.safetensors, " +
      "tokenizer.model, a ptts config.json, and voice.safetensors (or use --voice). " +
      "Zonos uses GGUF models and .npy speaker embeddings; its private native server runs only during speech. " +
      "Kokoro/Piper archives and extracted bundles also live under models/. Their --model directory needs a " +
      "sherpa-onnx ONNX model, tokens.txt, and espeak-ng-data; Kokoro also needs voices.bin and lexicons. " +
      "Voice filtering uses --language, configured language, then LC_ALL/LC_MESSAGES/LANG (C/POSIX defaults to US English); " +
      "regional variants are filtered separately. Saved clones remain visible with undetermined language and gender. " +
      "Qwen models use models/qwen3-tts-1.7b-b7ee2e8c/: BF16 CustomVoice/Base talkers and an F32 codec. " +
      "Qwen cloning downloads a separate ~3.9 GB Base talker; --transcript enables in-context cloning. " +
      "Zonos and Qwen support recording-based cloning. Kyutai assets are CC-BY-4.0; Zonos, Kokoro, and Qwen weights " +
      "are Apache-2.0; Piper voice licenses vary. See the tool README.",
  },
];

export const findTool = (name) => tools.find((t) => t.name === name);

export const nixConfig = (tool) => tool.nixConfig ??
  `imports = [ inputs.tys-tools.homeManagerModules.${tool.name} ];
programs.${tool.name} = {
  enable = true;
  settings = {
${tool.nixSettings.split("\n").map((line) => `    ${line}`).join("\n")}
  };
};`;
