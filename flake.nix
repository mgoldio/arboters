{
  description = "arboters, the Lichess4545 Zulip bot, as a container image";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    flake-utils.url = "github:numtide/flake-utils";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    dull-nix.url = "github:dull-ca/nix";
  };

  outputs = { self, nixpkgs, flake-utils, rust-overlay, dull-nix }:
    flake-utils.lib.eachSystem [ "x86_64-linux" ] (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default dull-nix.overlays.default ];
        };
        inherit (pkgs) lib;

        toolchain = pkgs.rust-bin.stable.latest.default;
        rustPlatform = pkgs.makeRustPlatform {
          cargo = toolchain;
          rustc = toolchain;
        };
        version = (lib.importTOML ./Cargo.toml).workspace.package.version;
        httpPort = 8080;

        src = lib.fileset.toSource {
          root = ./.;
          fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./clippy.toml ./src ./.sqlx ./migrations ];
        };

        migrations = lib.fileset.toSource {
          root = ./migrations;
          fileset = ./migrations;
        };

        arboters = rustPlatform.buildRustPackage {
          pname = "arboters";
          inherit version src;
          cargoLock.lockFile = ./Cargo.lock;
          env.SQLX_OFFLINE = "true";
          doCheck = false;
          meta.mainProgram = "arboters";
        };

        naturalLanguageModel =
          let
            revision = "5954bbeb5c1eed367ed687f0d87ecd5062c849c8";
            file = name: hash: {
              inherit name;
              path = pkgs.fetchurl {
                url = "https://huggingface.co/Lichess4545/chess-league-bot-nlu/resolve/${revision}/${name}";
                inherit hash;
              };
            };
          in
          pkgs.linkFarm "chess-league-bot-nlu" [
            (file "config.json" "sha256-JkxGY5mh7373B57s+ZoKYXXFZzs44eoMriuP6BbeSjM=")
            (file "labels.json" "sha256-zYmhCHU6MVFLSkoJQ2dQ4PzRDepwMjHlrvtXl2aZOnQ=")
            (file "tokenizer.json" "sha256-vzRtZPbw+877TBtpKKmCQUZ9/zbG+65f4XhcT/kGZ/Q=")
            (file "onnx/model.onnx" "sha256-7mW2ahv+mbzWIEK6ylcvUStY6HGQrCXJe3D16fapBok=")
            (file "onnx/tags.onnx" "sha256-jk0R03pNkT1qDrmF0FdN2FjauIjPS1Wzaic5woK4TxE=")
          ];

        onnxRuntime = "${lib.getLib pkgs.onnxruntime}/lib/libonnxruntime.so";

        modelCheck = arboters.overrideAttrs (_: {
          doCheck = true;
          checkPhase = ''
            export ARBOTERS_NATURAL_LANGUAGE__MODEL=${naturalLanguageModel}
            export ARBOTERS_NATURAL_LANGUAGE__ONNX_RUNTIME=${onnxRuntime}
            cargo test --release --offline --locked --lib --no-run --message-format=json > test-build.json
            executable=$( ${pkgs.jq}/bin/jq -r 'select(.profile.test and .target.name == "arboters" and .executable != null) | .executable' test-build.json )
            ${pkgs.time}/bin/time -f '%M' -o peak-kib "$executable" --ignored --exact natural_language::tests::commands_are_read_with_their_event_and_arguments
            peak=$(cat peak-kib)
            echo "Peak model test RSS: $peak KiB"
            test "$peak" -lt 1048576
          '';
        });

        migrate = pkgs.writeShellApplication {
          name = "arboters-migrate";
          runtimeInputs = [ pkgs.sqlx-cli ];
          text = ''
            DATABASE_URL="$ARBOTERS_DATABASE__URL" exec sqlx migrate run --source ${migrations}
          '';
        };

        container = pkgs.dockerTools.buildLayeredImage {
          name = "arboters";
          tag = "latest";
          contents = [ pkgs.dockerTools.fakeNss pkgs.dockerTools.caCertificates arboters migrate ];
          extraCommands = "mkdir -m 1777 tmp";
          config = {
            Cmd = [ "arboters" ];
            User = "65534:65534";
            ExposedPorts."${toString httpPort}/tcp" = { };
            Env = [
              "HOME=/tmp"
              "SSL_CERT_FILE=/etc/ssl/certs/ca-bundle.crt"
              "ARBOTERS_HTTP__HOST=0.0.0.0"
              "ARBOTERS_HTTP__PORT=${toString httpPort}"
              "ARBOTERS_NATURAL_LANGUAGE__MODEL=${naturalLanguageModel}"
              "ARBOTERS_NATURAL_LANGUAGE__ONNX_RUNTIME=${onnxRuntime}"
            ];
            Labels = {
              "org.opencontainers.image.source" = "https://github.com/Lichess4545/arboters";
              "org.opencontainers.image.version" = version;
            };
          };
        };

        formatting = pkgs.runCommand "arboters-formatting" { nativeBuildInputs = [ toolchain ]; } ''
          rustfmt --check --edition 2024 ${src}/src/main.rs ${src}/src/lib.rs
          touch $out
        '';
      in
      {
        checks = {
          inherit arboters container formatting modelCheck;
          release-guards-hold = pkgs.releaseGuardsTest;
        };

        packages = {
          inherit arboters container;
          default = container;
          release = pkgs.mkReleaseCommand {
            repositoryUrl = "https://github.com/Lichess4545/arboters";
            hooks = ./ci/release-hooks.sh;
            releaseWorkflow = "release.yml";
          };
          release-guards = pkgs.releaseGuards;
        };
      });
}
