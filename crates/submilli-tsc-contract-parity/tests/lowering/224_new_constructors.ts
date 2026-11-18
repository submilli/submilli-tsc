// result: 0
// `new` of the global scope's constructors (INT-030): through an
// interface's construct signature, or a class's constructor. A generic
// construct signature (`new Map<K, V>()`) is INT-036's.
function main(): number {
  const u = new Uint8Array(3);
  if (u.length !== 3) return 1;
  const fromArray = new Uint8Array([1, 2, 300]);
  if (fromArray.length !== 3) return 2;
  const enc = new TextEncoder();
  const bytes = enc.encode("hi");
  if (bytes.length !== 2) return 3;
  const dec = new TextDecoder();
  if (dec.decode(bytes) !== "hi") return 4;
  const re = new RegExp("a+", "g");
  if (!re.test("caab")) return 5;
  // A class's constructor (its instance's members are INT-024's).
  const e = new Error("boom");
  const t = new TypeError("bad");
  return 0;
}
