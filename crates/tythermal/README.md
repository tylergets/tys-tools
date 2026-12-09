# tythermal

Run `tythermal run` in a graphical Linux session with a StatusNotifier tray. Every five seconds the thermometer turns red at or above `warn_c`. A critical notification follows after 30 consecutive seconds, repeats every ten minutes while hot and clears below `clear_c` with Dunst.

Open **Temperature history and processes** from the tray. Pick a UTC date to graph its samples; daily CSVs in `$XDG_STATE_HOME/tythermal` (default `~/.local/state/tythermal`) contain Unix time and degrees Celsius. Files remain until you delete them. The process table ranks the top 20 by CPU use over successive two-second intervals. Select a row to save its `ps` details and `pstree -sp` ancestry, or confirm sending SIGTERM as your user.

Home Manager: import `homeManagerModules.tythermal` and enable `programs.tythermal.enable`. Set `programs.tythermal.settings` or edit `~/.config/tythermal/config.yaml`:

```yaml
warn_c: 98
clear_c: 90
# Optional: a hwmon input in millidegrees, instead of AMD k10temp auto-detection
# sensor: /sys/class/hwmon/hwmon2/temp1_input
```

The dashboard uses Python with Tk and psutil (X11 or XWayland); reports require procps and psmisc. The Nix package includes these dependencies.
