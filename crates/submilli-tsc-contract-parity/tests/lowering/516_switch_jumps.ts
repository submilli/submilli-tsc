// result: 0
// `break` and `continue` in a `case` (INT-055): `break` ends the `switch`,
// `continue` passes it to the loop around it (`while`, `do`, `for` with
// its update, `for…of`); a `break` in a loop inside a clause ends the
// loop; `return` from a clause; a `switch` in a closure; a `switch` in a
// loop's condition's function.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function classify(xs: number[]): string {
  let out = "";
  for (const x of xs) {
    switch (x % 3) {
      case 0:
        continue;
      case 1:
        out += "o";
        break;
      default:
        out += "t";
    }
    out += ",";
  }
  return out;
}
function counted(): number {
  let total = 0;
  for (let i = 0; i < 6; i++) {
    switch (i) {
      case 2:
        continue;
      case 4:
        total += 100;
        break;
    }
    total += i;
  }
  return total;
}
function whiled(): string {
  let i = 0;
  let out = "";
  while (i < 4) {
    i++;
    switch (i) {
      case 2:
        continue;
    }
    out += i;
  }
  let j = 0;
  do {
    j++;
    switch (j) {
      case 1:
        continue;
      default:
        out += "d" + j;
    }
  } while (j < 3);
  return out;
}
function inner(n: number): number {
  let found = -1;
  switch (n) {
    case 1:
      for (let k = 0; k < 10; k++) {
        if (k === 3) {
          break;
        }
        found = k;
      }
      found += 10;
      break;
    case 2:
      return 2;
  }
  return found;
}
function main(): number {
  check(classify([1, 2, 3, 4]) === "o,t,o,", 1);
  check(counted() === 0 + 1 + 3 + 104 + 5, 2);
  check(whiled() === "134d2d3", 3);
  check(inner(1) === 12 && inner(2) === 2 && inner(3) === -1, 4);
  const pick = (k: string): number => {
    switch (k) {
      case "a":
        return 1;
      default:
        return 0;
    }
  };
  check(pick("a") === 1 && pick("b") === 0, 5);
  function local(k: number): string {
    let s = "";
    switch (k) {
      case 1:
        s = "one";
        break;
      default:
        s = "many";
    }
    return s;
  }
  check(local(1) === "one" && local(2) === "many", 6);
  return failed;
}
