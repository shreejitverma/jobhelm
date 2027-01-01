//! Rebuilds a release when the web app it embeds changes.

use std::{env, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Other builds read the web app from disk while they run.
    if env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rerun-if-changed=../../web/dist");
        if !Path::new("../../web/dist/index.html").exists() {
            println!("cargo:warning=web/dist is missing, so this build has no web app in it");
        }
    }
}
