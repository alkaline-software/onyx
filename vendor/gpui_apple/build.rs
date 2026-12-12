//! (Studio change.) The shaders with the types they share with gpui put
//! before them, for the system to compile at launch (`runtime_shaders`,
//! which Onyx always asks for). Upstream makes the types' header from
//! gpui's source at each build, which stands beside it in zed's
//! workspace; here it is carried, as that build wrote it (`src/scene.h`,
//! UPSTREAM.md).

use std::{env, fs, path::PathBuf};

fn main() {
    for file in ["src/scene.h", "src/shaders.metal"] {
        println!("cargo:rerun-if-changed={file}");
    }
    let header = fs::read_to_string("src/scene.h").expect("the shaders' types");
    let shaders = fs::read_to_string("src/shaders.metal").expect("the shaders");
    let out = PathBuf::from(env::var("OUT_DIR").expect("cargo names it")).join("stitched_shaders.metal");
    fs::write(out, format!("{header}\n{shaders}")).expect("writing the shaders");
}
