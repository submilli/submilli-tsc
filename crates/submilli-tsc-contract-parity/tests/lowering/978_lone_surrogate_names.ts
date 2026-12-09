// result: 0
// I-674 (INT-142, D-786): a name holding a lone surrogate names the same
// member on every route: an object literal's key, an object type's and an
// interface's member, a class's field and method, a destructuring pattern
// and its rest, an enum member, a narrowed read and a `delete`; a pair of
// halves is one character.
interface I { "\ud800": number }
class C { "\ud800" = 5; "\udbff"(): number { return 6; } }
enum E { "\ud800" = 3 }
function get(i: I): number { return i["\ud800"]; }
function main(): number {
  let failures = 0;
  const o: { [k: string]: number } = { "\ud800": 1 };
  if (Object.keys(o)[0].charCodeAt(0) !== 55296) failures++;
  const t: { "\ud800": number; "\udc00x": number } = { "\ud800": 1, "\udc00x": 2 };
  if (Object.keys(t)[1].charCodeAt(0) !== 56320 || t["\ud800"] !== 1 || t["\udc00x"] !== 2) failures++;
  const c = new C();
  if (c["\ud800"] !== 5 || c["\udbff"]() !== 6 || Object.keys(c)[0].charCodeAt(0) !== 55296) failures++;
  const r = { "\ud800": 7, b: 2 };
  const { "\ud800": v, ...rest } = r;
  const { b, ...others } = r;
  if (v !== 7 || Object.keys(rest).length !== 1 || Object.keys(others)[0].charCodeAt(0) !== 55296 || b !== 2) failures++;
  const i: I = { "\ud800": 8 };
  if (get(i) !== 8) failures++;
  if (E["\ud800"] !== 3) failures++;
  const p = { "😀": 1, "\ud83dx": 2 };
  const keys = Object.keys(p);
  if (keys[0].length !== 2 || keys[0].charCodeAt(1) !== 56832 || keys[1].charCodeAt(0) !== 55357 || p["\ud83dx"] !== 2) failures++;
  const n: { "\ud800": number | null } = { "\ud800": 4 };
  if (n["\ud800"] !== null) { const m: number = n["\ud800"]; if (m !== 4) failures++; } else failures++;
  const d: { "\ud800"?: number; a: number } = { "\ud800": 4, a: 1 };
  delete d["\ud800"];
  if (Object.keys(d).length !== 1) failures++;
  return failures;
}
