use napi_derive::napi;
use silkr_core::{Error, Limits};

use super::Operation;

/// Options for encoding signed 16-bit little-endian mono PCM.
#[napi(object, object_to_js = false)]
#[derive(Default)]
pub struct EncodeOptions {
    /// PCM input rate in Hz. Defaults to 24000.
    #[napi(ts_type = "8000 | 12000 | 16000 | 24000 | 32000 | 44100 | 48000")]
    pub sample_rate: Option<f64>,
    /// Target active speech rate in bits per second (5000 through 100000). Defaults to 24000.
    pub bit_rate: Option<f64>,
    /// Maximum internal codec rate in Hz. Defaults to 24000.
    #[napi(ts_type = "8000 | 12000 | 16000 | 24000")]
    pub max_internal_sample_rate: Option<f64>,
    /// Encoder complexity, from 0 (lowest) to 2 (highest). Defaults to 2.
    #[napi(ts_type = "0 | 1 | 2")]
    pub complexity: Option<f64>,
    /// Emit zero-length packets during silence. Defaults to false.
    pub use_dtx: Option<bool>,
    /// Enable in-band forward error correction. Defaults to false.
    pub use_in_band_fec: Option<bool>,
    /// Expected packet loss (0 through 100 percent). Defaults to 0.
    pub packet_loss_percentage: Option<f64>,
    /// Use the Tencent header and omit the end marker. Defaults to true.
    pub tencent_header: Option<bool>,
    /// Maximum input size in bytes, checked before copying.
    pub max_input_bytes: Option<f64>,
    /// Maximum SILK size in bytes, including container framing.
    pub max_output_bytes: Option<f64>,
    /// Maximum duration in milliseconds, including tail padding.
    pub max_duration_ms: Option<f64>,
}

impl TryFrom<EncodeOptions> for Operation {
    type Error = Error;

    fn try_from(options: EncodeOptions) -> Result<Self, Error> {
        let (codec, limits) = options.validated()?;
        Ok(Self::Encode(codec, limits))
    }
}

impl EncodeOptions {
    pub(super) fn validated(self) -> Result<(silkr_core::EncodeOptions, Limits), Error> {
        let options = self;
        let defaults = silkr_core::EncodeOptions::default();
        let codec = silkr_core::EncodeOptions {
            sample_rate: option_value(options.sample_rate, defaults.sample_rate, "sampleRate")?,
            bit_rate: option_value(options.bit_rate, defaults.bit_rate, "bitRate")?,
            max_internal_sample_rate: option_value(
                options.max_internal_sample_rate,
                defaults.max_internal_sample_rate,
                "maxInternalSampleRate",
            )?,
            complexity: option_value(options.complexity, defaults.complexity, "complexity")?,
            use_dtx: options.use_dtx.unwrap_or(defaults.use_dtx),
            use_in_band_fec: options.use_in_band_fec.unwrap_or(defaults.use_in_band_fec),
            packet_loss_percentage: option_value(
                options.packet_loss_percentage,
                defaults.packet_loss_percentage,
                "packetLossPercentage",
            )?,
            tencent_header: options.tencent_header.unwrap_or(defaults.tencent_header),
        };
        Ok((
            codec,
            limits(
                options.max_input_bytes,
                options.max_output_bytes,
                options.max_duration_ms,
            )?,
        ))
    }
}

/// Options for decoding into signed 16-bit little-endian mono PCM.
#[napi(object, object_to_js = false)]
#[derive(Default)]
pub struct DecodeOptions {
    /// PCM output rate in Hz. Defaults to 24000.
    #[napi(ts_type = "8000 | 12000 | 16000 | 24000 | 32000 | 44100 | 48000")]
    pub sample_rate: Option<f64>,
    /// Conceal explicit missing packets. Defaults to true.
    pub loss_concealment: Option<bool>,
    /// Maximum input size in bytes, checked before copying.
    pub max_input_bytes: Option<f64>,
    /// Maximum decoded PCM size in bytes.
    pub max_output_bytes: Option<f64>,
    /// Maximum duration in milliseconds, including concealed frames.
    pub max_duration_ms: Option<f64>,
}

impl TryFrom<DecodeOptions> for Operation {
    type Error = Error;

    fn try_from(options: DecodeOptions) -> Result<Self, Error> {
        let (codec, limits) = options.validated()?;
        Ok(Self::Decode(codec, limits))
    }
}

impl DecodeOptions {
    pub(super) fn validated(self) -> Result<(silkr_core::DecodeOptions, Limits), Error> {
        let options = self;
        let defaults = silkr_core::DecodeOptions::default();
        let codec = silkr_core::DecodeOptions {
            sample_rate: option_value(options.sample_rate, defaults.sample_rate, "sampleRate")?,
            loss_concealment: options
                .loss_concealment
                .unwrap_or(defaults.loss_concealment),
        };
        Ok((
            codec,
            limits(
                options.max_input_bytes,
                options.max_output_bytes,
                options.max_duration_ms,
            )?,
        ))
    }
}

fn limits(input: Option<f64>, output: Option<f64>, duration: Option<f64>) -> Result<Limits, Error> {
    fn limit(value: Option<f64>, name: &'static str) -> Result<Option<u64>, Error> {
        const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
        match value {
            None => Ok(None),
            Some(n) if n.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(&n) => {
                Ok(Some(n as u64))
            }
            Some(_) => Err(Error::InvalidOption(name)),
        }
    }
    Ok(Limits {
        max_input_bytes: limit(input, "maxInputBytes")?,
        max_output_bytes: limit(output, "maxOutputBytes")?,
        max_duration_ms: limit(duration, "maxDurationMs")?,
    })
}

fn option_value<T: TryFrom<u32, Error = Error>>(
    value: Option<f64>,
    default: T,
    name: &'static str,
) -> Result<T, Error> {
    match value {
        None => Ok(default),
        Some(value) if value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value) => {
            T::try_from(value as u32)
        }
        Some(_) => Err(Error::InvalidOption(name)),
    }
}
