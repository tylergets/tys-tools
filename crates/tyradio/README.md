# tyradio

Internet radio in the tray, replacing radiotray-ng. Run `tyradio run` in a graphical session with a StatusNotifier tray. Pick a station from its group submenu; the menu shows the station and current song, and middle-click plays or stops. The icon is yellow while connecting and red while playing. A stream that drops after playing reconnects up to five times. Song changes send a notification, replaced in place under Dunst.

Playback uses mpv, so PLS, M3U, and direct streams work. tyradio fetches ASX playlists itself and plays their first entry. The last station and the volume are saved in `$XDG_STATE_HOME/tyradio/state.json`.

```sh
tyradio play "groove salad"   # name, group/name, or a unique part of a name
tyradio play                  # resume the last station
tyradio stop
tyradio toggle
tyradio volume +5             # or -5, or 40
tyradio status                # "Station — Artist - Song", or "stopped"
tyradio list                  # configured stations as group/name
```

Home Manager: import `homeManagerModules.tyradio` and enable `programs.tyradio.enable`. Set `programs.tyradio.settings` or edit `~/.config/tyradio/config.yaml`:

```yaml
groups:
  - group: Chill
    stations:
      - name: Groove Salad
        url: https://somafm.com/groovesalad.pls
# Optional: load a radiotray-ng bookmarks.json (listed before `groups`)
# bookmarks_file: ~/.config/radiotray-ng/bookmarks.json
notifications: true   # song-change notifications; failures are always shown
mpv_args: []          # extra mpv options, e.g. ["--audio-device=pulse/hdmi"]
```

Requires mpv and notify-send; the Nix package includes mpv.
