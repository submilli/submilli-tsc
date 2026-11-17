// result: 0
// A key of one literal type that is no literal (a constant, an enum's
// member, a call) names the member it reads or writes by name, run after
// the receiver while the receiver is held (INT-031, D-260, I-165).
const K = "lastIndex";
enum E { S = "lastIndex" }
const L = "length";
function key(): "length" { return "length"; }
function read(re: RegExp): number { return re[K] + re[E.S]; }
function write(re: RegExp): void { re[K] = 3; }
function size(xs: number[]): number { return xs[L] + xs[key()]; }
function cut(xs: number[]): void { xs[L] = 1; }
function chars(x: string | string[]): number { return x[L]; }
function main(): number {
  const re = new RegExp("a", "g");
  if (read(re) !== 0) return 1;
  write(re);
  if (re.lastIndex !== 3) return 2;
  const xs = [1, 2, 3];
  if (size(xs) !== 6) return 3;
  cut(xs);
  if (xs.length !== 1) return 4;
  if (chars("abc") !== 3 || chars(["a"]) !== 1) return 5;
  return 0;
}
