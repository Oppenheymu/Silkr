use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    build_oracle()
}

fn build_oracle() -> io::Result<()> {
    let sdk = PathBuf::from("vendor/silk");
    let source = sdk.join("src");
    println!("cargo:rerun-if-changed={}", sdk.display());

    let mut files = fs::read_dir(&source)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.retain(|path| path.extension().is_some_and(|extension| extension == "c"));
    // The LPC oracle includes this source to check the private LDL pivots.
    files.retain(|path| {
        path.file_name()
            .is_none_or(|name| name != "SKP_Silk_solve_LS_FIX.c")
    });
    files.sort();

    let mut build = cc::Build::new();
    build
        .std("c11")
        .warnings_into_errors(true)
        .include(sdk.join("interface"))
        .include(&source)
        .define("NO_ASM", None)
        // The SDK uses two's-complement wrapping in the fixed-point DSP.
        .flag_if_supported("-fwrapv")
        .files(files);

    // The SDK API oracle uses the shim's encoder and state constructors.
    println!("cargo:rerun-if-changed=csrc/shim.c");
    build.file("csrc/shim.c");
    println!("cargo:rerun-if-changed=csrc/decode_frame.h");
    for bridge in [
        "csrc/dec_api.c",
        "csrc/decode_frame.c",
        "csrc/decoder_core.c",
        "csrc/dsp.c",
        "csrc/encoder.c",
        "csrc/entropy.c",
        "csrc/fixed.c",
        "csrc/lpc_dec.c",
        "csrc/lpc_enc.c",
        "csrc/nlsf_enc.c",
        "csrc/nsq.c",
        "csrc/pitch_enc.c",
        "csrc/pred_enc.c",
        "csrc/resampler.c",
        "csrc/shaping.c",
        "csrc/tables.c",
        "csrc/vad_bw.c",
    ] {
        println!("cargo:rerun-if-changed={bridge}");
        build.file(bridge);
    }

    if env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("big") {
        build.define("_SYSTEM_IS_BIG_ENDIAN", None);
    }
    build.compile("silkr_sdk");
    Ok(())
}
