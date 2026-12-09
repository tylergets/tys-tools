# tycut

Show a keyboard shortcut sheet for the focused i3 window on X11. Add this
line to your i3 config and reload i3:

```i3
bindsym $mod+F1 exec --no-startup-id tycut
```

Focus an app and press the binding. The sheet opens as a floating dialog
attached to that window. Press Escape to return to the app, or switch focus
to dismiss it. No service or i3 floating rule is needed.

tycut ships reference sheets for Firefox, Chromium, Google Chrome, VS Code,
VSCodium and kitty. They describe common default bindings; tycut does not
read remappings from the app. For another app or custom bindings, set
`apps` by X11 window class (case-insensitive). Each entry replaces the whole
sheet for that class. An unknown app shows its class in the empty sheet.

```nix
programs.tycut = {
  enable = true;
  settings.apps.firefox = {
    "Ctrl+L" = "Focus address bar";
    "Ctrl+Shift+T" = "Reopen closed tab";
  };
};
```

Or use `~/.config/tycut/config.yaml`:

```yaml
apps:
  firefox:
    Ctrl+L: Focus address bar
    Ctrl+Shift+T: Reopen closed tab
```

`tycut --config PATH` selects a specific YAML file.
