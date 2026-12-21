// result: 0
// Variables that functions assign, read where TypeScript narrowed them
// (INT-006): a global filled on its first use, a counter, a flag a
// function sets, and a read after a call that assigns the variable again.
// Each read is the value the variable holds, as in JavaScript. Since
// PRF-005 (rows `narrowing-across-calls`, O-127, and
// `narrowing-across-own-calls`, O-132) a read after a call that assigns
// the variable has the declared type, so the script narrows a `const`
// read of the variable instead, which keeps the value the check saw.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
let cache: string | null = null;
function cached(): string {
  if (cache === null) {
    cache = "v";
  }
  return cache;
}
let count: number | undefined = undefined;
function next(): number {
  if (count === undefined) {
    count = 0;
  }
  count = count + 1;
  return count;
}
let failed_flag = false;
function fail(): void {
  failed_flag = true;
}
fail();
const seen = failed_flag ? 1 : 0;
let done = false;
function finish(): void {
  done = true;
}
function finished(): number {
  done = false;
  finish();
  if (done) {
    return 1;
  }
  return 0;
}
let level: number | null = 4;
function bump(): void {
  level = 10;
}
function bumped(): number {
  const read = level;
  if (read !== null) {
    bump();
    return read + 1;
  }
  return -1;
}
let letter: "a" | "b" = "a";
function flip(): void {
  letter = "b";
}
function flipped(): string {
  const read = letter;
  if (read === "a") {
    flip();
    const a: "a" = read;
    return a;
  }
  return "?";
}
function main(): number {
  check(cached() === "v", 1);
  check(cached() === "v", 2);
  check(next() === 1, 3);
  check(next() === 2, 4);
  check(next() === 3, 5);
  check(seen === 1, 6);
  check(finished() === 1, 7);
  check(bumped() === 5, 8);
  check(flipped() === "a", 9);
  return failed;
}
