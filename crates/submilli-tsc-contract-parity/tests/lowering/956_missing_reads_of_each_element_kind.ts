// result: 0
// Row `missing-value` (INT-010) for each kind of value read by index: an
// array, a tuple at a key past its elements, a string, a `Uint8Array`, a
// `Record` and a match group, each at a check, into a place whose type
// names `undefined`, held by a local, and as a plain read, which throws
// `MissingValueError` where nothing is found; and present.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function throwsMissing(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof Error && e.name === "MissingValueError";
  }
  return false;
}
function orUndefined(x: number | string | undefined): string {
  return x === undefined ? "u" : String(x);
}
function main(): number {
  const xs: number[] = [7];
  const t: [number, number] = [1, 2];
  // (PRF-021, D-935) generic-limits: the tuple is read by a key that is no
  // numeric literal through its value held at a readonly array (O-34
  // rejects such a key of a tuple); by a literal, still the tuple.
  const tv: readonly number[] = t;
  const s = "ab";
  const bytes = new Uint8Array(2);
  bytes[0] = 9;
  const r: Record<string, number> = { a: 1 };
  const m = /(a)(x)?/.exec("ab");
  let i = 5;
  let k = "zz";

  // Checks.
  check((xs[i] ?? -1) === -1 && (xs[0] ?? -1) === 7, "array ??");
  check((tv[i] ?? -1) === -1 && (t[1] ?? -1) === 2, "tuple ??");
  check((s[i] ?? "-") === "-" && (s[1] ?? "-") === "b", "string ??");
  check((bytes[i] ?? -1) === -1 && (bytes[0] ?? -1) === 9, "bytes ??");
  check((r[k] ?? -1) === -1 && (r.a ?? -1) === 1, "record ??");
  check(m !== null && (m[2] ?? "-") === "-" && (m[1] ?? "-") === "a", "group ??");
  check(xs[i] === undefined && tv[i] === undefined && s[i] === undefined, "=== undefined");
  check(bytes[i] === undefined && r[k] === undefined, "=== undefined, bytes and record");
  check(!xs[i] && typeof bytes[i] === "undefined", "! and typeof");

  // Places whose type names `undefined`.
  check(orUndefined(xs[i]) === "u" && orUndefined(xs[0]) === "7", "array argument");
  check(orUndefined(tv[i]) === "u" && orUndefined(t[0]) === "1", "tuple argument");
  check(orUndefined(s[i]) === "u" && orUndefined(s[0]) === "a", "string argument");
  check(orUndefined(bytes[i]) === "u" && orUndefined(bytes[0]) === "9", "bytes argument");
  check(orUndefined(r[k]) === "u" && orUndefined(r.a) === "1", "record argument");

  // Locals that hold the read.
  const hx = xs[i];
  const ht = tv[i];
  const hs = s[i];
  const hb = bytes[i];
  const hr = r[k];
  check(hx === undefined && ht === undefined && hs === undefined, "held, checked");
  check(hb === undefined && hr === undefined, "held, checked, bytes and record");
  check(throwsMissing(() => { const v = xs[i]; console.log(v + 1); }), "held array, used");
  check(throwsMissing(() => { const v = bytes[i]; console.log(v + 1); }), "held bytes, used");

  // Plain reads.
  check(throwsMissing(() => { console.log(xs[i] + 1); }), "array read");
  check(throwsMissing(() => { console.log(tv[i] + 1); }), "tuple read");
  check(throwsMissing(() => { console.log(s[i].length); }), "string read");
  check(throwsMissing(() => { console.log(bytes[i] + 1); }), "bytes read");
  check(throwsMissing(() => { console.log(r[k] + 1); }), "record read");
  check(xs[0] + t[1] + bytes[0] + r.a === 19 && s[1] === "b", "present reads");
  i = 0;
  k = "a";
  check(xs[i] === 7 && tv[i] === 1 && s[i] === "a" && bytes[i] === 9 && r[k] === 1, "present by variable");
  return failures;
}
