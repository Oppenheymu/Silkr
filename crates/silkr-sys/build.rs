use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    let engine = env::var_os("CARGO_FEATURE_ENGINE").is_some();
    let oracle = env::var_os("CARGO_FEATURE_ORACLE").is_some();
    if !engine && !oracle {
        return Ok(());
    }

    let sdk = PathBuf::from("../../vendor/silk");
    let source = sdk.join("src");
    println!("cargo:rerun-if-changed={}", sdk.display());

    let mut files = fs::read_dir(&source)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    files.retain(|path| path.extension().is_some_and(|extension| extension == "c"));
    if oracle {
        // The LPC oracle includes this source to check the private LDL pivots.
        files.retain(|path| {
            path.file_name()
                .is_none_or(|name| name != "SKP_Silk_solve_LS_FIX.c")
        });
    }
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

    // The decoder API oracle uses the engine's encoder and state constructors.
    println!("cargo:rerun-if-changed=src/shim.c");
    build.file("src/shim.c");
    if oracle {
        println!("cargo:rerun-if-changed=src/oracle_dec_api.c");
        println!("cargo:rerun-if-changed=src/oracle_decode_frame.c");
        println!("cargo:rerun-if-changed=src/oracle_decode_frame.h");
        println!("cargo:rerun-if-changed=src/oracle_decoder_core.c");
        println!("cargo:rerun-if-changed=src/oracle_encoder.c");
        println!("cargo:rerun-if-changed=src/oracle_dsp.c");
        println!("cargo:rerun-if-changed=src/oracle_entropy.c");
        println!("cargo:rerun-if-changed=src/oracle_fixed.c");
        println!("cargo:rerun-if-changed=src/oracle_lpc_dec.c");
        println!("cargo:rerun-if-changed=src/oracle_lpc_enc.c");
        println!("cargo:rerun-if-changed=src/oracle_nlsf_enc.c");
        println!("cargo:rerun-if-changed=src/oracle_nsq.c");
        println!("cargo:rerun-if-changed=src/oracle_pitch_enc.c");
        println!("cargo:rerun-if-changed=src/oracle_pred_enc.c");
        println!("cargo:rerun-if-changed=src/oracle_resampler.c");
        println!("cargo:rerun-if-changed=src/oracle_shaping.c");
        println!("cargo:rerun-if-changed=src/oracle_tables.c");
        println!("cargo:rerun-if-changed=src/oracle_vad_bw.c");
        build.files([
            "src/oracle_dec_api.c",
            "src/oracle_decode_frame.c",
            "src/oracle_decoder_core.c",
            "src/oracle_encoder.c",
            "src/oracle_dsp.c",
            "src/oracle_entropy.c",
            "src/oracle_fixed.c",
            "src/oracle_lpc_dec.c",
            "src/oracle_lpc_enc.c",
            "src/oracle_nlsf_enc.c",
            "src/oracle_nsq.c",
            "src/oracle_pitch_enc.c",
            "src/oracle_pred_enc.c",
            "src/oracle_resampler.c",
            "src/oracle_shaping.c",
            "src/oracle_tables.c",
            "src/oracle_vad_bw.c",
        ]);
    }

    if env::var("CARGO_CFG_TARGET_ENDIAN").as_deref() == Ok("big") {
        build.define("_SYSTEM_IS_BIG_ENDIAN", None);
    }
    build.compile("silkr_sdk");
    Ok(())
}
