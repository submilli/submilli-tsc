// result: 0
// Literals beside an assignment, functions that an assignment's target holds too, and
// members at a depth (rows `writable-member-invariance` and `array-invariance`;
// D-1231, I-822 and I-825): each function gives what the values hold after a write
// at the wider type.
let failed = 0;
function check(value: string, expected: string, name: string): void {
  if (value !== expected) {
    failed += 1;
    console.log(`${name}: ${value}`);
  }
}
// A literal beside an assignment is held at the site alone.
function besideFirst(): string {
  let o: { p: number } = { p: 0 };
  const v: { q: unknown; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
  function main(): string { v.r.push("x"); return JSON.stringify(v); }
  return main();
}
function besideArrBelowSame(): string {
  let a: number[] = [];
  const v: { q: number[]; r: unknown[] } = { q: (a = [2]), r: [1] };
  function main(): string { v.r.push("x"); return JSON.stringify([a, v]); }
  return main();
}
function besideArg(): string {
  let o: { p: number } = { p: 0 };
  function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
  function main(): string { return f({ q: (o = { p: 2 }), r: [1] }); }
  return main();
}
function besideCall(): string {
  let o: { p: number } = { p: 0 };
  const mk = () => ({ z: 1 });
  const v: { q: unknown; r: unknown[]; s: { z: number | null } } = { q: (o = { p: 2 }), r: [1], s: mk() };
  function main(): string { v.s.z = null; v.r.push("x"); return JSON.stringify(v); }
  return main();
}
// A function's literal is made at each call in an aliased run.
function aliasedLet(): string {
  let g: () => { v: string } = () => ({ v: "a" });
  const h: [() => { v: string | null }] = [g = () => ({ v: "b" })];
  function main(): string { const x = h[0](); x.v = null; return JSON.stringify(g()); }
  return main();
}
function aliasedMemberFn2(): string {
  let g: { f(): { v: string } } = { f: () => ({ v: "z" }) };
  const h: [{ readonly f: () => { v: string | null } }] = [g = { f: () => ({ v: "b" }) }];
  function main(): string { const x = h[0].f(); x.v = null; return JSON.stringify(g.f()); }
  return main();
}
function aliasedDecl(): string {
  function mk() { return { v: "q", l: ["a"] }; }
  let g: () => { v: string; l: string[] } = mk;
  const h: [() => { v: string | null; l: (string | null)[] }] = [g = mk];
  function main(): string { const x = h[0](); x.v = null; x.l.push(null); return g().v + g().l.join(); }
  return main();
}
// A nested member that the program writes again is followed.
function arrKeptUnwritten(): string {
  const api = { x: [() => ({ v: "a" })] };
  const other: number[] = []; other.push(3); other[0] = 4;
  const h: { readonly x: readonly (() => { v: string | null })[] } = api;
  function main(): string { h.x[0]!().v = null; return String(h.x[0]!().v); }
  return main();
}
function nestedUnwritten(): string {
  const api = { x: { make: () => ({ v: "a" }) } };
  const h: { readonly x: { readonly make: () => { v: string | null } } } = api;
  function main(): string { h.x.make().v = null; return String(h.x.make().v); }
  return main();
}
// An argument's literal is the one its call makes.
function argCall(): string {
  const mk = () => [1];
  function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
  function main(): string { return f({ q: 1, r: mk() }); }
  return main();
}
function argCallBelow(): string {
  let o: { p: number } = { p: 0 }; const mk = () => [1];
  function f(v: { q: unknown; r: unknown[] }): string { v.r.push("x"); return JSON.stringify(v); }
  function main(): string { return f({ q: (o = { p: 2 }), r: mk() }); }
  return main();
}
function retBelow(): string {
  let o: { p: number } = { p: 0 };
  function f(): { q: unknown; r: unknown[] } { return { q: (o = { p: 2 }), r: [1] }; }
  function main(): string { return JSON.stringify(f()); }
  return main();
}
function constInFn(): string {
  let o: { p: number } = { p: 0 };
  function main(): string { const v: { q: unknown; r: unknown[] } = { q: (o = { p: 2 }), r: [1] }; return JSON.stringify(v); }
  return main();
}
function oneType(): string {
  type P = { p: number | string };
  let o: P = { p: 0 };
  const v: { q: P; r: unknown[] } = { q: (o = { p: 2 }), r: [1] };
  function main(): string { v.q.p = "x"; return JSON.stringify([v, o]); }
  return main();
}
function main(): number {
  check(besideFirst(), "{\"q\":{\"p\":2},\"r\":[1,\"x\"]}", "besideFirst");
  check(besideArrBelowSame(), "[[2],{\"q\":[2],\"r\":[1,\"x\"]}]", "besideArrBelowSame");
  check(besideArg(), "{\"q\":{\"p\":2},\"r\":[1,\"x\"]}", "besideArg");
  check(besideCall(), "{\"q\":{\"p\":2},\"r\":[1,\"x\"],\"s\":{\"z\":null}}", "besideCall");
  check(aliasedLet(), "{\"v\":\"b\"}", "aliasedLet");
  check(aliasedMemberFn2(), "{\"v\":\"b\"}", "aliasedMemberFn2");
  check(aliasedDecl(), "qa", "aliasedDecl");
  check(arrKeptUnwritten(), "a", "arrKeptUnwritten");
  check(nestedUnwritten(), "a", "nestedUnwritten");
  check(argCall(), "{\"q\":1,\"r\":[1,\"x\"]}", "argCall");
  check(argCallBelow(), "{\"q\":{\"p\":2},\"r\":[1,\"x\"]}", "argCallBelow");
  check(retBelow(), "{\"q\":{\"p\":2},\"r\":[1]}", "retBelow");
  check(constInFn(), "{\"q\":{\"p\":2},\"r\":[1]}", "constInFn");
  check(oneType(), "[{\"q\":{\"p\":\"x\"},\"r\":[1]},{\"p\":\"x\"}]", "oneType");
  return failed;
}
