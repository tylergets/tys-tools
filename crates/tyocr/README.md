# tyocr

Run `tyocr`, drag around text on the frozen screen, and release to copy the recognized text. You can also click a window to read the whole window. Escape or right-click cancels. Cancelling or selecting an area with no recognized text leaves the clipboard alone.

Uses tyshot's region selector and runs Tesseract locally with English language data. On Wayland it requires `grim`, layer-shell and `wl-copy`; window selection is available on sway and Hyprland. The Nix package includes the runtime commands.

```sh
nix run github:tylergets/tys-tools#tyocr
```

For i3 or sway, bind `tyocr` to a shortcut, for example `bindsym $mod+Shift+t exec tyocr`.
