{self}:
import ./lib.nix {inherit self;} {
  name = "tycut";
  description = "tycut per-application shortcut sheets";
  hasService = false;
  settingsExample.apps.firefox."Ctrl+L" = "Focus address bar";
}
