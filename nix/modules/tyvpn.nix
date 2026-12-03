{self}:
import ./lib.nix {inherit self;} {
  name = "tyvpn";
  description = "Tailscale and Mullvad VPN tray";
  settingsExample.ragtag_socket = "/run/tailscale-personal/tailscaled.sock";
}
