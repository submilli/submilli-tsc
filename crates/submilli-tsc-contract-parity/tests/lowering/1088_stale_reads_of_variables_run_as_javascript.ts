// result: 0
// Reads of variables another function changed after the test (PRF-034,
// row `narrowing-across-calls`): each keeps TypeScript's narrowed type,
// and a use that takes any value sees the value the variable holds, as in
// JavaScript: `??`, `||`, `&&`, a test, `typeof`, `===`, a template, `!`
// of its truth, an argument of a wider type.
let failed = 0;
function check(got: unknown, expected: string, id: number): void {
  if (String(got) !== expected) {
    console.log(id, String(got));
    failed = failed === 0 ? id : failed;
  }
}
let run: () => void = () => {};
function call(): void {
  run();
}
let g: string | undefined = "a";
function clearG(): void {
  g = undefined;
}
function globals(): void {
  g = "a";
  call();
  clearG();
  check(g ?? "none", "none", 1);
  g = "a";
  if (g) {
    clearG();
    check(g || "none", "none", 2);
    check(g && "some", "undefined", 3);
    check(g ? "yes" : "no", "no", 4);
    check(typeof g, "undefined", 5);
    check(`${g}`, "undefined", 6);
    check(!g, "true", 7);
    check(g === undefined, "true", 8);
    check(g, "undefined", 9);
  }
}
function captured(p: number | null): void {
  let n: number | null = 1;
  const clear = (): void => {
    n = null;
    p = null;
  };
  if (n !== null && p !== null) {
    clear();
    check(n ?? 7, "7", 10);
    check(p ?? 8, "8", 11);
    check((n ?? 7) + (p ?? 8), "15", 12);
  }
  let found: string | undefined;
  ["a", "b"].forEach((text) => {
    if (text === "b") {
      found = text;
    }
  });
  check(found ?? "none", "b", 13);
  let done = false;
  const finish = (): void => {
    done = true;
  };
  finish();
  check(done ? "done" : "not", "done", 14);
  let turns = 0;
  done = false;
  while (!done) {
    turns++;
    finish();
  }
  check(turns, "1", 15);
}
function defaulted(p: number | undefined = 1): number {
  const read = (): number => p ?? 7;
  p = undefined;
  return read();
}
let stored: number | undefined = 1;
function missing(xs: number[]): number {
  stored = 1;
  const set = (): void => {
    stored = xs[5];
  };
  set();
  return (stored ?? 100) + 1;
}
function main(): number {
  globals();
  captured(1);
  check(defaulted(), "7", 16);
  run = clearG;
  g = "a";
  if (g !== undefined) {
    call();
    check(g ?? "none", "none", 17);
  }
  check(missing([]), "101", 18);
  return failed;
}
