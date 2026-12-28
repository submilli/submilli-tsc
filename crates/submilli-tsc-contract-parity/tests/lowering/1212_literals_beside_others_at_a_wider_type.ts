// result: 0
// Literals beside others in an array, a conditional and under a computed name, a
// part read of one, and one that a member's function may keep (rows
// `writable-member-invariance` and `array-invariance`; D-1229, D-1230 and D-1235):
// each function makes the values, writes them at a wider type and gives what they
// hold after.
let failed = 0;
function check(value: string, expected: string, name: string): void {
  if (value !== expected) {
    failed += 1;
    console.log(`${name}: ${value}`);
  }
}
// A literal that a union drops is related to the site's type.
function droppedOk(): string {
  type V = { v: string | null };
  const x: { o: V }[] = [{ o: { v: "a" } }, { o: { v: "b" } }, { o: { v: null } }];
  function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
  return main();
}
function droppedOkSame(): string {
  type V = { v: string }; const kept = { v: "k" };
  const x: { o: V }[] = [{ o: { v: "a" } }, { o: kept }];
  function main(): string { for (const e of x) { e.o.v = "z"; } return String(kept.v); }
  return main();
}
function droppedOkReadonly(): string {
  const kept = { v: "k" };
  const x: readonly { readonly o: { readonly v: string | null } }[] = [{ o: { v: "a" } }, { o: kept }];
  function main(): string { return JSON.stringify(x); }
  return main();
}
function droppedOkOpt(): string {
  const x: { a?: number; b: string; c?: string[] }[] = [{ b: "x" }, { b: "y", a: 1 }, { b: "z", c: ["q"] }];
  function main(): string { return x.map((e) => `${e.a ?? 0}${e.b}${e.c?.[0] ?? "-"}`).join(); }
  return main();
}
function droppedOkMade(): string {
  type V = { v: string | null }; const mk = () => ({ o: { v: "m" } });
  const x: { o: V }[] = [{ o: { v: "a" } }, mk()];
  function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
  return main();
}
function droppedOkFn(): string {
  const x: { r: () => { v: string | null } }[] = [{ r: () => ({ v: "a" }) }, { r: () => ({ v: "b" }) }];
  function main(): string { return JSON.stringify(x.map((e) => e.r())); }
  return main();
}
function droppedOkSpreadLit(): string {
  type V = { v: string | null };
  const x: { o: V; p?: number }[] = [{ ...{ o: { v: "a" } } }, { ...{ o: { v: "b" } }, p: 1 }];
  function main(): string { for (const e of x) { e.o.v = null; } return JSON.stringify(x); }
  return main();
}
// A part read of a literal is the value it reads.
function partN(): string {
  type V = { v: string | null };
  const s: V = ({ o: { v: "a" }, n: 1 }).o;
  function main(): string { s.v = null; return "x"; }
  return main();
}
function partO(): string {
  const s: (string | null)[] = [["a"], ["b"]][1]!;
  function main(): string { s[0] = null; return "x"; }
  return main();
}
function partQ(): string {
  type K = { kind: "a"; v: string | null } | { kind: "b" };
  const s: K = [{ kind: "a" as const, v: "x" }][0]!;
  function main(): string { return s.kind; }
  return main();
}
function partR(): string {
  type K = { kind: "a"; v: string | null } | { kind: "b" };
  const s: K = { a: { kind: "a", v: "x" } as const, b: 1 }.a;
  function main(): string { return s.kind; }
  return main();
}
function partS(): string {
  type V = { v: string | null };
  const s: V = ({ a: { v: "a" } })?.a;
  function main(): string { s.v = null; return "x"; }
  return main();
}
function partU(): string {
  type V = { v: string | null }; let last = { v: "z" };
  const s: V[] = [[{ v: "a" }][0]!, { v: "b" }];
  function main(): string { s[0]!.v = null; return last.v; }
  return main();
}
class DPartY { a = 1; }
class EPartY extends DPartY { b = 1; }
function partY(): string {
  const s: DPartY = [new DPartY(), new EPartY()][1]!;
  function main(): string { return "x"; }
  return main();
}
function tableA(): string {
  type V = { v: string | null }; const k: "a" | "b" = Math.random() > 2 ? "a" : "b";
  const s: V = ({ a: { v: "x" }, b: { v: "y" } })[k];
  function main(): string { s.v = null; return "x"; }
  return main();
}
function tableB(): string {
  type V = { v: string | null };
  function f(k: "a" | "b"): V { return { a: { v: "x" }, b: { v: "y" } }[k]; }
  function main(): string { f("a").v = null; return "x"; }
  return main();
}
function tableE(): string {
  type V = { v: string | null };
  function f(i: number): V { return [{ v: "x" }, { v: "y" }][i]!; }
  function main(): string { f(1).v = null; return "x"; }
  return main();
}
function tableF(): string {
  type V = { v: string | null };
  function f(i: number): V { return [{ v: "x" }, { v: "y" }][i] ?? { v: "z" }; }
  function main(): string { f(1).v = null; return "x"; }
  return main();
}
function tableH(): string {
  type V = { f: (a: number) => string | null };
  function f(k: "a" | "b"): V { return { a: { f: (a: number) => "x" }, b: { f: () => "y" } }[k]; }
  function main(): string { return f("a").f(1) ?? "n"; }
  return main();
}
function tableI(): string {
  function f(k: "a" | "b"): (a: number) => string | null { return { a: (a: number) => "x", b: () => "y" }[k]; }
  function main(): string { return f("a")(1) ?? "n"; }
  return main();
}
function tableK(): string {
  type V = { v: string | null };
  function f(k: "a" | "b"): V | undefined { return { a: { v: "x" }, b: undefined }[k]; }
  function main(): string { return "n"; }
  return main();
}
class ATableN { v: string | null = "a"; }
class BTableN extends ATableN { w = 1; }
function tableN(): string {
  function f(k: "a" | "b"): ATableN { return { a: new ATableN(), b: new BTableN() }[k]; }
  function g(k: "a" | "b"): { v: string | null } { return { a: new ATableN(), b: new BTableN() }[k]; }
  function main(): string { return "n"; }
  return main();
}
function tableO(): string {
  type V = { v: string | null }; const x1 = { v: "a" };
  function f(k: "a" | "b"): string { const t: { v: string } = { a: { v: "x" }, b: x1 }[k]; return t.v; }
  function main(): string { return f("b"); }
  return main();
}
function tableP(): string {
  type V = { v: string | null }; type W = { a: V; b: V };
  function f(k: keyof W, w: W): V { return { ...w, a: { v: "x" } }[k]; }
  function main(): string { return "n"; }
  return main();
}
function tableQ(): string {
  type V = { v: string | null };
  function f(k: string): V { return { [k]: { v: "x" } }[k]!; }
  function main(): string { f("a").v = null; return "x"; }
  return main();
}
function tableR(): string {
  type V = { v: string | null };
  function f(k: string): V { return { [k]: { v: "x" }, b: { v: "z" } }[k] ?? { v: "y" }; }
  function main(): string { f("a").v = null; return "x"; }
  return main();
}
function tableV(): string {
  type V = { v: string | null };
  function f<K extends "a" | "b">(k: K): V { return { a: { v: "x" }, b: { v: "y" } }[k]; }
  function main(): string { f("b").v = null; return "x"; }
  return main();
}
enum ETableW2 { A, B }
enum STableW2 { A = "a", B = "b" }
function tableW2(): string {
  type V = { v: string | null };
  const mk = () => ({ v: "x" });
  const t: Record<ETableW2, V> = { [ETableW2.A]: mk(), [ETableW2.B]: { v: "y" } };
  function f(e: ETableW2): V { return { [ETableW2.A]: { v: "x" }, [ETableW2.B]: { v: "y" } }[e]; }
  function g(e: STableW2): V { return { [STableW2.A]: { v: "x" }, [STableW2.B]: { v: "y" } }[e]; }
  function main(): string { t[ETableW2.A].v = null; f(ETableW2.A).v = null; g(STableW2.B).v = null; return mk().v; }
  return main();
}
function tableX(): string {
  type R = Record<string, (string | null)[]>;
  function f(k: "a" | "b"): (string | null)[] { return { a: ["x"], b: [] }[k]; }
  function g(k: "a" | "b"): R { return { a: { q: ["x"] }, b: { r: ["y", null] } }[k]; }
  function main(): string { return f("a").concat(g("a")["q"]!).join(); }
  return main();
}
function partAssignedG(): string {
  type V = { v: string | null }; let l1 = 1;
  const s: { o: V; n: number } = { o: [{ v: "a" }][0]!, n: (l1 = 2) };
  function main(): string { s.o.v = null; return "x"; }
  return main();
}
// A member that a later key may write is the key's value.
function keyedOkUnion(): string {
  type V = { v: string | null }; const inner = { v: "k" };
  function f(k: "q" | "p"): { o: V } { return { o: { v: "a" }, [k]: inner }; }
  function main(): string { f("q").o.v = null; return String(inner.v); }
  return main();
}
function keyedOkMade(): string {
  type V = { v: string | null }; const k: string = "o";
  const h: { o: V } = { o: { v: "a" }, [k]: { v: "b" } };
  function main(): string { h.o.v = null; return JSON.stringify(h); }
  return main();
}
function keyedOkNum(): string {
  type V = { v: string | null }; const inner = { v: "k" }; const k: number = 3;
  const h: { o: V } = { o: { v: "a" }, [k]: inner };
  function main(): string { h.o.v = null; return JSON.stringify(h); }
  return main();
}
function keyedOkBefore(): string {
  type V = { v: string | null }; const inner = { v: "k" }; const k: string = "o";
  const h: { o: V } = { [k]: inner, o: { v: "a" } };
  function main(): string { h.o.v = null; return JSON.stringify(inner); }
  return main();
}
function keyedOkFive(): string {
  type V = { v: string | null }; const k: string = "z";
  const h: { o: V } = { o: { v: "a" }, [k]: 5 };
  function main(): string { h.o.v = null; return JSON.stringify(h); }
  return main();
}
function keyedSameType(): string {
  const inner = { v: "k" }; const r: Record<string, { v: string }> = { o: inner };
  const h: { o: { v: string } } = { o: { v: "a" }, ...r };
  function main(): string { h.o.v = "n"; return String(inner.v); }
  return main();
}
function keyedSpreadOkHas(): string {
  type V = { v: string | null }; const r: Record<string, { v: string | null }> = { o: { v: "z" } };
  const h: { o: V } = { o: { v: "a" }, ...r };
  function main(): string { h.o.v = null; return String(r["o"]!.v); }
  return main();
}
function keyedPart(): string {
  type V = { v: string | null }; const k: string = "z"; const x: { o: V } = { o: { v: "a" }, [k]: [{ v: "b" }][0]! };
  function main(): string { x.o.v = null; return JSON.stringify(x); }
  return main();
}
function keyedSpread(): string {
  type V = { v: string | null }; const x: { o: V } = { o: { v: "a" }, ...((): Record<string, { v: string }> => ({ z: { v: "q" } }))() };
  function main(): string { x.o.v = null; return JSON.stringify(x); }
  return main();
}
function keyedCall(): string {
  type V = { v: string | null }; const k: string = "z"; const mk = () => ({ o: { v: "a" }, [k]: { v: "b" } }); const x: { o: V } = mk();
  function main(): string { x.o.v = null; return JSON.stringify(x); }
  return main();
}
function keyedPrim(): string {
  type V = { v: string | null }; const k: string = "z"; const mk = () => ({ o: { v: "a" }, [k]: { v: "b" }, n: 1 }); const x: { o: V; n: number } = mk();
  function main(): string { x.o.v = null; return JSON.stringify(x.n); }
  return main();
}
// A literal a member's function may keep is held by it.
class HKeeperOk implements IKeeperOk { v = "h"; keep(): void { } }
interface IKeeperOk { v: string; keep(): void }
function keeperOk(): string {
  const hh: IKeeperOk = new HKeeperOk(); const o = { m(): void { } };
  const x: { v: string; keep: () => void } = { v: "a", keep: hh.keep };
  const y: { v: string | null; m: () => void } = { v: "a", m: o.m };
  const z: { v: string | null; m: (...xs: unknown[]) => void } = { v: "a", m: console.log };
  function main(): string { y.v = null; z.v = null; return x.v + String(y.v) + String(z.v); }
  return main();
}
class HKeeperM4 { v = "h"; static keep(): void { } }
function keeperM4(): string {
  type V = { v: string | null }; let kept: { v: string } = { v: "k" };
  const x: V & { keep: () => void } = { v: "a", keep: HKeeperM4.keep };
  function main(): string { x.keep(); x.v = null; return String(kept.v); }
  return main();
}
function main(): number {
  check(droppedOk(), "[{\"o\":{\"v\":null}},{\"o\":{\"v\":null}},{\"o\":{\"v\":null}}]", "droppedOk");
  check(droppedOkSame(), "z", "droppedOkSame");
  check(droppedOkReadonly(), "[{\"o\":{\"v\":\"a\"}},{\"o\":{\"v\":\"k\"}}]", "droppedOkReadonly");
  check(droppedOkOpt(), "0x-,1y-,0zq", "droppedOkOpt");
  check(droppedOkMade(), "[{\"o\":{\"v\":null}},{\"o\":{\"v\":null}}]", "droppedOkMade");
  check(droppedOkFn(), "[{\"v\":\"a\"},{\"v\":\"b\"}]", "droppedOkFn");
  check(droppedOkSpreadLit(), "[{\"o\":{\"v\":null}},{\"o\":{\"v\":null},\"p\":1}]", "droppedOkSpreadLit");
  check(partN(), "x", "partN");
  check(partO(), "x", "partO");
  check(partQ(), "a", "partQ");
  check(partR(), "a", "partR");
  check(partS(), "x", "partS");
  check(partU(), "z", "partU");
  check(partY(), "x", "partY");
  check(tableA(), "x", "tableA");
  check(tableB(), "x", "tableB");
  check(tableE(), "x", "tableE");
  check(tableF(), "x", "tableF");
  check(tableH(), "x", "tableH");
  check(tableI(), "x", "tableI");
  check(tableK(), "n", "tableK");
  check(tableN(), "n", "tableN");
  check(tableO(), "a", "tableO");
  check(tableP(), "n", "tableP");
  check(tableQ(), "x", "tableQ");
  check(tableR(), "x", "tableR");
  check(tableV(), "x", "tableV");
  check(tableW2(), "x", "tableW2");
  check(tableX(), "x,x", "tableX");
  check(partAssignedG(), "x", "partAssignedG");
  check(keyedOkUnion(), "k", "keyedOkUnion");
  check(keyedOkMade(), "{\"o\":{\"v\":null}}", "keyedOkMade");
  check(keyedOkNum(), "{\"3\":{\"v\":\"k\"},\"o\":{\"v\":null}}", "keyedOkNum");
  check(keyedOkBefore(), "{\"v\":\"k\"}", "keyedOkBefore");
  check(keyedOkFive(), "{\"o\":{\"v\":null},\"z\":5}", "keyedOkFive");
  check(keyedSameType(), "n", "keyedSameType");
  check(keyedSpreadOkHas(), "null", "keyedSpreadOkHas");
  check(keyedPart(), "{\"o\":{\"v\":null},\"z\":{\"v\":\"b\"}}", "keyedPart");
  check(keyedSpread(), "{\"o\":{\"v\":null},\"z\":{\"v\":\"q\"}}", "keyedSpread");
  check(keyedCall(), "{\"o\":{\"v\":null},\"z\":{\"v\":\"b\"}}", "keyedCall");
  check(keyedPrim(), "1", "keyedPrim");
  check(keeperOk(), "anullnull", "keeperOk");
  check(keeperM4(), "k", "keeperM4");
  return failed;
}
