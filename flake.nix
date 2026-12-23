{
  description = "Vinyl - native GPU-drawn music player";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = nixpkgs.lib.genAttrs systems;

      mkVinyl =
        pkgs:
        let
          inherit (pkgs) lib stdenv;
          cargoToml = lib.importTOML ./native/Cargo.toml;

          # lindera downloads its japanese dictionary while building, which the nix sandbox can't, so it's fetched here and seeded into its cache
          ipadicArchive = pkgs.fetchurl {
            url = "https://lindera.dev/mecab-ipadic-2.7.0-20250920.tar.gz";
            hash = "sha256-p7qfZF/+cJTlauHEqB0QDfj7seKLvheSYi6XKOFi2z0=";
          };

          linuxRuntimeLibs = with pkgs; [
            alsa-lib
            vulkan-loader
            wayland
            libxkbcommon
            libx11
            libxcb
            libxcursor
            libxrandr
            libxi
          ];

          desktopItem = pkgs.makeDesktopItem {
            name = "vinyl";
            exec = "vinyl";
            icon = "vinyl";
            desktopName = "Vinyl";
            comment = "Native desktop music player";
            terminal = false;
            categories = [
              "AudioVideo"
              "Audio"
              "Music"
              "Player"
            ];
            startupWMClass = "vinyl";
          };
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "vinyl";
          version = cargoToml.package.version;

          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [
              ./core
              ./native
              ./LICENSE
            ];
          };

          cargoRoot = "native";
          buildAndTestSubdir = "native";
          cargoLock.lockFile = ./native/Cargo.lock;

          nativeBuildInputs = [
            pkgs.makeBinaryWrapper
            pkgs.pkg-config
          ]
          ++ lib.optionals stdenv.hostPlatform.isLinux [
            pkgs.copyDesktopItems
          ];

          buildInputs = [
            pkgs.sqlite
          ]
          ++ lib.optionals stdenv.hostPlatform.isLinux [
            pkgs.alsa-lib
          ];

          desktopItems = lib.optionals stdenv.hostPlatform.isLinux [
            desktopItem
          ];

          preConfigure = ''
            export LINDERA_BUILD_DICTIONARY_FROM_SOURCE=1
            export LINDERA_BUILD_DICTIONARY_CACHE_DIR="$TMPDIR/lindera-cache"
            mkdir -p "$LINDERA_BUILD_DICTIONARY_CACHE_DIR/7.2.0-fmt3"
            cp "${ipadicArchive}" \
              "$LINDERA_BUILD_DICTIONARY_CACHE_DIR/7.2.0-fmt3/mecab-ipadic-2.7.0-20250920.tar.gz"
          '';

          postInstall = ''
          ''
          + lib.optionalString stdenv.hostPlatform.isLinux ''
            install -Dm644 native/assets/app-icons/32x32.png \
              "$out/share/icons/hicolor/32x32/apps/vinyl.png"
            install -Dm644 native/assets/app-icons/128x128.png \
              "$out/share/icons/hicolor/128x128/apps/vinyl.png"
            install -Dm644 native/assets/app-icons/128x128@2x.png \
              "$out/share/icons/hicolor/256x256/apps/vinyl.png"
            install -Dm644 native/assets/app-icons/icon.png \
              "$out/share/pixmaps/vinyl.png"
            install -Dm644 LICENSE \
              "$out/share/licenses/vinyl/LICENSE"
          '';

          postFixup =
            lib.optionalString stdenv.hostPlatform.isLinux ''
              patchelf --add-rpath "${lib.makeLibraryPath linuxRuntimeLibs}" "$out/bin/vinyl"
            ''
            + ''
              wrapProgram "$out/bin/vinyl" \
                --suffix PATH : "${
                  lib.makeBinPath ([ pkgs.ffmpeg ] ++ lib.optionals stdenv.hostPlatform.isLinux [ pkgs.xdg-utils ])
                }"
            '';

          meta = {
            description = "Vinyl for your computer, drawn natively on the GPU";
            homepage = "https://github.com/Eduardo2506/VinylPC-Phone";
            license = lib.licenses.gpl3Only;
            mainProgram = "vinyl";
            platforms = systems;
          };
        };
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          vinyl = mkVinyl pkgs;
        in
        {
          default = vinyl;
          inherit vinyl;
        }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = nixpkgs.lib.getExe self.packages.${system}.default;
          meta = self.packages.${system}.default.meta;
        };
        vinyl = self.apps.${system}.default;
      });

      overlays.default = final: _prev: {
        vinyl = mkVinyl final;
      };

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          inherit (pkgs) lib stdenv;
          linuxLibs = with pkgs; [
            alsa-lib
            vulkan-loader
            wayland
            libxkbcommon
            libx11
            libxcb
            libxcursor
            libxrandr
            libxi
          ];
        in
        {
          default = pkgs.mkShell {
            packages =
              with pkgs;
              [
                cargo
                rustc
                rustfmt
                clippy
                ffmpeg
                pkg-config
              ];

            buildInputs = [
              pkgs.sqlite
            ]
            ++ lib.optionals stdenv.hostPlatform.isLinux linuxLibs;

            env = lib.optionalAttrs stdenv.hostPlatform.isLinux {
              LD_LIBRARY_PATH = lib.makeLibraryPath linuxLibs;
            };
          };
        }
      );
    };
}
