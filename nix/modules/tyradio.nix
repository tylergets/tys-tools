{self}:
import ./lib.nix {inherit self;} {
  name = "tyradio";
  description = "Internet radio tray player";
  settingsExample = {
    groups = [
      {
        group = "Chill";
        stations = [
          {
            name = "Groove Salad";
            url = "https://somafm.com/groovesalad.pls";
          }
        ];
      }
    ];
  };
}
