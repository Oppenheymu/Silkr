//! Node.js native bindings for Silkr.

#![deny(unsafe_code)]

mod cancellation;
mod info;
mod options;
mod stream;

pub use cancellation::Cancellation;
use cancellation::TaskState;
pub use info::{AudioInfo, inspect};
use napi::{
    Env, Error, JsError, Result, Task,
    bindgen_prelude::{ArrayBuffer, AsyncTask, Buffer},
};
use napi_derive::napi;
pub use options::{DecodeOptions, EncodeOptions};
use silkr_core::Limits;
use std::sync::Arc;
pub use stream::{PacketDecoder, PacketEncoder, count_frames};

type CodecResult<T> = core::result::Result<T, silkr_core::Error>;

enum Operation {
    Encode(silkr_core::EncodeOptions, Limits),
    Decode(silkr_core::DecodeOptions, Limits),
}

impl Operation {
    fn check_input(&self, bytes: usize) -> CodecResult<()> {
        match self {
            Self::Encode(_, limits) | Self::Decode(_, limits) => limits.check_input(bytes),
        }
    }

    fn run(&self, bytes: &[u8], cancelled: impl Fn() -> bool) -> CodecResult<Vec<u8>> {
        match self {
            Self::Encode(options, limits) => {
                // Node requires one full frame before allowing a padded tail.
                limits.check_input(bytes.len())?;
                if !bytes.is_empty()
                    && bytes.len().is_multiple_of(2)
                    && bytes.len() < options.sample_rate.samples_per_frame() * 2
                {
                    return Err(silkr_core::Error::PcmTooShort);
                }
                silkr_core::encode_silk_controlled(bytes, *options, *limits, cancelled).map_err(
                    |error| match error {
                        silkr_core::Error::Codec { status, .. } => silkr_core::Error::Codec {
                            operation: "encoding",
                            status,
                        },
                        error => error,
                    },
                )
            }
            Self::Decode(options, limits) => {
                silkr_core::decode_silk_controlled(bytes, *options, *limits, cancelled)
            }
        }
    }
}

pub struct CodecTask {
    operation: Operation,
    state: Arc<TaskState>,
}

impl CodecTask {
    fn from_input(
        operation: Operation,
        input: &[u8],
        cancellation: Option<&Cancellation>,
    ) -> CodecResult<AsyncTask<Self>> {
        operation.check_input(input.len())?;
        let state = TaskState::snapshot(input, cancellation)?;
        Ok(AsyncTask::new(Self { operation, state }))
    }
}

impl Task for CodecTask {
    type Output = CodecResult<Vec<u8>>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        Ok(self
            .state
            .take_input()
            .and_then(|input| self.operation.run(&input, || self.state.cancelled())))
    }

    fn resolve(&mut self, env: Env, output: Self::Output) -> Result<Self::JsValue> {
        // Cancellation can race with the final packet or with event loop delivery.
        if self.state.cancelled() {
            return codec_result(env, Err(silkr_core::Error::Aborted));
        }
        codec_result(env, output).map(Buffer::from)
    }
}

/// Encodes signed 16-bit little-endian mono PCM on a libuv worker.
#[napi(ts_return_type = "Promise<Buffer>")]
pub fn encode(
    env: Env,
    options: Option<EncodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
    cancellation: Option<&Cancellation>,
) -> Result<AsyncTask<CodecTask>> {
    let operation = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, CodecTask::from_input(operation, input, cancellation))
}

/// Encodes signed 16-bit little-endian mono PCM on the calling thread.
#[napi]
pub fn encode_sync(
    env: Env,
    options: Option<EncodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<Buffer> {
    let operation = codec_result(env, Operation::try_from(options.unwrap_or_default()))?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, operation.run(input, || false)).map(Buffer::from)
}

/// Decodes SILK into signed 16-bit little-endian mono PCM on a libuv worker.
#[napi(ts_return_type = "Promise<Buffer>")]
pub fn decode(
    env: Env,
    options: Option<DecodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
    cancellation: Option<&Cancellation>,
) -> Result<AsyncTask<CodecTask>> {
    let operation = codec_result(env, options.unwrap_or_default().try_into())?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, CodecTask::from_input(operation, input, cancellation))
}

/// Decodes SILK into signed 16-bit little-endian mono PCM on the calling thread.
#[napi]
pub fn decode_sync(
    env: Env,
    options: Option<DecodeOptions>,
    offset: f64,
    length: f64,
    input: ArrayBuffer<'_>,
) -> Result<Buffer> {
    let operation = codec_result(env, Operation::try_from(options.unwrap_or_default()))?;
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, operation.run(input, || false)).map(Buffer::from)
}

/// Returns the duration of a SILK v3 file in milliseconds.
#[napi]
pub fn get_duration(env: Env, offset: f64, length: f64, input: ArrayBuffer<'_>) -> Result<f64> {
    let input = input_view(env, &input, offset, length)?;
    codec_result(env, silkr_core::duration_ms(input)).map(|duration| duration as f64)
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
