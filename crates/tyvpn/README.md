# tyvpn

Run `nix run github:tylergets/tys-tools#tyvpn` for the tray, or append `-- status`
for a read-only connection summary. The tray refreshes every minute; middle-click to refresh now.

Open **VPN overview** from the tray to see all three connections together. Each card
has its own controls. Search by name in the profile, exit node or Mullvad location picker.
Choose **Any server** to pin a city, or select a hostname to pin an individual server.
On an accessible Tailscale daemon, **Exit node** lists online exit nodes and lets you
return to a direct connection.

Open **Tailscale → Devices** to see this device, then online and offline peers in
the current profile. Select a row to copy its Tailscale IP (IPv4 when available).
The overview's **Devices** picker also searches by name or IP. `ragtag0` shows
its own devices; use **Load devices…** if the personal socket requires authorization.

**Tailscale** and **ragtag0** each have their own connection and saved-profile controls.
Disconnect leaves the account signed in. The second menu addresses the personal daemon
at `/run/tailscale-personal/tailscaled.sock`. If its directory is restricted, **Load profiles…**,
**Connect…**, and **Disconnect…** request authorization via the system's `pkexec` and
Tailscale executable. For unattended access, the desktop user needs socket access and
operator permission on that daemon. The primary instance also needs operator permission
for changes. Set up accounts with Tailscale before switching profiles.

**Mullvad** shows tunnel status, relay constraints and remaining account time. Connect,
disconnect, reconnect or choose an exit country and city. Choosing a location updates
Mullvad's saved relay preference. Sign in with Mullvad first; tyvpn does not store credentials.

Requires a StatusNotifier-compatible tray and the corresponding local VPN daemons.
The clients are packaged with tyvpn; run the matching system services separately.

With the flake's Home Manager module:

```nix
programs.tyvpn = {
  enable = true;
  settings.ragtag_socket = "/run/tailscale-personal/tailscaled.sock";
};
```

Or set `ragtag_socket: /run/tailscale-personal/tailscaled.sock` in
`~/.config/tyvpn/config.yaml`. Use `tyvpn --config PATH run` to select another file.
