// result: [object TextEncoder]|[object TextDecoder]|/\/y\//|a\/b|2|012
// The tag of a built-in's object (SUB-2427), the source of a `RegExp` made
// of a string (SUB-2428), `in` on a function (SUB-2435) and the own keys of
// a `Uint8Array` (SUB-2458), fixed by the engine 0.6.7 (INT-160).
interface H { (key: string): number | undefined }
function load(key: string): number | undefined { return key.length; }
function inFunction(): number { const g: H = load; const u: H | { z: number } = g; return "z" in u ? 1 : 2; }
function keys(): string { let out = ""; const u = new Uint8Array(2); for (const k in u) out += k; return `${out}${Object.keys(u).length}`; }
function main(): string {
  return [
    String(new TextEncoder()), String(new TextDecoder()), String(new RegExp("/y/")), new RegExp("a/b").source,
    inFunction(), keys(),
  ].join("|");
}
