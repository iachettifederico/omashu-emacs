use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=MRUBY_PREFIX");
    println!("cargo:rerun-if-changed=src/ruby/shim.c");

    let prefix = env::var("MRUBY_PREFIX")
        .expect("MRUBY_PREFIX must point to an mruby installation (run through `devenv shell -- ...`)");
    let prefix = PathBuf::from(prefix);
    let flags_path = prefix.join("lib/libmruby.flags.mak");
    println!("cargo:rerun-if-changed={}", flags_path.display());
    let flags = fs::read_to_string(&flags_path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", flags_path.display()));

    let defines: Vec<_> = flags
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("-D"))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let include = flags
        .split_whitespace()
        .find_map(|word| word.strip_prefix("-I"))
        .map(|path| path.trim_matches('"').replace("$(MRUBY_PACKAGE_DIR)", &prefix.display().to_string()))
        .map(PathBuf::from)
        .unwrap_or_else(|| prefix.join("include"));

    let mut build = cc::Build::new();
    build.file("src/ruby/shim.c").include("src/ruby").include(include);
    for define in defines {
        build.define(define, None);
    }
    build.compile("mruby_shim");

    println!("cargo:rustc-link-search=native={}", prefix.join("lib").display());
    println!("cargo:rustc-link-lib=static=mruby");
    println!("cargo:rustc-link-lib=m");
}
