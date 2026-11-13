// result: 0
// Values held at a script's own interfaces and moved without a member
// read through them: a string at a property interface through a generic
// function, printed; an enum and an alias as type arguments.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Lengthy {
  readonly length: number;
}
enum Mode {
  On = "on",
  Off = "off",
}
type Maybe = string | null;
function id<T>(x: T): T {
  return x;
}
function keep(x: Lengthy): Lengthy {
  return x;
}
function main(): number {
  check(JSON.stringify(id<Lengthy>("abc")) === "\"abc\"", 1);
  check(String(keep("de")) === "de", 2);
  check(id<Mode>(Mode.Off) === "off", 3);
  check(String(id<Maybe>(null)) === "null", 4);
  check(String(id<Maybe>("m")) === "m", 5);
  return failed;
}
