// result: 0
// A member of a value of a recursive alias, decided by the value: each
// group is viewed as the alias's body writes it, the back-edge a reference
// to the alias (INT-030, review round 3).
type T = string | T[];
function mk(): T { return [[["abc"]]]; }
type L<X> = X | L<X>[];
function gen(i: number): L<string> { return i === 0 ? "abc" : [["q"]]; }
type N = string | { length: number; next: N };
function len(n: N): number { return n.length; }
type O = string | { items: O[] }[];
function count(o: O): number { return o.length; }
type J = number | string | J[];
function text(j: J): string { return j.toString(); }
function at0(r: T): number { const x = r.at(0); return x === undefined ? -1 : x.length; }
function index(r: T): number { return r.indexOf("a"); }
function rest(r: T): number { return r.slice(1).length; }
function main(): number {
  if (mk().length !== 1) return 1;
  if (gen(0).length !== 3 || gen(1).length !== 1) return 2;
  if (len("ab") !== 2 || len({ length: 7, next: "x" }) !== 7) return 3;
  if (count("abc") !== 3 || count([{ items: [] }]) !== 1) return 4;
  if (text([1, "a", [2]]) !== "1,a,2" || text(5) !== "5") return 5;
  if (at0("abc") !== 1 || at0([["a", "b"]]) !== 2) return 6;
  if (index("ba") !== 1 || index(["x", "a"]) !== 1) return 7;
  if (rest("abc") !== 2 || rest([[], "x"]) !== 1) return 8;
  return 0;
}
