/* tslint:disable */
/* eslint-disable */

/**
 * 将 .silk 解码并编码为 .mp3（浏览器 WASM 入口）
 */
export function silk_to_mp3(silk_bytes: Uint8Array | number[], sample_rate: number, bitrate_kbps: number): Uint8Array;

/**
 * 将 .silk 解码并封装为 .wav（浏览器 WASM 入口）
 */
export function silk_to_wav(silk_bytes: Uint8Array | number[], sample_rate: number): Uint8Array;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly silk_to_mp3: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly silk_to_wav: (a: number, b: number, c: number) => [number, number, number, number];
    readonly silk_wasm_free: (a: number) => void;
    readonly silk_wasm_malloc: (a: number, b: number) => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
