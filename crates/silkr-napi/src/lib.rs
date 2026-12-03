//! Node.js native bindings for Silkr.

#![deny(unsafe_code)]

mod options;

use napi::{
    Env, Error, JsError, Result, Task,
    bindgen_prelude::{ArrayBuffer, AsyncTask, Buffer},
};
use napi_derive::napi;
pub use options::{DecodeOptions, EncodeOptions};

type CodecResult<T> = core::result::Result<T, silkr_core::Error>;

enum Operation {
    Encode(silkr_core::EncodeOptions),
    Decode(silkr_core::DecodeOptions),
}

impl Operation {
    fn run(&self, bytes: &[u8]) -> CodecResult<Vec<u8>> {
        match self {
            Self::Encode(options) => {
                // Node requires one full frame before allowing a padded tail.
                if !bytes.is_empty()
                    && bytes.len().is_multiple_of(2)
                    && bytes.len() < options.sample_rate.samples_per_frame() * 2
                {
                    return Err(silkr_core::Error::PcmTooShort);
                }
                silkr_core::encode_silk(bytes, *options).map_err(|error| match error {
                    silkr_core::Error::Codec { status, .. } => silkr_core::Error::Codec {
                        operation: "encoding",
                        status,
                    },
                    error => error,
                })
            }
            Self::Decode(options) => silkr_core::decode_silk(bytes, *options),
        }
    }
}

pub struct CodecTask {
    operation: Operation,
    input: Vec<u8>,
}

impl CodecTask {
    fn from_input(operation: Operation, input: &[u8]) -> AsyncTask<Self> {
        // JavaScript can mutate or detach its input after this call returns.
        AsyncTask::new(Self {
            operation,
            input: input.to_vec(),
        })
    }
}

impl Task for CodecTask {
    type Output = CodecResult<Vec<u8>>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        Ok(self.operation.run(&self.input))
    }

    fn resolve(&mut self, env: Env, output: Self::Output) -> Result<Self::JsValue> {
        codec_result(env, output).map(Buffer::from)
    }
}

/// Encodes signed 16-bit little-endian mono PCM on a libuv worker.
#[napi(
    ts_args_type = "pcm: Uint8Array, options?: EncodeOptions",
    ts_return_type = "Promise<Buffer>"
)]
pub fn encode(
    env: Env,
    options: Option<EncodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<AsyncTask<CodecTask>> {
    let options = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    Ok(CodecTask::from_input(Operation::Encode(options), input))
}

/// Encodes signed 16-bit little-endian mono PCM on the calling thread.
#[napi(ts_args_type = "pcm: Uint8Array, options?: EncodeOptions")]
pub fn encode_sync(
    env: Env,
    options: Option<EncodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<Buffer> {
    let options = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, Operation::Encode(options).run(input)).map(Buffer::from)
}

/// Decodes SILK into signed 16-bit little-endian mono PCM on a libuv worker.
#[napi(
    ts_args_type = "silk: Uint8Array, options?: DecodeOptions",
    ts_return_type = "Promise<Buffer>"
)]
pub fn decode(
    env: Env,
    options: Option<DecodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<AsyncTask<CodecTask>> {
    let options = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    Ok(CodecTask::from_input(Operation::Decode(options), input))
}

/// Decodes SILK into signed 16-bit little-endian mono PCM on the calling thread.
#[napi(ts_args_type = "silk: Uint8Array, options?: DecodeOptions")]
pub fn decode_sync(
    env: Env,
    options: Option<DecodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<Buffer> {
    let options = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, Operation::Decode(options).run(input)).map(Buffer::from)
}

/// Returns the duration of a SILK v3 file in milliseconds.
#[napi(ts_args_type = "silk: Uint8Array")]
pub fn get_duration(env: Env, offset: f64, length: f64, input: ArrayBuffer<'_>) -> Result<f64> {
    let input = input_view(env, &input, offset, length)?;
    let duration = silkr_core::get_duration(input, |packet| {
        Ok(silkr_core::inspect_packet(packet)?.frames().len())
    });
    codec_result(env, duration).map(|duration| duration as f64)
}

fn input_view(env: Env, input: &[u8], offset: f64, length: f64) -> Result<&[u8]> {
    if offset.fract() == 0.0
        && length.fract() == 0.0
        && (0.0..=input.len() as f64).contains(&offset)
        && (0.0..=input.len() as f64).contains(&length)
        && let Some(bytes) = input
            .get(offset as usize..)
            .and_then(|bytes| bytes.get(..length as usize))
    {
        return Ok(bytes);
    }
    Err(js_error(env, "INVALID_INPUT", "Invalid byte view"))
}

fn codec_result<T>(env: Env, result: CodecResult<T>) -> Result<T> {
    result.map_err(|error| js_error(env, error.code(), error))
}

fn js_error(env: Env, code: &'static str, message: impl ToString) -> Error {
    JsError::from(Error::new(code, message))
        .into_unknown(env)
        .into()
}
