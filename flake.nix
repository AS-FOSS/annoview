{
  description = "Annoview: screenshot annotator and image viewer";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      lib = pkgs.lib;
      runtimeTools = with pkgs; [ wl-clipboard grim slurp ];
      # Only the GIO client module is needed, it reads folder metadata over D-Bus.
      gvfsClient = pkgs.gvfs.override { udevSupport = false; };
      # One loader cache for every format. webp, avif and jxl ship caches that no setup hook reads.
      loaderPackages = with pkgs; [ gdk-pixbuf librsvg webp-pixbuf-loader libavif libjxl libheif.lib ];
      pixbufLoaders = pkgs.runCommand "annoview-pixbuf-loaders.cache" { } (''
        ${pkgs.gdk-pixbuf.dev}/bin/gdk-pixbuf-query-loaders \
      '' + lib.concatMapStringsSep " "
        (p: "${p}/${pkgs.gdk-pixbuf.moduleDir}/*.so") loaderPackages + " > $out");
    in {
      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "annoview";
        version = "2026.12.19";
        src = lib.cleanSourceWith {
          src = ./.;
          filter = path: type:
            let b = baseNameOf path; in
            !(builtins.elem b [ "legacy" "target" "result" ".git" "backup" ]);
        };
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = with pkgs; [ pkg-config wrapGAppsHook4 ];
        buildInputs = with pkgs; [
          gtk4 libadwaita cairo pango glib gdk-pixbuf gvfsClient
        ];
        gappsWrapperArgs = [ "--prefix" "PATH" ":" (lib.makeBinPath runtimeTools) ];
        # The later --set wins over the one the GTK wrapper hook adds.
        preFixup = ''
          gappsWrapperArgs+=(--set GDK_PIXBUF_MODULE_FILE ${pixbufLoaders})
        '';
        postInstall = ''
          install -Dm644 data/io.github.sadigaxund.Annoview.desktop \
            $out/share/applications/io.github.sadigaxund.Annoview.desktop
          install -Dm644 data/icons/io.github.sadigaxund.Annoview.svg \
            $out/share/icons/hicolor/scalable/apps/io.github.sadigaxund.Annoview.svg
        '';
        meta = {
          description = "Screenshot annotator and image viewer";
          license = lib.licenses.mit;
          mainProgram = "annoview";
        };
      };

      apps.${system}.default = {
        type = "app";
        program = "${self.packages.${system}.default}/bin/annoview";
      };

      checks.${system}.formats = pkgs.runCommand "annoview-formats" { nativeBuildInputs = [ pkgs.sway ]; } ''
        bash ${./tests/formats.sh} ${self.packages.${system}.default}/bin/annoview ${./tests/formats}
        touch $out
      '';

      devShells.${system}.default = pkgs.mkShell {
        GIO_EXTRA_MODULES = "${gvfsClient}/lib/gio/modules";
        # Setup hooks set this variable too, so it is set after them.
        shellHook = ''
          export GDK_PIXBUF_MODULE_FILE=${pixbufLoaders}
        '';
        nativeBuildInputs = with pkgs; [ pkg-config wrapGAppsHook4 ];
        buildInputs = with pkgs; [
          rustc cargo clippy rustfmt gtk4 libadwaita cairo pango glib
          gdk-pixbuf adwaita-icon-theme gvfsClient
        ] ++ runtimeTools;
      };
    };
}
