use super::{
    History, LtpAnalysis, MAX_LTP_SAMPLES, MAX_ORDER, Matrices, SUBFRAMES, Settings, Taps,
    check_lags, copy_residual,
};
use crate::oracle::{MAX_INTERNAL_SAMPLES, PcmBuffer};

unsafe extern "C" {
    fn silkr_oracle_find_ltp(
        taps: *mut i16,
        matrices: *mut i32,
        coding_gain: *mut i32,
        shifts: *mut i32,
        residual: *const i16,
        lags: *const i32,
        weights: *const i32,
        subframe: i32,
    );
    fn SKP_Silk_quant_LTP_gains_FIX(
        taps: *mut i16,
        indices: *mut i32,
        period: *mut i32,
        weights: *const i32,
        rate_weight: i32,
        low_complexity: i32,
    );
    fn silkr_oracle_ltp_filter(
        out: *mut i16,
        pcm: *const i16,
        taps: *const i16,
        lags: *const i32,
        inverse_gains: *const i32,
        subframe: i32,
        order: i32,
    );
    fn silkr_oracle_ltp_scale(
        index: *mut i32,
        scale: *mut i32,
        previous_gain: *mut i32,
        high_pass_gain: *mut i32,
        coding_gain: i32,
        loss: i32,
        packet_ms: i32,
        conditional: i32,
    );
    fn SKP_Silk_residual_energy16_covar_FIX(
        coefficients: *const i16,
        matrix: *const i32,
        correlations: *const i32,
        energy: i32,
        order: i32,
        coefficient_q: i32,
    ) -> i32;
    fn silkr_oracle_lpc_energy(
        energy: *mut i32,
        q: *mut i32,
        input: *const i16,
        coefficients: *const i16,
        gains: *const i32,
        subframe: i32,
        order: i32,
    );
}

pub fn find_ltp(
    residual: &[i16],
    lags: &[i32; SUBFRAMES],
    weights: &[i32; SUBFRAMES],
    subframe: usize,
) -> LtpAnalysis {
    check_subframe(subframe);
    let frame = SUBFRAMES * subframe;
    assert_eq!(residual.len(), 2 * frame);
    check_lags(lags, frame, 0);
    assert!(weights.iter().all(|&weight| (1..=32767).contains(&weight)));
    let mut scratch = PcmBuffer([0; MAX_LTP_SAMPLES + 1]);
    let residual = copy_residual(residual, &mut scratch);
    let mut out = LtpAnalysis::default();
    // SAFETY: Every validated lag window lies within the aligned residual copy.
    unsafe {
        silkr_oracle_find_ltp(
            out.taps_q14.as_flattened_mut().as_mut_ptr(),
            out.weights.as_flattened_mut().as_mut_ptr(),
            &mut out.coding_gain_q7,
            out.shifts.as_mut_ptr(),
            residual.as_ptr(),
            lags.as_ptr(),
            weights.as_ptr(),
            subframe as i32,
        )
    };
    out
}

pub fn quantize_ltp(
    taps: &mut Taps,
    weights: &Matrices,
    rate_weight: i32,
    low: bool,
) -> (i32, [i32; SUBFRAMES]) {
    assert!((1..=i16::MAX as i32).contains(&rate_weight));
    let mut period = 0;
    let mut indices = [0; SUBFRAMES];
    // SAFETY: Taps and weights have all four subframes; the SDK selects valid built-in table indices.
    unsafe {
        SKP_Silk_quant_LTP_gains_FIX(
            taps.as_flattened_mut().as_mut_ptr(),
            indices.as_mut_ptr(),
            &mut period,
            weights.as_flattened().as_ptr(),
            rate_weight,
            i32::from(low),
        )
    };
    (period, indices)
}

pub fn ltp_filter(
    output: &mut [i16],
    pcm: &[i16],
    taps: &Taps,
    lags: &[i32; SUBFRAMES],
    inverse_gains: &[i32; SUBFRAMES],
    subframe: usize,
    order: usize,
) {
    check_subframe(subframe);
    assert!(matches!(order, 10 | MAX_ORDER));
    let frame = SUBFRAMES * subframe;
    assert_eq!(pcm.len(), 2 * frame);
    assert_eq!(output.len(), SUBFRAMES * (subframe + order));
    check_lags(lags, frame, order);
    // SAFETY: Checked window sizes and lags bound every SDK read and write.
    unsafe {
        silkr_oracle_ltp_filter(
            output.as_mut_ptr(),
            pcm.as_ptr(),
            taps.as_flattened().as_ptr(),
            lags.as_ptr(),
            inverse_gains.as_ptr(),
            subframe as i32,
            order as i32,
        )
    };
}

pub fn ltp_scale(history: &mut History, gain: i32, settings: Settings) -> (i32, i32) {
    settings.validate();
    let (mut index, mut scale) = (0, 0);
    // SAFETY: Packet loss and size are in the SDK's range and all output pointers are valid.
    unsafe {
        silkr_oracle_ltp_scale(
            &mut index,
            &mut scale,
            &mut history.previous_coding_gain_q7,
            &mut history.high_pass_gain_q7,
            gain,
            settings.packet_loss,
            settings.packet_size_ms,
            settings.frames_in_packet,
        )
    };
    (index, scale)
}

pub fn covariance_energy(
    taps: &[i16],
    matrix: &[i32],
    correlations: &[i32],
    energy: i32,
    coefficient_q: u32,
) -> i32 {
    let order = taps.len();
    assert!((1..=MAX_ORDER).contains(&order) && (1..16).contains(&coefficient_q));
    assert_eq!(matrix.len(), order * order);
    assert_eq!(correlations.len(), order);
    // SAFETY: Valid order and Q bound all array accesses and shifts in the SDK calculation.
    unsafe {
        SKP_Silk_residual_energy16_covar_FIX(
            taps.as_ptr(),
            matrix.as_ptr(),
            correlations.as_ptr(),
            energy,
            order as i32,
            coefficient_q as i32,
        )
    }
}

pub fn lpc_energy<const ORDER: usize>(
    input: &[i16],
    coefficients: &[[i16; ORDER]; 2],
    gains: &[i32; SUBFRAMES],
    subframe: usize,
) -> ([i32; SUBFRAMES], [i32; SUBFRAMES]) {
    check_subframe(subframe);
    assert!(matches!(ORDER, 10 | MAX_ORDER));
    assert_eq!(input.len(), SUBFRAMES * (subframe + ORDER));
    let mut energy = [0; SUBFRAMES];
    let mut q = [0; SUBFRAMES];
    // SAFETY: Input, both coefficient sets, and outputs have the validated SDK lengths.
    unsafe {
        silkr_oracle_lpc_energy(
            energy.as_mut_ptr(),
            q.as_mut_ptr(),
            input.as_ptr(),
            coefficients.as_flattened().as_ptr(),
            gains.as_ptr(),
            subframe as i32,
            ORDER as i32,
        )
    };
    (energy, q)
}

fn check_subframe(subframe: usize) {
    assert!((1..=MAX_INTERNAL_SAMPLES / SUBFRAMES).contains(&subframe));
}
