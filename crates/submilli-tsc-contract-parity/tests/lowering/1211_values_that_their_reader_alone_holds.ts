// result: 0
// Values that nothing but their reader holds, seen at a wider type and written
// there (rows `array-invariance` and `writable-member-invariance`, O-20 and O-21;
// D-1234, I-878): each function makes one and gives what it holds after.
let failed = 0;
function check(value: string, expected: string, name: string): void {
  if (value !== expected) {
    failed += 1;
    console.log(`${name}: ${value}`);
  }
}
// A value read once is held where it is read.
function onceLit(): string {
  type V = { v: string | null };
  function f(): V { const r = { v: "a" }; return r; }
  function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
  return main();
}
function onceMap(): string {
  type V = { v: string | null };
  function f(bs: boolean[]): V[] { const r = bs.map((b) => ({ v: "a" })); return r; }
  function main(): string { const x = f([true]); x[0]!.v = null; return JSON.stringify(x); }
  return main();
}
function onceInferred(): string {
  type V = { v: string | null };
  function f(bs: boolean[]) { const r = bs.map((b) => ({ v: "a" })); return r; }
  const y: V[] = f([true]);
  function main(): string { y[0]!.v = null; return JSON.stringify(y); }
  return main();
}
function onceLoop(): string {
  type V = { v: string | null };
  function main(): string { const r = { v: "a" }; const out: V[] = []; for (let i = 0; i < 2; i++) { const x: V = r; x.v = null; out.push(x); } return JSON.stringify(out); }
  return main();
}
function onceShorthand(): string {
  type V = { v: string | null };
  function f(): { r: V } { const r = { v: "a" }; return { r }; }
  function main(): string { const x = f(); x.r.v = null; return JSON.stringify(x); }
  return main();
}
function onceChain(): string {
  type V = { v: string | null };
  function f(): V { const r = { v: "a" }; const s = r; return s; }
  function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
  return main();
}
function onceLet(): string {
  type V = { v: string | null };
  function f(): V { let r = { v: "a" }; return r; }
  function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
  return main();
}
function onceMemberName(): string {
  type V = { v: string | null; r: number };
  function f(): V { const r = { v: "a", r: 1 }; return r; }
  function main(): string { const x = f(); return JSON.stringify(x.r); }
  return main();
}
function onceScriptConst(): string {
  type V = { v: string | null };
  const r = { v: "a" }; const x: V = r;
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function onceTypedPlace(): string {
  type V = { v: string | null };
  function f(): { r: V; r2: V } { const r = { v: "a" }; const r2 = [{ v: "b" }]; return { r, r2: r2[0]! }; }
  function main(): string { const x = f(); x.r.v = null; x.r2.v = null; return JSON.stringify(x); }
  return main();
}
function onceTypeof(): string {
  type V = { v: string | null };
  function f(): V { const r = { v: "a" }; return r satisfies { v: string }; }
  function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
  return main();
}
function onceArg(): string {
  type V = { v: string | null };
  function use(v: V): void { v.v = null; }
  function main(): string { const r = { v: "a" }; use(r); return "x"; }
  return main();
}
function oncePush(): string {
  type V = { v: string | null };
  function main(): string { const out: V[] = []; const r = { v: "a" }; out.push(r); out[0]!.v = null; return JSON.stringify(out); }
  return main();
}
function onceSpread(): string {
  type V = { v: string | null };
  function main(): string { const r = [{ v: "a" }]; const out: V[] = [...r, { v: "b" }]; out[0]!.v = null; return JSON.stringify(out); }
  return main();
}
function onceSpreadObj(): string {
  type V = { v: string | null };
  function main(): string { const r = { o: { v: "a" } }; const out: { o: V; n: number } = { ...r, n: 1 }; out.o.v = null; return String(out.o.v) + out.n; }
  return main();
}
type VOnceField = { v: string | null };
class COnceField { p: VOnceField; constructor() { const r = { v: "a" }; this.p = r; } }
function onceField(): string {
  function main(): string { const c = new COnceField(); c.p.v = null; return JSON.stringify(c.p); }
  return main();
}
function partOfConst(): string {
  type V = { v: string | null }; function f(): V { const r = { o: { v: "a" } }; return r.o; }
  function main(): string { const x = f(); x.v = null; return JSON.stringify(x); }
  return main();
}
// A part read of a made value is held where it is read.
function partMember(): string {
  type V = { v: string | null }; function mk() { return { o: { v: "a" } }; }
  const x: V = mk().o;
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function partElem(): string {
  type V = { v: string | null }; const ks = ["a"];
  const x: V = ks.map((k) => ({ v: k }))[0]!;
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function partElemCoal(): string {
  type V = { v: string | null }; const ks = ["a"];
  const x: V = ks.map((k) => ({ v: k }))[0] ?? { v: "none" };
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function partElemUndef(): string {
  type V = { v: string | null }; const ks = ["a"];
  const x: V | undefined = ks.map((k) => ({ v: k }))[3];
  function main(): string { return JSON.stringify(x === undefined); }
  return main();
}
function partTuple(): string {
  type V = { v: string | null }; function mk(): [{ v: string }, number] { return [{ v: "a" }, 1]; }
  const x: V = mk()[0];
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function partOptional(): string {
  type V = { v: string | null }; function mk(b: boolean) { return b ? { o: { v: "a" } } : null; }
  const x: V | undefined = mk(true)?.o;
  function main(): string { return JSON.stringify(x); }
  return main();
}
// A function of a written return type makes what it writes.
function written(): string {
  type V = { v: string | null }; function mk(): { v: string } { return { v: "a" }; }
  const x: V = mk();
  function main(): string { x.v = null; return JSON.stringify(mk()); }
  return main();
}
function writtenGeneric(): string {
  type V<T> = { v: T | null }; function mk<T>(t: T): { v: T } { return { v: t }; }
  const x: V<string> = mk("a");
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
class AWrittenMethod { m(): { v: string } { return { v: "a" }; } }
function writtenMethod(): string {
  type V = { v: string | null };
  const x: V = new AWrittenMethod().m();
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function second(): string {
  type V = { v: string | null }; const mk = () => ({ v: "a" }); const mk1 = mk; const mk2 = mk1;
  const x: V = mk2();
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
// A function that gives back its argument is followed to it.
function idId(): string {
  type V = { v: string | null }; function id<T>(t: T): T { return t; }
  const h: () => V = id(id(() => ({ v: "a" })));
  function main(): string { h().v = null; return JSON.stringify(h()); }
  return main();
}
function idConst(): string {
  type V = { v: string | null }; function id<T>(t: T): T { const u = t; return u; }
  const h: () => V = id(() => ({ v: "a" }));
  function main(): string { h().v = null; return JSON.stringify(h()); }
  return main();
}
function idDefault(): string {
  type V = { v: string | null }; function later<T>(t: T, n = 1): T { n; return t; }
  const h: () => V = later(() => ({ v: "a" }));
  function main(): string { h().v = null; return JSON.stringify(h()); }
  return main();
}
function idObj(): string {
  type V = { v: string | null }; function id<T>(t: T): T { return t; }
  const x: V = id({ v: "a" });
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
function twoObj(): string {
  type V = { v: string | null }; const cnt = [1].length; function two<T>(t: T, u: T): T { return cnt > 1 ? t : u; }
  const x: V = two({ v: "a" }, { v: "b" });
  function main(): string { x.v = null; return JSON.stringify(x); }
  return main();
}
// A spread of a made value gives its members.
function spreadLit(): string {
  type V = { v: string | null }; const x: { o: V } = { ...{ o: { v: "a" } } };
  function main(): string { x.o.v = null; return JSON.stringify(x); }
  return main();
}
function spreadCall(): string {
  type V = { v: string | null }; const mk = () => ({ o: { v: "a" }, n: 1 }); const x: { o: V; n: number } = { ...mk(), n: 2 };
  function main(): string { x.o.v = null; return String(x.o.v) + x.n; }
  return main();
}
// A literal whose members are all known, at a type of more optional ones.
function listedConst(): string {
  function f(): { a?: string; b?: string } { const s = { a: "x" }; const w: { a?: string; b?: string } = s; return w; }
  function main(): string { return JSON.stringify(f()); }
  return main();
}
function listedWritten(): string {
  function mk(): { a: string } { return { a: "q" }; } const w: { a?: string; b?: string } = mk();
  function main(): string { return JSON.stringify(w); }
  return main();
}
function listedSpread(): string {
  function f(): { a?: string; b?: string; c: number } { const s = { a: "x" }; const t = { ...s, c: 1 }; return t; }
  function main(): string { return JSON.stringify(f()); }
  return main();
}
function listedByKey(): string {
  function mk(k: string) { return { [k]: { v: "a" } }; } const w: Record<string, { v: string | null }> = mk("a");
  function g(k: string): Record<string, string | null> { const o = { [k]: "a" }; return o; }
  function main(): string { return JSON.stringify([w, g("z")]); }
  return main();
}
function listedIndex(): string {
  type V = { v: string | null };
  function f(): Record<string, V> { const c = { a: { v: "q" } }; const d = { ...c, b: { v: "z" } }; return d; }
  function main(): string { return JSON.stringify(f()); }
  return main();
}
function partOfEither(): string {
  type V = { v: string | null };
  function f(b: boolean): V { const w: V = (b ? { o: { v: "a" } } : { o: { v: "b" } }).o; w.v = null; return w; }
  function main(): string { return JSON.stringify(f(false)); }
  return main();
}
function spreadParameter(): string {
  function f<T extends { o?: { v: string } }>(t: T): string { const w: { o: { v: string }; q: number } = { o: { v: "a" }, q: 1, ...t }; return w.o.v; }
  function main(): string { return f({ o: { v: "k" } }); }
  return main();
}
function main(): number {
  check(onceLit(), "{\"v\":null}", "onceLit");
  check(onceMap(), "[{\"v\":null}]", "onceMap");
  check(onceInferred(), "[{\"v\":null}]", "onceInferred");
  check(onceLoop(), "[{\"v\":null},{\"v\":null}]", "onceLoop");
  check(onceShorthand(), "{\"r\":{\"v\":null}}", "onceShorthand");
  check(onceChain(), "{\"v\":null}", "onceChain");
  check(onceLet(), "{\"v\":null}", "onceLet");
  check(onceMemberName(), "1", "onceMemberName");
  check(onceScriptConst(), "{\"v\":null}", "onceScriptConst");
  check(onceTypedPlace(), "{\"r\":{\"v\":null},\"r2\":{\"v\":null}}", "onceTypedPlace");
  check(onceTypeof(), "{\"v\":null}", "onceTypeof");
  check(onceArg(), "x", "onceArg");
  check(oncePush(), "[{\"v\":null}]", "oncePush");
  check(onceSpread(), "[{\"v\":null},{\"v\":\"b\"}]", "onceSpread");
  check(onceSpreadObj(), "null1", "onceSpreadObj");
  check(onceField(), "{\"v\":null}", "onceField");
  check(partOfConst(), "{\"v\":null}", "partOfConst");
  check(partMember(), "{\"v\":null}", "partMember");
  check(partElem(), "{\"v\":null}", "partElem");
  check(partElemCoal(), "{\"v\":null}", "partElemCoal");
  check(partElemUndef(), "true", "partElemUndef");
  check(partTuple(), "{\"v\":null}", "partTuple");
  check(partOptional(), "{\"v\":\"a\"}", "partOptional");
  check(written(), "{\"v\":\"a\"}", "written");
  check(writtenGeneric(), "{\"v\":null}", "writtenGeneric");
  check(writtenMethod(), "{\"v\":null}", "writtenMethod");
  check(second(), "{\"v\":null}", "second");
  check(idId(), "{\"v\":\"a\"}", "idId");
  check(idConst(), "{\"v\":\"a\"}", "idConst");
  check(idDefault(), "{\"v\":\"a\"}", "idDefault");
  check(idObj(), "{\"v\":null}", "idObj");
  check(twoObj(), "{\"v\":null}", "twoObj");
  check(spreadLit(), "{\"o\":{\"v\":null}}", "spreadLit");
  check(spreadCall(), "null2", "spreadCall");
  check(listedConst(), "{\"a\":\"x\"}", "listedConst");
  check(listedWritten(), "{\"a\":\"q\"}", "listedWritten");
  check(listedSpread(), "{\"a\":\"x\",\"c\":1}", "listedSpread");
  check(listedByKey(), "[{\"a\":{\"v\":\"a\"}},{\"z\":\"a\"}]", "listedByKey");
  check(listedIndex(), "{\"a\":{\"v\":\"q\"},\"b\":{\"v\":\"z\"}}", "listedIndex");
  check(partOfEither(), "{\"v\":null}", "partOfEither");
  check(spreadParameter(), "k", "spreadParameter");
  return failed;
}
