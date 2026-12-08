{self}:
import ./lib.nix {inherit self;} {
  name = "tymail";
  description = "Multi-account IMAP inbox tray";
}
