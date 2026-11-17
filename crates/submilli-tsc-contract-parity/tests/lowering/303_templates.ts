// result: 0
// Templates (INT-020, D-274): the concatenation of the template's texts and
// substitutions, each substitution that is no string converted by
// JavaScript's ToString right after it is evaluated, in order.
let trace = "";
function note(s: string, n: number): number { trace = trace + s; return n; }
function empty(): string { return ""; }
function main(): number {
  const n = 1.5; const s = "x"; const b = false;
  const z: null = null; const u: number | undefined = undefined;
  const xs = [1, 2]; const o = { a: 1 }; const g = -0; const big = 12n;
  if (`a${n}b` !== "a1.5b") return 1;
  if (`${s}` !== "x") return 2;
  if (`${b}|${z}|${u}` !== "false|null|undefined") return 3;
  if (`${xs}` !== "1,2" || `${o}` !== "[object Object]") return 4;
  if (`${g}${big}` !== "012") return 5;
  if (`${note("p", 1)}-${note("q", 2)}-${note("r", 3)}` !== "1-2-3" || trace !== "pqr") return 6;
  if (`${`in${n}`}!` !== "in1.5!") return 7;
  if (`\t${empty()}A` !== "\tA") return 8;
  const t = `${n}${n}${n}${n}${n}${n}${n}${n}${n}`;
  if (t.length !== 27) return 9;
  const c: `k${string}` = `k${s}`;
  if (c !== "kx") return 10;
  if (`` !== "" || `plain` !== "plain") return 11;
  return 0;
}
