// result: 0
// Where the value of a chain whose `?.` tests a read that may find no value
// goes to no check and no place whose type names `undefined` (row
// `missing-value`, INT-140, D-775), the chain is itself a missing read: it
// throws `MissingValueError`, which names the read, where the read finds
// none, as upstream's chain does (JavaScript would give `undefined`): a
// value of `number`, an operand, a template, a local a closure captures
// (which holds no read), a use of a local that holds it. A chain of a type
// parameter's type stays the plain access, which throws at its read. An
// asserted chain's `!` throws `TypeError`. A conditional base whose
// branches may each miss is named whole; a chain that is a `??`'s right
// operand is a check where the `??` is one (`a ?? b?.x ?? 8`). A class
// field's initializer, a property TypeScript does not narrow by the store,
// one it narrows (row `missing-read-storage`) and a logical assignment are
// places.
let failures = 0;
function check(ok: boolean, what: string): void {
  if (!ok) {
    console.log(what);
    failures++;
  }
}
function missing(f: () => void): string {
  try {
    f();
  } catch (e) {
    if (e instanceof Error && e.name === "MissingValueError") {
      return e.message;
    }
    return "other";
  }
  return "none";
}
function throwsType(f: () => void): boolean {
  try {
    f();
  } catch (e) {
    return e instanceof TypeError;
  }
  return false;
}
interface P {
  x: number;
  f(n: number): number;
}
const xs: P[] = [{ x: 1, f: (n: number) => n }];
const hs: { h: string }[] = [{ h: "a" }];
class C {
  v: number | undefined = xs[3]?.x;
}
function optional(n?: number): number {
  return n === undefined ? 1 : 0;
}
function coalesced(a: number | undefined): number | undefined {
  return a ?? xs[3]?.x;
}
function generic<T>(vs: { v: T }[]): T | undefined {
  return vs[3]?.v;
}
function main(): number {
  let i = 3;
  const r: Record<string, P> = {};
  check(missing(() => { const n: number = xs[i]?.x; console.log(n); }) === "`xs[i]` on line 63 found no value", "a number");
  check(missing(() => { console.log(r.k?.x + 1); }) === "`r.k` on line 64 found no value", "an operand");
  check(missing(() => { console.log(`${xs[i]?.x}`); }) !== "none", "a template");
  check(missing(() => { const h = xs[i]?.x; const read = (): number => h; console.log(read()); }) !== "none", "a captured local");
  check(missing(() => { const h = xs[i]?.x; console.log(h + 1); }) === "`h` is missing: `xs[i]` on line 67 found no value", "a held local's use");
  check(missing(() => { const v = xs[i]; const n: number = v?.x; console.log(n); }) === "`xs[i]` on line 68 found no value", "a held local's chain");
  const os: { v?: number }[] = [{}];
  const vs: { v?: number }[] = [{ v: 1 }];
  vs[0].v = xs[i]?.x;
  check(vs[0].v === undefined, "a member TypeScript narrows");
  check(missing(() => { console.log(generic([{ v: 1 }])); }) !== "none", "a type parameter's chain");
  check(throwsType(() => { console.log((xs[i]?.f!)(1)); }), "an asserted chain");
  check(throwsType(() => { console.log((hs[i]?.h.at!)?.(0)?.length); }), "an asserted member's chain");
  let c = false;
  check(missing(() => { console.log((c ? xs[0] : xs[i])?.x + 1); }).startsWith("`c ? xs[0] : xs[i]` on line"), "a conditional base names itself");
  check(missing(() => { const n: number = xs[i]?.x ?? xs[i + 1]?.x; console.log(n); }).startsWith("`xs[i + 1]` on line"), "a `??`'s right operand at `number`");
  check((xs[i]?.x ?? xs[i + 1]?.x ?? 8) === 8 && (xs[0]?.x ?? xs[i]?.x ?? 8) === 1, "a `??`'s right operand under a `??`");
  const ns: number[][] = [[], [5]];
  check(missing(() => { const d = ns[1]?.[2]; console.log(d + 1); }).startsWith("`d` is missing: `ns[1]?.[2]` on line"), "a chain's later step names the chain");
  const none: number | undefined = undefined;
  const o: { v?: number } = { v: none ?? xs[i]?.x };
  check(optional(none ?? xs[i]?.x) === 1 && coalesced(none) === undefined && o.v === undefined && coalesced(2) === 2, "a `??`'s right operand into places");
  check((hs[0]?.h.at!)?.(0)?.length === 1, "an asserted member's chain, present");
  let j = 0;
  os[j + 0].v = xs[i]?.x;
  check(os[0].v === undefined, "a member TypeScript does not narrow");
  check(new C().v === undefined, "a field's initializer");
  let w: number | undefined = undefined;
  w ??= xs[i]?.x;
  check(w === undefined, "a logical assignment");
  check(xs[0]?.x === 1 && (xs[0]?.f!)(4) === 4 && new C().v === undefined, "present");
  return failures;
}
