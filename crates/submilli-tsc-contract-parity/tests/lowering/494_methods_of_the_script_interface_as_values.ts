// result: 0
// A method of an interface of the script read as a value (INT-052): the
// function its object holds, by name and by a literal key, called through
// the value; an optional one is `undefined` where the object has none.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Counter {
  next(): number;
  reset?(): void;
}
function make(): Counter {
  let n = 0;
  return {
    next() {
      n = n + 1;
      return n;
    },
  };
}
function resets(c: Counter): number {
  if (c.reset) {
    c.reset();
    return 1;
  }
  return 0;
}
function main(): number {
  const c = make();
  const next = c.next;
  check(next() === 1, 1);
  check(c["next"]() === 2, 2);
  const again = c["next"];
  check(again() === 3, 3);
  check(c.reset === undefined, 4);
  check(resets(c) === 0, 5);
  let calls = 0;
  const withReset: Counter = {
    next: () => 0,
    reset: () => {
      calls = calls + 1;
    },
  };
  check(resets(withReset) === 1 && calls === 1, 6);
  check(typeof withReset.reset === "function", 7);
  return failed;
}
