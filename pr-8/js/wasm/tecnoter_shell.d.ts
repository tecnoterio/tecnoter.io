/* tslint:disable */
/* eslint-disable */

/**
 * The kernel, as the browser holds it. The state lives in Rust; JavaScript sends
 * a line and gets back the lines to show, and copies the state out only to keep
 * its mirror current.
 *
 * The state is shared with the fetch that loads the site's content, which runs
 * after the call that started it has returned.
 */
export class Kernel {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Resolve a Tab press.
     */
    complete(input: string, tab_count: number): any;
    /**
     * Fetch the site's `index.json` from `url` and load it. The promise resolves
     * once the content is in the kernel, and rejects with the reason it is not.
     */
    load_content(url: string): Promise<any>;
    constructor();
    /**
     * Set the fields named in the object, and leave the rest alone.
     */
    patch(fields: any): void;
    /**
     * Run one line. Returns `{ lines, state, handled }`.
     */
    process_input(input: string): any;
    /**
     * The whole state, for the browser's mirror. Asked for after content loads.
     */
    state(): any;
    /**
     * The inline completion shown next to the cursor while typing.
     */
    suggest(input: string): string;
}

/**
 * Content characters the terminal draws as a different glyph, as
 * "from\tto" pairs. A canvas has no access to the browser's emoji font, so a
 * telephone and a briefcase become icons rather than disappearing.
 */
export function glyph_substitutions(): string[];

export function screen_cells(): Float32Array;

export function screen_cursor(): Uint32Array;

export function screen_new(cols: number, rows: number): void;

export function screen_resize(cols: number, rows: number): void;

export function screen_size(): Uint32Array;

export function screen_text(): string;

export function screen_write(text: string): void;

/**
 * Runs when the module is instantiated. Installing is idempotent, and the
 * exports install it again: a test harness does not always run this function,
 * and the kernel must never fall back to the inert host by accident.
 */
export function start(): void;

/**
 * The characters the terminal can display, so the renderer's glyph atlas and
 * the shipped font are both built from the shell's own list rather than
 * hand-written ones that drift.
 */
export function terminal_charset(): string[];

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_kernel_free: (a: number, b: number) => void;
    readonly glyph_substitutions: () => [number, number];
    readonly kernel_complete: (a: number, b: number, c: number, d: number) => any;
    readonly kernel_load_content: (a: number, b: number, c: number) => any;
    readonly kernel_new: () => number;
    readonly kernel_patch: (a: number, b: any) => [number, number];
    readonly kernel_process_input: (a: number, b: number, c: number) => any;
    readonly kernel_state: (a: number) => any;
    readonly kernel_suggest: (a: number, b: number, c: number) => [number, number];
    readonly screen_cells: () => [number, number];
    readonly screen_cursor: () => [number, number];
    readonly screen_new: (a: number, b: number) => void;
    readonly screen_resize: (a: number, b: number) => void;
    readonly screen_size: () => [number, number];
    readonly screen_text: () => [number, number];
    readonly screen_write: (a: number, b: number) => void;
    readonly start: () => void;
    readonly terminal_charset: () => [number, number];
    readonly wasm_bindgen_4cf2bb1f627b157b___convert__closures_____invoke___js_sys_96370aa16e7fdd91___Function_fn_wasm_bindgen_4cf2bb1f627b157b___JsValue_____wasm_bindgen_4cf2bb1f627b157b___sys__Undefined___js_sys_96370aa16e7fdd91___Function_fn_wasm_bindgen_4cf2bb1f627b157b___JsValue_____wasm_bindgen_4cf2bb1f627b157b___sys__Undefined_______true_: (a: number, b: number, c: any, d: any) => void;
    readonly wasm_bindgen_4cf2bb1f627b157b___convert__closures_____invoke___wasm_bindgen_4cf2bb1f627b157b___JsValue__core_37adf5fa73ae8b92___result__Result_____wasm_bindgen_4cf2bb1f627b157b___JsError___true_: (a: number, b: number, c: any) => [number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_destroy_closure: (a: number, b: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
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
