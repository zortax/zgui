# zgui-dylib

The crates [zgui](https://crates.io/crates/zgui) is built from, compiled into one Rust shared
library. Do not depend on this crate. Turn on the `dynamic_linking` feature of `zgui` instead:

```console
cargo run --features zgui/dynamic_linking
```

A change to the application then relinks only the application. Use the feature for development
only. See the zgui README for the details.
