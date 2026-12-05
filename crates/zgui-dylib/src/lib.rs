//! The crates `zgui` is built from, compiled into one Rust shared library.
//!
//! The `dynamic_linking` feature of `zgui` links an application against this library. Then a change
//! to the application relinks only the application, and the framework is linked once. An
//! application never names this crate.
//!
//! Use the feature for development only. A program linked this way needs this library and the Rust
//! standard library on the loader path when it starts. `cargo run` and `cargo test` set that path.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

// The crates in the library. rustc links only the crates that the source names, so each
// dependency in the manifest has one line here, with the same target condition.
extern crate zgui_atlas;
extern crate zgui_bits;
extern crate zgui_canvas;
extern crate zgui_custom;
extern crate zgui_elements;
extern crate zgui_geom;
extern crate zgui_layout;
extern crate zgui_platform;
extern crate zgui_reactive;
extern crate zgui_render;
extern crate zgui_render_vector_vello;
extern crate zgui_render_wgpu;
extern crate zgui_runtime;
extern crate zgui_scene;
extern crate zgui_shader;
extern crate zgui_text;
extern crate zgui_text_parley;
#[cfg(feature = "tokio")]
extern crate zgui_tokio;
extern crate zgui_view;
extern crate zgui_vocab;
extern crate zgui_wgpu;

#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]
extern crate zgui_platform_wayland;
#[cfg(target_arch = "wasm32")]
extern crate zgui_platform_web;
#[cfg(not(target_arch = "wasm32"))]
extern crate zgui_platform_winit;
