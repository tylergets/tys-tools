{self}: {
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.services.typortd;
  name = "org.tytools.Typort1";
  instance = "/sys/kernel/tracing/instances/typortd";
  policy = pkgs.writeTextDir "share/dbus-1/system.d/typortd.conf" ''
    <busconfig>
      <policy user="typortd">
        <allow own="${name}"/>
      </policy>
    </busconfig>
  '';
in {
  options.services.typortd = {
    enable = lib.mkEnableOption "event-driven TCP listener updates for typort";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.typort or self.packages.${pkgs.stdenv.hostPlatform.system}.typort;
      description = "Package providing the typortd binary.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.dbus.packages = [policy];
    users.groups.typortd = {};
    users.users.typortd = {
      isSystemUser = true;
      group = "typortd";
    };
    systemd.services.typortd = {
      description = "Notify typort when TCP listeners change";
      wantedBy = ["multi-user.target"];
      after = ["sys-kernel-tracing.mount" "dbus.service"];
      requires = ["sys-kernel-tracing.mount"];
      bindsTo = ["dbus.service"];
      partOf = ["dbus.service"];
      preStart = ''
        mkdir -p ${instance}
        cd ${instance}
        echo 8 > buffer_size_kb
        if test -e buffer_percent; then echo 0 > buffer_percent; fi
        cd events/sock/inet_sock_set_state
        echo 'protocol == 6 && (oldstate == 10 || newstate == 10)' > filter
        echo 1 > enable
      '';
      # Only setup and opening the private trace pipe require root. The D-Bus
      # process inherits the read descriptor, no groups or capabilities.
      script = ''
        exec ${pkgs.util-linux}/bin/setpriv --reuid=typortd --regid=typortd \
          --clear-groups --bounding-set=-all --no-new-privs \
          ${cfg.package}/bin/typortd < ${instance}/trace_pipe
      '';
      postStop = ''
        if test -d ${instance}; then rmdir ${instance}; fi
      '';
      serviceConfig = {
        Type = "dbus";
        BusName = name;
        Restart = "on-failure";
        RestartSec = 10;
        ProtectHome = true;
        NoNewPrivileges = true;
        RestrictAddressFamilies = ["AF_UNIX"];
      };
    };
  };
}
