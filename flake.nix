{
  description = "zgui development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    nix-rust-wrangler = {
      url = "github:Janrupf/nix-rust-wrangler";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      nix-rust-wrangler,
      rust-overlay,
    }:
    let
      rustOverlayInstance = (import rust-overlay);
    in
    (flake-utils.lib.eachSystem [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ] (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [
            rustOverlayInstance
            nix-rust-wrangler.overlays.default
          ];
        };

        nix-rust-wrangler-lib = nix-rust-wrangler.lib.${system};

        lib = pkgs.lib;
        onHost = builtins.filter (lib.meta.availableOn pkgs.stdenv.hostPlatform);

        wrangler = pkgs.nix-rust-wrangler.overrideAttrs (old: {
          postPatch = (old.postPatch or "") + ''
            substituteInPlace src/invoker/mod.rs \
              --replace-fail 'home.join("lib")' 'std::path::PathBuf::from(home).join("lib")'
            substituteInPlace src/nix/config.rs \
              --replace-fail 'std::env::current_exe().map_err' 'std::env::current_exe().and_then(|p| p.canonicalize()).map_err'
          '';
        });
        toolchainFile = (builtins.fromTOML (builtins.readFile ./rust-toolchain.toml)).toolchain;

        toolchain = pkgs.rust-bin.fromRustupToolchain (
          toolchainFile
          // {
            components = (toolchainFile.components or [ ]) ++ [ "rust-analyzer" ];
          }
        );

        toolchainCollection = nix-rust-wrangler-lib.mkToolchainCollection [
          ((nix-rust-wrangler-lib.deriveToolchainInstance toolchain).addName "default")
        ];

        runtimeLibraries = with pkgs; [
          libGL
          libinput
          libx11
          libxcursor
          libxi
          libxkbcommon
          libxrandr
          seatd
          vulkan-loader
          wayland
        ];
      in
      {
        devShells.default = pkgs.mkShell (
          {
            NIX_RUST_WRANGLER_TOOLCHAIN_COLLECTION = toolchainCollection;

            nativeBuildInputs = with pkgs; [
              pkg-config
              stdenv.cc
              wrangler
              python3
            ];

            buildInputs = onHost (
              with pkgs;
              [
                fontconfig
                libdrm
                libxkbcommon
                wayland
              ]
            );

            LIBCLANG_PATH = "${pkgs.libclang.lib}/lib";
            BINDGEN_EXTRA_CLANG_ARGS =
              let
                stdenv = pkgs.stdenv;
              in
              pkgs.lib.strings.concatStringsSep " " (
                (map builtins.readFile [
                  "${stdenv.cc}/nix-support/libc-crt1-cflags"
                  "${stdenv.cc}/nix-support/libc-cflags"
                  "${stdenv.cc}/nix-support/cc-cflags"
                  "${stdenv.cc}/nix-support/libcxx-cxxflags"
                ])
                ++ (pkgs.lib.lists.optional stdenv.cc.isClang "-idirafter ${stdenv.cc.cc}/lib/clang/${pkgs.lib.getVersion stdenv.cc.cc}/include")
                ++ (pkgs.lib.lists.optional stdenv.cc.isGNU "-isystem ${stdenv.cc.cc}/include/c++/${pkgs.lib.getVersion stdenv.cc.cc}
           -isystem ${stdenv.cc.cc}/include/c++/${pkgs.lib.getVersion stdenv.cc.cc}/${stdenv.hostPlatform.config}
           -idirafter ${stdenv.cc.cc}/lib/gcc/${stdenv.hostPlatform.config}/${pkgs.lib.getVersion stdenv.cc.cc}/include")
              );
          }
          // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibraries;
          }
        );
      }
    ));
}
