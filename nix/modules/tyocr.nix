{self}: {
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.programs.tyocr;
in {
  options.programs.tyocr = {
    enable = lib.mkEnableOption "tyocr screen text selection";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.tyocr or self.packages.${pkgs.stdenv.hostPlatform.system}.tyocr;
      defaultText = lib.literalExpression "pkgs.tyocr";
      description = "The tyocr package to use.";
    };
  };
  config.home.packages = lib.mkIf cfg.enable [cfg.package];
}
