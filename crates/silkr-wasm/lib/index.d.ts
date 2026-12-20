export type WasmSampleRate = 8000 | 12000 | 16000 | 24000 | 32000 | 44100 | 48000
export type WasmInternalSampleRate = 8000 | 12000 | 16000 | 24000
export type WasmComplexity = 0 | 1 | 2

export interface WasmLimits {
    readonly maxInputBytes?: number
    readonly maxOutputBytes?: number
    readonly maxDurationMs?: number
}

export interface WasmEncodeOptions extends WasmLimits {
    readonly sampleRate?: WasmSampleRate
    readonly bitRate?: number
    readonly maxInternalSampleRate?: WasmInternalSampleRate
    readonly complexity?: WasmComplexity
    readonly packetLossPercentage?: number
    readonly useDtx?: boolean
    readonly useInBandFec?: boolean
    readonly tencentHeader?: boolean
}

export interface WasmDecodeOptions extends WasmLimits {
    readonly sampleRate?: WasmSampleRate
    readonly lossConcealment?: boolean
}

export interface WasmDurationOptions {
    readonly maxInputBytes?: number
}

export interface SilkrWasm {
    encode(pcm: Uint8Array, options?: WasmEncodeOptions): Uint8Array
    decode(silk: Uint8Array, options?: WasmDecodeOptions): Uint8Array
    getDuration(silk: Uint8Array, options?: WasmDurationOptions): number
}

export type WasmSource = BufferSource | WebAssembly.Module

export function createSilkr(bytes: WasmSource): Promise<SilkrWasm>
