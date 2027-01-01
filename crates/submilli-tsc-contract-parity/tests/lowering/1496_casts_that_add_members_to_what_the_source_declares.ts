// result: 0
// console: TypeError: type mismatch: expected W, got object at $["s"] (expected string, got number)
// console: TypeError: type mismatch: expected { [key: string]: number }, got object at $["s"] (expected number, got string)
// A cast to a type of a member that the source's type does not declare, where
// it declares some other (PRF-396, the operator's O-992, row
// `cast-adds-optional-member`): TypeScript's assignability takes it, and says
// nothing of the member, so the cast is tested as one of an `unknown` is. A
// value of the type passes, and one of another type throws a catchable
// `TypeError`; JavaScript runs the cast as nothing.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throws(run: () => unknown): boolean {
  try {
    run();
    return false;
  } catch (error) {
    return error instanceof TypeError;
  }
}
function show(run: () => unknown): void {
  try {
    run();
    console.log("no error");
  } catch (error) {
    console.log(`${(error as Error).name}: ${(error as Error).message}`);
  }
}
type V = { a: number };
type W = { a: number; s?: string };
type Chain = { a: number; next?: Chain };
type NamedChain = { a: number; next?: NamedChain; s?: string };
type Kind = { k: "a" } | { k: "b" };
type Kinds = { k: "a"; n?: number } | { k: "b"; t?: string };
interface Point { x: number }
interface Named extends Point { name?: string }
class Counter { a = 1; next(): number { return this.a + 1; } }
class Labeled extends Counter { s = "label"; }
class Numbered extends Counter { s = 7; }
class Coded extends Error {
  code: string | number;
  constructor(message: string, code: string | number) {
    super(message);
    this.code = code;
  }
}

function ofType(v: V): W { return v as W; }
function ofTypeToRecord(v: V): Record<string, number> { return v as Record<string, number>; }
function ofInterface(v: Point): Named { return v as Named; }
function ofClass(v: Counter): W { return v as W; }
function ofBounded<T extends V>(v: T): W { return v as W; }
function ofUnion(v: Kind): Kinds { return v as Kinds; }
function ofChain(v: Chain): NamedChain { return v as NamedChain; }
function ofList(v: V[]): W[] { return v as W[]; }
function ofMap(v: Map<string, V>): Map<string, W> { return v as Map<string, W>; }
function ofCopy(v: V): W { return { ...v } as W; }
function ofWritten(v: V, c: boolean): W { return (c ? { a: 1 } : v) as W; }
function ofListed(v: V): W { return ([{ a: 1 }, v] as W[])[1]!; }
function codeOf(run: () => void): string {
  try {
    run();
    return "none";
  } catch (error) {
    if (error instanceof Error) {
      const coded = error as Error & { code?: string };
      return `${coded.message} ${coded.code ?? "no code"}`;
    }
    return "other";
  }
}

function main(): number {
  const wrong = { a: 1, s: 7 };
  const right = { a: 1, s: "x" };
  show(() => ofType(wrong));
  show(() => ofTypeToRecord(right));
  check(ofType(right).s === "x" && ofType({ a: 1 }).s === undefined, 10);
  check(throws(() => ofType(wrong)), 11);
  check(ofTypeToRecord({ a: 1 })["a"] === 1, 12);
  check(throws(() => ofTypeToRecord(right)), 13);
  const named = { x: 1, name: "p" };
  const numbered = { x: 1, name: 2 };
  check(ofInterface(named).name === "p" && throws(() => ofInterface(numbered)), 14);
  check(ofClass(new Counter()).s === undefined && ofClass(new Labeled()).s === "label", 15);
  check(throws(() => ofClass(new Numbered())), 16);
  check(ofBounded(right).s === "x" && throws(() => ofBounded(wrong)), 17);
  const text: { k: "b"; t: string } = { k: "b", t: "z" };
  const count: { k: "b"; t: number } = { k: "b", t: 1 };
  const found = ofUnion(text);
  check(found.k === "b" && found.t === "z" && throws(() => ofUnion(count)), 18);
  const chain = { a: 1, next: { a: 2, s: 3 } };
  check(ofChain({ a: 1, next: { a: 2 } }).next?.a === 2 && throws(() => ofChain(chain)), 19);
  check(ofList([right])[0]!.s === "x" && throws(() => ofList([right, wrong])), 20);
  check(ofMap(new Map<string, V>([["k", right]])).get("k")?.s === "x", 21);
  check(throws(() => ofMap(new Map<string, V>([["k", wrong]]))), 22);
  check(ofCopy(right).s === "x" && throws(() => ofCopy(wrong)), 23);
  check(ofWritten(right, false).s === "x" && throws(() => ofWritten(wrong, false)), 24);
  check(ofListed(right).s === "x" && throws(() => ofListed(wrong)), 25);
  check(codeOf(() => { throw new Error("m"); }) === "m no code", 26);
  check(codeOf(() => { throw new Coded("m", "E1"); }) === "m E1", 27);
  check(throws(() => codeOf(() => { throw new Coded("m", 1); })), 28);

  // A literal written in the cast has the members it lists and no other, so the
  // cast stays TypeScript's, to a function's type too.
  type Handlers = { a: number; on?: (n: number) => number };
  const written = { a: 1 } as Handlers;
  check(written.on === undefined, 40);
  const tagged = ((n: number) => n + 1) as ((n: number) => number) & { tag?: string };
  check(tagged(1) === 2 && tagged.tag === undefined, 41);
  const list = [1, 2] as number[] & { tag?: string };
  check(list.length === 2 && list.tag === undefined, 42);
  // Any value is of an `unknown` member.
  const view: V = wrong;
  check("s" in (view as Record<string, unknown>), 43);
  return failed;
}
