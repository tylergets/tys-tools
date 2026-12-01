{self}:
import ./lib.nix {inherit self;} {
  name = "tyusb";
  description = "USBGuard device prompts";
}
