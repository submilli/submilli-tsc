// result: 0
// Row `missing-value` (INT-010) where the read goes through a form the
// lowering builds: an assignment used as a value or a logical assignment
// (the value held as the result, its store and its result each deciding
// it), a computed or shorthand member of an object literal, a comma, a
// cast, a conditional, a class's members, `super`'s accessor, a tuple or
// an array literal with a spread, and the keys a check reaches (the
// guard audit's programs, before review).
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
class DA {
  m(p?: number): number {
    return p ?? 1;
  }
  n(p: number): number {
    return p;
  }
}
class DB {
  m(p?: number): number {
    return (p ?? 2) * 2;
  }
  n(p: number): number {
    return p * 2;
  }
}
function same<T>(value: T): T {
  return value;
}
function eff(): number {
  return 0;
}
function opt(x?: number): string {
  return x === undefined ? "u" : String(x);
}
class K {
  v: string;
  constructor(x?: number) {
    this.v = x === undefined ? "u" : String(x);
  }
}
class C {
  xs: number[] = [];
  v = 0;
  last = 0;
  constructor(xs: number[]) {
    this.v = xs[5] ?? 2;
  }
  m(xs: number[]): number {
    return xs[5] ?? 1;
  }
  get g(): number {
    return this.xs[5] ?? 3;
  }
  set s(i: number) {
    this.last = this.xs[i] ?? 4;
  }
}
class B {
  _a: number | undefined = 1;
  get a(): number | undefined {
    return this._a;
  }
  set a(v: number | undefined) {
    this._a = v;
  }
}
class D extends B {
  put(xs: number[]): void {
    super.a = xs[5];
  }
}
interface WithOptional {
  a?: number;
}
interface Dict {
  [k: string]: number;
}
function heldAssignment(xs: number[]): number {
  let v = xs[0];
  const w = (v = xs[5]);
  return w ?? 4;
}
function shorthand(xs: number[]): { v?: number } {
  const v = xs[5];
  return { v };
}
function main(): number {
  const xs: number[] = [];
  const c = true;
  const d = false;

  // An assignment used as a value, a logical assignment, into a target
  // TypeScript does not narrow by it (a member of a call's result, an
  // element by a computed key): the store takes the missing value.
  const o: { a?: number; b?: number; c?: number } = { b: 0, c: 1 };
  const w = (same(o).a = xs[5]);
  check(w === undefined && o.a === undefined && "a" in o, "= as a value");
  const p: { a?: number } = {};
  same(p).a ??= xs[5];
  check(p.a === undefined && "a" in p, "??= of a field");
  same(o).b ||= xs[5];
  check(o.b === undefined, "||= of a field");
  same(o).c &&= xs[5];
  check(o.c === undefined, "&&= of a field");
  const ys: (number | undefined)[] = [];
  ys[ys.length + 0] ??= xs[5];
  check(`${ys[0]}${ys.length}` === "undefined1", "??= of an element");
  const zs: (number | undefined)[] = [1];
  zs[zs.length - 1] = xs[5];
  check(zs[0] === undefined, "= of an element");
  // Into a target TypeScript narrows by the store, the store takes it as
  // `undefined` and a later read of the target is checked (row
  // `missing-read-storage`, INT-141); the assignment's value, held by a
  // local used at `T`, throws there.
  check(throwsMissing(() => {
    const t: { a?: number } = {};
    const v = (t.a = xs[5]);
    console.log(v);
  }), "= as a value into a narrowed member");
  const nt: { a?: number } = {};
  nt.a ??= xs[5];
  check(nt.a === undefined, "??= of a narrowed member");
  const ot: { a?: number } = { a: 0 };
  ot.a ||= xs[5];
  check(ot.a === undefined, "||= of a narrowed member");
  const et: (number | undefined)[] = [1];
  et[0] = xs[5];
  check(et[0] === undefined, "= of an element by a literal key");
  check(heldAssignment([1]) === 4 && heldAssignment([1, 2, 3, 4, 5, 6]) === 6, "a held assignment's value");
  check(throwsMissing(() => {
    const t: { a: number } = { a: 1 };
    const n: number = (t.a = xs[5]);
    console.log(n);
  }), "= as a value into a place without undefined");
  check(throwsMissing(() => {
    xs[5];
  }), "a read as a statement");

  // Object literal members.
  const k: string = "a";
  const r: Record<string, number | undefined> = { [k]: xs[5] };
  check(r.a === undefined && "a" in r, "a computed member");
  const s = shorthand(xs);
  check(s.v === undefined && "v" in s, "a shorthand member");
  const i: WithOptional = { a: xs[5] };
  check(i.a === undefined, "an interface's member");
  const ro: readonly (number | undefined)[] = [xs[5]];
  check(ro[0] === undefined && ro.length === 1, "a readonly array's element");
  const tu: [number | undefined] = [xs[5]];
  check(tu[0] === undefined, "a tuple's element");
  const base = [2];
  const spread: (number | undefined)[] = [...base, xs[5]];
  check(`${spread[0]}${spread[1]}` === "2undefined", "an element beside a spread");
  check(opt(c ? xs[5] : 0) === "u" && opt(d ? xs[5] : 0) === "0", "a conditional argument");
  const lit: { a?: number } = { a: c ? xs[5] : 0 };
  check(lit.a === undefined, "a conditional member");

  // Carriers at checks.
  check(((eff(), xs[5]) ?? 7) === 7, "a comma at ??");
  check((eff(), xs[5]) === undefined, "a comma at ===");
  check(opt((eff(), xs[5])) === "u", "a comma into a place");
  check(((xs[5] as number) ?? 1) === 1, "a cast at ??");
  check((xs[5] as number | string | undefined) === undefined, "a cast to a wider type");
  check(((c ? xs[5] : 0) ?? 1) === 1, "a conditional at ??");
  const held = c ? xs[5] : 0;
  check((held ?? 2) === 2, "a conditional held by a local");
  check((c ? (d ? 9 : xs[5]) : 2) === undefined, "a nested conditional at ===");
  const [first] = xs;
  check((first ?? 1) === 1, "a pattern's element at ??");
  const andValue = (a: { x: number } | undefined): number | undefined => a && xs[5];
  check(andValue({ x: 1 }) === undefined, "&& into a place");

  // Locals.
  // A local a closure captures holds no read, and TypeScript narrows it
  // by the store: the store takes it as `undefined` (row
  // `missing-read-storage`, INT-141).
  let n: number | undefined;
  const g = (): number | undefined => n;
  const put = (): void => {
    n = xs[5];
  };
  put();
  check(g() === undefined, "a captured annotated local");
  type M = number | undefined;
  const alias: M = xs[5];
  check(alias === undefined, "an alias's local");
  const sw = xs[5];
  let switched = 0;
  switch (sw) {
    case 1:
      switched = 1;
  }
  check(switched === 0, "a switch on a held local");

  // Keys.
  const dict: Dict = {};
  check((dict[k] ?? 1) === 1, "an interface's index signature");
  const lk: "a" | "zz" = "zz";
  const lo: { a: number; [key: string]: number } = { a: 5 };
  check((lo[lk] ?? 6) === 6 && lo["a"] === 5, "a literal key beside a field");
  const numbered: { [key: number]: string } = {};
  check((numbered[1] ?? "d") === "d", "a numeric key");
  const tup: [number] | Record<string, number> = {};
  check(tup[0] === undefined, "a union with a record");
  const uk: Record<string, number> | Record<string, string> = {};
  check((uk[k] ?? 0) === 0, "a union of records by a key");

  // Classes.
  const cl = new C([]);
  check(cl.m([]) === 1 && cl.v === 2 && cl.g === 3, "a class's members");
  cl.s = 7;
  check(cl.last === 4, "a setter");
  // `super.a`, which TypeScript narrows by the store: the store takes it
  // as `undefined` (row `missing-read-storage`, INT-141).
  const sub = new D();
  sub.put([]);
  check(sub.a === undefined, "super's accessor");
  check(new K(xs[5]).v === "u", "a constructor's argument");
  // A dispatched call's argument, held for its branches (`#argument`).
  const da: DA | DB = new DA();
  const db: DA | DB = new DB();
  check(da.m(xs[5]) === 1 && db.m(xs[5]) === 4, "a dispatched call's argument");
  check(throwsMissing(() => {
    console.log(da.n(xs[5]));
  }), "a dispatched call's argument into a place without undefined");
  return failures;
}
