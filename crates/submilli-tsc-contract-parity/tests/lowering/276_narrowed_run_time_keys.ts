// result: 0
// Reads the flow walk narrowed, through the run-time keys' forms: a key
// held by its name, a held receiver, an element decided by the value, an
// intersection's part (INT-031).
const K = "a";
function byName(xs: (number | null)[], k: `${number}`): number { if (xs[k] !== null) return xs[k] + 1; return 0; }
function byValue(x: string | (string | null)[]): number { if (x[0] !== null) return x[0].length; return 0; }
function held(o: { a: number | null } | { a: string | null }): number { if (o[K] !== null) return typeof o[K] === "number" ? 1 : 2; return 0; }
function part(x: (number | null)[] & { extra?: number }, i: number): number { if (x[i] !== null) return x[i] + 1; return 0; }
function main(): number {
  if (byName([1, null], "0") !== 2 || byName([1, null], "1") !== 0) return 1;
  if (byValue(["ab"]) !== 2 || byValue("x") !== 1 || byValue([null]) !== 0) return 2;
  if (held({ a: 3 }) !== 1 || held({ a: "s" }) !== 2 || held({ a: null }) !== 0) return 3;
  if (part([1], 0) !== 2) return 4;
  return 0;
}
