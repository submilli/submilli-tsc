// result: 0
// A static inherited from a built-in's constructor, reached by the name of a
// class not declared yet (INT-132 (b)): JavaScript's `ReferenceError`, for a
// call and for a value, by name and by a key.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function text(run: () => unknown): string {
  try {
    run();
    return "none";
  } catch (error) {
    return error instanceof ReferenceError ? error.message : "other";
  }
}
function called(): string {
  return text(() => Day.from("2020-01-02"));
}
function read(): string {
  return text(() => Day.from);
}
function keyed(): string {
  return text(() => Day["fromJson"]("2020-01-02"));
}
function chosen(key: "from" | "fromJson"): string {
  return text(() => Day[key]);
}
function chosenCall(key: "from" | "fromJson"): string {
  return text(() => Day[key]("2020-01-02"));
}
function optional(): string {
  return text(() => Day?.from("2020-01-02").year);
}
function optionalCall(): string {
  return text(() => Day.from?.("2020-01-02"));
}
let ran = 0;
function argument(): string {
  ran++;
  return "2020-01-02";
}
function arguments_(): string {
  return text(() => Day.from(argument()));
}
const expected = "Cannot access 'Day' before initialization";
check(called() === expected, 1);
check(read() === expected, 2);
check(keyed() === expected, 3);
check(chosen("from") === expected && chosen("fromJson") === expected, 4);
check(chosenCall("from") === expected && chosenCall("fromJson") === expected, 5);
check(optional() === expected && optionalCall() === expected, 6);
check(arguments_() === expected && ran === 0, 7);
class Day extends Temporal.PlainDate {}
function main(): number {
  check(called() === "none" && read() === "none" && keyed() === "none", 8);
  check(chosen("from") === "none" && chosenCall("fromJson") === "none", 9);
  check(optional() === "none" && optionalCall() === "none", 10);
  check(arguments_() === "none" && ran === 1, 11);
  return failed;
}
