# typort

`typort` shows the TCP ports your user is listening on (Vite, Next.js, `python -m
http.server`, Rails, anything) in the tray. Open one in the browser, copy its URL, or stop it.

## Features

- Tray menu with one entry per port: `:5173  My App · vite · my-app`. The first part is the
  page's `<title>`, fetched from the port when `fetch_titles` is on (off by default). Names come from the command
  line, so a Node or Python server shows as `vite`, `next` or `http.server` rather than
  `node`, and the project is the server's working directory.
- Each entry shows the URL (click it to open it in the browser), **Copy URL**, the PIDs and
  command, directory, and whether it is reachable from other machines (`localhost only` /
  `all interfaces`).
- **Stop** (SIGTERM) and **Force kill** (SIGKILL), plus **Stop all**.
- The icon only shows while something is listening, and is yellow then.
- CLI for scripts and keybindings, and `status --follow` for bars.
- Reads the current user's sockets from `/proc` without root, `ss` or `lsof`.

Only your own processes are listed. A hardened service (e.g. a systemd unit that blocks
access to its file descriptors) still shows its port, with the process as `unknown`.

## Commands

```sh
typort run                 # tray applet (the default)
typort list                # PORT PID PROCESS REACH URL TITLE
typort list --json         # or --all to include ignored ports
typort open 5173           # in the browser
typort url 5173            # print the URL
typort kill 5173           # SIGTERM; --force for SIGKILL
typort status [--follow] [--format plain|json|polybar]
typort validate-config
```

## Configuration

`./typort.yaml` or `~/.config/typort/config.yaml`. Every key is optional. These are the
defaults:

```yaml
ignore_ports: []              # never shown
ignore_processes: [kdeconnectd]  # by name as `typort list` prints it; case-insensitive
https_ports: []               # opened with https:// (no title is fetched)
fetch_titles: false           # GET each port to show its page <title>
# browser: [firefox, --new-tab]  # URL is appended; default xdg-open
refresh_seconds: 2               # polling interval when typortd is unavailable
```

With Home Manager:

```nix
programs.typort = {
  enable = true;
  settings.ignore_ports = [8384 22000]; # Syncthing (its process is hidden, so match by port)
};
```

### Event-driven updates on NixOS

In the **system** configuration:

```nix
imports = [inputs.tys-tools.nixosModules.typortd];
services.typortd.enable = true;
```

`typortd` uses a private tracefs instance filtered to TCP transitions into or out of
`LISTEN`. The unit opens the trace pipe and drops privileges before starting the
daemon. Bursts generate a single payload-free `org.tytools.Typort1.ListenersChanged`
system-bus signal per 100 ms window. No kernel module or BPF tooling is installed.

The tray and `status --follow` rescan on these signals and reconcile once a minute
for missed events and process metadata changes. When the helper stops they resume
polling at `refresh_seconds`; installing or restarting it requires no client restart.
The one-shot commands always read the current state directly.
