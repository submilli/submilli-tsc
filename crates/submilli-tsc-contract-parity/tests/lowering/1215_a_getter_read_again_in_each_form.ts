// result: 0
// A getter's read past a test of the same read, used where its type before the
// test is asked: by a key, through `?.`, `!`, `??`, `satisfies` and a pattern (row
// `getter-narrowing`, O-38; D-1233, I-857).
let failed = 0;
function check(value: string, expected: string, name: string): void {
  if (value !== expected) {
    failed += 1;
    console.log(`${name}: ${value}`);
  }
}
class Cx { n = 0; get g(): string | null { this.n += 1; return this.n > 1 ? null : "x"; } }
class A { kind = "a"; k = "ka"; j = 1; } class B { kind = "b"; k = "kb"; z = "zz"; }
class Dx { n = 0; get s(): A | B { this.n += 1; return this.n > 1 ? new B() : new A(); } }
function coalescedCast(): string {
  function f(c: Cx): string { if (c.g !== null) { return String((c.g ?? "1") as string); } return "no"; }
  function main(): string { return f(new Cx()); }
  return main();
}
function keyCoalescedCast(): string {
  function f(c: Cx): string { if (c.g !== null) { return String((c["g"] ?? "1") as string); } return "no"; }
  function main(): string { return f(new Cx()); }
  return main();
}
function orCast(): string {
  function f(c: Cx): string { if (c.g !== null) { return String((c.g || "1") as string); } return "no"; }
  function main(): string { return f(new Cx()); }
  return main();
}
function coalesced2(): string {
  function f(c: Cx): string { if (c.g !== null) { return String(c.g ?? c.g ?? "deep"); } return "no"; }
  function main(): string { return f(new Cx()); }
  return main();
}
function satisCoalesced(): string {
  function f(c: Cx): string { if (c.g !== null) { return ((c.g satisfies string | null) ?? "sat"); } return "no"; }
  function main(): string { return f(new Cx()); }
  return main();
}
function k(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d.s.k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function key1(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d["s"].k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function key2(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d.s["k"]; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function key12(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d["s"]["k"]; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function coalesced(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return (d.s ?? new B()).k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function chain(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d.s?.k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function chainKey(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d.s?.["k"]; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function nn(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return d.s!.k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function satis(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return (d.s satisfies A | B).k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function len(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return String(d.s.k.length); } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function chainLen(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return String(d.s?.k.length); } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function coalescedKey(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return (d.s ?? new B())["k"]; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function coalescedNn(): string {
  function f(d: Dx): string { if (d.s instanceof A) { return (d.s ?? new B())!.k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function pat(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const { k } = d.s; return k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function patAlias(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const { k: q, "kind": w } = d.s; return q + w; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function patCoalesced(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const { k } = d.s ?? new B(); return k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function patKey(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const { k } = d["s"]; return k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function patLet(): string {
  function f(d: Dx): string { if (d.s instanceof A) { let { k } = d.s; k += "!"; return k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function patDefault(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const { k = "z" } = d.s; return k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function constPat(): string {
  function f(d: Dx): string { if (d.s instanceof A) { const s: { k: string } = d.s; return s.k; } return "no"; }
  function main(): string { return f(new Dx()); }
  return main();
}
function main(): number {
  check(coalescedCast(), "1", "coalescedCast");
  check(keyCoalescedCast(), "1", "keyCoalescedCast");
  check(orCast(), "1", "orCast");
  check(coalesced2(), "deep", "coalesced2");
  check(satisCoalesced(), "sat", "satisCoalesced");
  check(k(), "kb", "k");
  check(key1(), "kb", "key1");
  check(key2(), "kb", "key2");
  check(key12(), "kb", "key12");
  check(coalesced(), "kb", "coalesced");
  check(chain(), "kb", "chain");
  check(chainKey(), "kb", "chainKey");
  check(nn(), "kb", "nn");
  check(satis(), "kb", "satis");
  check(len(), "2", "len");
  check(chainLen(), "2", "chainLen");
  check(coalescedKey(), "kb", "coalescedKey");
  check(coalescedNn(), "kb", "coalescedNn");
  check(pat(), "kb", "pat");
  check(patAlias(), "kbb", "patAlias");
  check(patCoalesced(), "kb", "patCoalesced");
  check(patKey(), "kb", "patKey");
  check(patLet(), "kb!", "patLet");
  check(patDefault(), "kb", "patDefault");
  check(constPat(), "kb", "constPat");
  return failed;
}
