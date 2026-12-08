# tymail

Click the tray envelope to see unread mail by account. Select an account to open its inbox, or select a message for **Open in webmail**, **Reply** (when a reply address is available), and **Unsubscribe**. Reply opens a draft in your default mail app. Unsubscribe opens the sender's `List-Unsubscribe` web link or email draft. If the header has no supported link, tymail looks in the HTML and plain-text body of messages up to 2 MiB. This lookup leaves the message unread.

Gmail links use Google's IMAP thread ID and account selector; sign in to the same account in your browser. Mute notifications in the menu to keep checking without alerts. Mute survives restarts. The first successful check sets a baseline without notifying about old mail.

Import `homeManagerModules.tymail` and set `programs.tymail.enable = true`. Put the following YAML keys under `programs.tymail.settings`, or use `~/.config/tymail/config.yaml`:

```yaml
poll_seconds: 60
accounts:
  Personal:
    server: imap.gmail.com
    user: me@example.com
    passwordFile: /run/secrets/gmail
    webmailUrl: https://mail.google.com/mail/?authuser=me@example.com#inbox
```

Add another named entry under `accounts` for each inbox. Use an app password for Gmail. Only the runtime file path belongs in configuration. Connections use verified TLS (default `port: 993`); checks fetch headers without marking messages read. For other webmail providers, set `messageUrl` to an HTTPS template containing `{uid}` if they support direct links, otherwise message clicks open `webmailUrl`.

`tymail run` starts the applet. `tymail list` prints the cached inboxes as JSON, including up to 30 unread messages per account. `tymail status` totals unread messages across reachable accounts; `tymail refresh` requests an immediate check. The Nix package supplies Python 3, `notify-send` and `xdg-open`; the desktop session supplies a StatusNotifier tray and notification server.
