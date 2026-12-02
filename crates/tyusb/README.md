# tyusb

`tyusb run` watches USBGuard and manages removable media from one tray icon.
When a newly connected device hits USBGuard's implicit block policy, the popup
shows its name, USB ID, port, serial and interfaces (when available). **Allow
once** authorizes the current connection. **Always allow** and **Always block**
ask USBGuard to save a device rule. Closing the popup leaves the device blocked.
Pending devices on the same external hub share a popup. Its list updates as
devices appear or disconnect, and one choice applies to every listed device.
Devices on separate root ports get separate popups. If USBGuard can only see
a child after its hub is authorized, that child prompts when it appears.
Devices matching existing rules do not prompt.

| Command | Purpose |
| --- | --- |
| `tyusb run` | Start the tray, USBGuard listener and removable-volume automounter. |
| `tyusb devices` | Print the physical USB tree with USBGuard IDs, authorization states, vendor/product IDs and ports. |
| `tyusb approve ID` / `tyusb deny ID` | Allow or block this connection. Add `--permanent` (`-p`) to remember it. `allow` and `block` are aliases. |
| `tyusb gui` (or `tyusb`) | Open the live, expandable device table. Select a device to change its policy. |
| `tyusb drives` | Open the removable-drives window without starting an automounter. |
| `tyusb rules` | List saved USBGuard rules in policy order, including rules for disconnected devices. |
| `tyusb forget RULE_ID` | Remove a saved rule by its ID from `tyusb rules`. The current connection is unchanged. |

In the graphical tree, unplugged devices stay at their last port with a red
strikethrough and **Removed** status. Reconnecting the same device at that
port restores its live row. **Last changed** shows when tyusb last observed a
change to the connection. The launcher opens the running tray's window, sharing
its in-memory history; without a tray it opens a standalone window.

**Saved rules** opens USBGuard's policy even when the device is unplugged.
Forgetting a rule lets the remaining policy decide what happens next time. If
no other rule matches, the usual implicit block prompts again. The device
table shows per-device saved rules separately from the current status.

Both manager windows request floating dialog placement on X11. On Sway,
use `for_window [app_id="^tyusb$"] floating enable`.

Use a device's tray submenu to allow or block it directly. Blocked devices
appear at the top level. Only an observed implicit block signals **Needs a
decision** and changes the tray icon. Each removable volume has its own menu of available
operations, so opening the drives window is optional. `devices`, `approve` and
`deny` also work without a graphical session; USBGuard permissions still apply.

Once an authorized storage device exposes a volume, tyusb uses the desktop's
GVfs/UDisks2 backend to mount it. The drives window offers Mount, Open,
Unmount, and drive-wide Eject or Power off according to the backend's
capabilities. During eject or power-off, tyusb shows progress and disables
repeat operations across that drive's volumes. A **Safe to unplug** desktop
notification confirms success. Encrypted volumes use GTK's mount/password dialog when the
backend requests credentials. No passphrases are stored by tyusb. Automount
only considers removable drives that GIO marks for automount, including those
already present at startup. It never authorizes USB devices.

## NixOS

Enable `services.udisks2`, `services.gvfs`, `services.usbguard` and
`services.usbguard.dbus`. Use `services.usbguard.insertedDevicePolicy =
"apply-policy"` and `implicitPolicyTarget = "block"`. Before enabling
enforcement, seed the policy with the trusted devices you need for login.
Permanent decisions need a writable `services.usbguard.ruleFile` (default
`/var/lib/usbguard/rules.conf`); leave the immutable `services.usbguard.rules`
unset.

The session user needs permission for the USBGuard D-Bus actions
shown below to list devices, apply decisions, and view or forget saved rules.
For example, grant these to a specific local user in the NixOS configuration
(replace `alice`):

```nix
security.polkit.extraConfig = ''
  polkit.addRule(function(action, subject) {
    if (subject.active && subject.local && subject.user == "alice" &&
        (action.id == "org.usbguard.Devices1.listDevices" ||
         action.id == "org.usbguard.Devices1.applyDevicePolicy" ||
         action.id == "org.usbguard.Policy1.listRules" ||
         action.id == "org.usbguard.Policy1.removeRule"))
      return polkit.Result.YES;
  });
'';
```

In Home Manager:

```nix
imports = [ inputs.tys-tools.homeManagerModules.tyusb ];
programs.tyusb.enable = true;
services.udiskie.enable = false;
```

The module starts `tyusb run` with the graphical session. Use one automounter
per session. To keep manual drive controls only, set
`programs.tyusb.settings.automount = false`, or use YAML in
`~/.config/tyusb/config.yaml`:

```yaml
automount: false
```
