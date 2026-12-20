import type { Buffer } from 'node:buffer'
import type { EncodeOptions, DecodeOptions } from './native.cjs'

export type { EncodeOptions, DecodeOptions }
export interface AsyncEncodeOptions extends EncodeOptions { signal?: AbortSignal }
export interface AsyncDecodeOptions extends DecodeOptions { signal?: AbortSignal }
export type SyncEncodeOptions = EncodeOptions & { signal?: never }
export type SyncDecodeOptions = DecodeOptions & { signal?: never }

export type SilkrErrorCode =
    | 'INVALID_INPUT' | 'INVALID_OPTION' | 'EMPTY_PCM' | 'INCOMPLETE_SAMPLE' | 'PCM_TOO_SHORT'
    | 'INVALID_HEADER' | 'EMPTY_STREAM' | 'MISSING_TRAILER' | 'TRAILING_DATA' | 'TRUNCATED_LENGTH'
    | 'PACKET_TOO_LARGE' | 'TRUNCATED_PACKET' | 'CORRUPT_PACKET' | 'MISSING_PACKET'
    | 'DURATION_OVERFLOW' | 'CODEC_ERROR' | 'LIMIT_EXCEEDED' | 'ALLOCATION_FAILED' | 'ABORTED'
    | 'INVALID_WAV' | 'UNSUPPORTED_WAV' | 'INVALID_STATE'

export interface SilkrError extends Error { readonly code: SilkrErrorCode }
export function isSilkrError(error: unknown): error is SilkrError

/** Snapshot the input before scheduling encoding on a worker. */
export function encode(pcm: Uint8Array, options?: AsyncEncodeOptions): Promise<Buffer>
export function encodeSync(pcm: Uint8Array, options?: SyncEncodeOptions): Buffer
/** Snapshot the input before scheduling decoding on a worker. */
export function decode(silk: Uint8Array, options?: AsyncDecodeOptions): Promise<Buffer>
export function decodeSync(silk: Uint8Array, options?: SyncDecodeOptions): Buffer
export function getDuration(silk: Uint8Array): number

export type { AudioInfo } from './native.cjs'
export function inspect(silk: Uint8Array): import('./native.cjs').AudioInfo

export type SampleRate = NonNullable<EncodeOptions['sampleRate']>
/** The returned PCM view shares the input storage. */
export function wavToPcm(wav: Uint8Array): { sampleRate: SampleRate, pcm: Buffer }
export function pcmToWav(pcm: Uint8Array, sampleRate: SampleRate): Buffer

export interface StreamEncodeOptions extends SyncEncodeOptions { framesPerPacket?: 1 | 2 | 3 | 4 | 5 }

declare class PacketStream {
    /** Consume the iterator completely before reusing the chunk or stream. */
    write(chunk: Uint8Array): Generator<Buffer, void, unknown>
    /** Emit complete buffered frames without adding padding. */
    flush(): Buffer
    /** Finalize and close. Partial final PCM frames are zero-padded. */
    finish(): Buffer
    reset(): void
    close(): void
}
export class SilkEncoder extends PacketStream {
    constructor(options?: StreamEncodeOptions)
}
export class SilkDecoder extends PacketStream {
    constructor(options?: SyncDecodeOptions)
}

export type ByteSource = Iterable<Uint8Array> | AsyncIterable<Uint8Array>
export function encodeStream(source: ByteSource, options?: StreamEncodeOptions): AsyncGenerator<Buffer, void>
export function decodeStream(source: ByteSource, options?: SyncDecodeOptions): AsyncGenerator<Buffer, void>
