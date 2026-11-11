// result: 0
// console: held
// console: passed 2
// console: returned
// Values of the global scope's interfaces held in globals, locals and
// parameters, passed, returned and, where they have a call signature,
// called.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok && failed === 0) {
    failed = id;
  }
}
const out = console;
let numbers = Number;
function say(to: Console, text: string, n: number): void {
  to.log(text, n);
}
function logger(): Console {
  return out;
}
function whole(with_: NumberConstructor, n: number): boolean {
  return with_.isInteger(n);
}
function text(of: StringConstructor, value: number): string {
  return of(value);
}
function main(): number {
  const strings = String;
  check(strings(12) === "12", 6);
  check(text(String, 7) === "7", 7);
  check(numbers("2.5") === 2.5, 8);
  out.log("held");
  say(console, "passed", 2);
  const local = logger();
  local.log("returned");
  check(numbers.isInteger(4), 1);
  check(whole(numbers, 4), 2);
  check(!whole(Number, 4.5), 3);
  numbers = Number;
  check(numbers.MAX_SAFE_INTEGER === 9007199254740991, 4);
  check(numbers.parseFloat("2.5") === 2.5, 5);
  return failed;
}
