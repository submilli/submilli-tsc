// result: 0
// `for` (INT-022, D-359): a head of `let` and `const` declarations (one
// statement each), of an expression, or none; its condition and update,
// `continue` running the update, `break`; a `let` of the head that a
// closure captures has a binding of its own each pass (the back end's
// `ReboxLocal`), and a closure of the head sees the first pass's and
// reads a later declarator of the head; the head's locals are the
// `for`'s own scope, and a body that declares the
// same name shadows them; a top-level `for`; a `return` from its body.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let top = "";
for (let i = 0; i < 3; i++) top += i;
function firstOver(xs: number[], limit: number): number {
  for (let i = 0; ; i++) {
    if (i >= xs.length) return -1;
    if (xs[i] > limit) return i;
  }
}
function main(): number {
  check(top === "012", 1);
  let total = 0;
  for (let i = 0; i < 5; i++) {
    if (i === 3) continue;
    total += i;
  }
  check(total === 7, 2);
  let pairs = "";
  for (let i = 0, j = 10; i < j; i += 3, j -= 2) pairs += String(i) + ":" + String(j) + ",";
  check(pairs === "0:10,3:8,", 3);
  let k = 0;
  for (k = 1; k < 4; k = k + 1) {}
  check(k === 4, 4);
  let spins = 0;
  for (;;) {
    spins++;
    if (spins === 3) break;
  }
  check(spins === 3, 5);
  let grown = 0;
  for (const step = 2; grown < 7; ) grown += step;
  check(grown === 8, 6);
  const fns: (() => number)[] = [];
  for (let i = 0; i < 3; i++) fns.push(() => i);
  check(fns.map((f) => f()).join() === "0,1,2", 7);
  let firsts = "";
  for (let i = 0, f = (): number => i; i < 3; i++) firsts += String(f());
  check(firsts === "000", 8);
  let shadowed = "";
  for (let i = 0; i < 2; i++) {
    let i = "s";
    shadowed += i;
  }
  check(shadowed === "ss", 9);
  check(firstOver([1, 5, 9], 4) === 1 && firstOver([1], 4) === -1, 10);
  let order = "";
  let n = 0;
  for (order += "i"; (order += "c", n < 2); order += "u", n++) order += "b";
  check(order === "icbucbuc", 11);
  let nested = "";
  for (let a = 0; a < 3; a++) {
    for (let b = 0; b < 3; b++) {
      if (b === 1) continue;
      if (a === 2) break;
      nested += String(a) + String(b) + ",";
    }
  }
  check(nested === "00,02,10,12,", 12);
  let later = 0;
  for (let i = 0, f = (): number => j, j = 1; i < 2; i++) later += f();
  check(later === 2, 13);
  return failed;
}
