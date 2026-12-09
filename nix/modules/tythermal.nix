{self}:
import ./lib.nix {inherit self;} {
  name = "tythermal";
  description = "CPU thermal watchdog";
  settingsExample = {warn_c = 98;};
}
