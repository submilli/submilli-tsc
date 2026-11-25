// result: 0
// A dispatched call of a field's function passes the receiver it was read
// off as `this` (INT-054, CD-020 (b), I-271): the dispatch holds the
// receiver (`#member_n`) and the field's function (`#callee_n`, read
// before the arguments), and calls the held function with the held
// receiver (`CallClosure.receiver`). A built-in method an array holds at
// an object type runs on the array, as JavaScript runs it; a function held
// at an interface with a call signature is called as that signature's
// function, with the receiver.
interface AtFn {
  (i: number): unknown;
}
interface AtFnWithLength {
  (i: number): unknown;
  readonly length: number;
}
type At = { at: (i: number) => unknown };
type OptionalAt = { at?: (i: number) => unknown };
type Slicer = { slice?: (a: number) => unknown };
type Joiner = { join?: (s: string) => string };
let failed = 0;
let log = "";
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function optional(x: string | OptionalAt): string {
  if (x.at) {
    return String(x.at(0));
  }
  return "none";
}
function asserted(x: string | OptionalAt): string {
  return String(x.at!(0));
}
function required(x: string | At): string {
  return String(x.at(1));
}
function generic<T extends string | At>(x: T): string {
  return String(x.at(1));
}
function slicer(x: string | Slicer): string {
  return x.slice ? String(x.slice(1)) : "none";
}
function joiner(x: number | Joiner): string {
  if (typeof x === "number") {
    return "n";
  }
  return x.join ? x.join("-") : "none";
}
function viaSignature(x: string | { at: AtFn }): string {
  return String(x.at(0));
}
function viaSignatureOptional(x: string | { at?: AtFn }): string {
  return x.at ? String(x.at(0)) : "none";
}
function viaSignatureAsserted(x: string | { at?: AtFn }): string {
  return String(x.at!(0));
}
function viaSignatureWithLength(x: string | { at: AtFnWithLength }): string {
  return String(x.at(0));
}
function viaBound<T extends { at: AtFn }>(x: T): string {
  return String(x.at(1));
}
function oneObject(x: { at: AtFn }): string {
  return String(x.at(1));
}
function ordered(x: string | At, arg: () => number): string {
  return String(x.at(arg()));
}
function receiver(x: string | At): string | At {
  log = log + "r";
  return x;
}
function main(): number {
  const arr: OptionalAt = [5, 6];
  check(optional("ab") + optional(arr) + optional({}) === "a5none", 1);
  check(asserted("ab") + asserted(arr) === "a5", 2);
  const pair: At = [5, 6];
  check(required("xy") + required(pair) === "y6", 3);
  check(generic("xy") + generic(pair) === "y6", 4);
  const three: Slicer = [1, 2, 3];
  check(slicer("abc") + "|" + slicer(three) + "|" + slicer({}) === "bc|2,3|none", 5);
  const numbers: Joiner = [1, 2, 3];
  check(joiner(1) + joiner(numbers) + joiner({}) === "n1-2-3none", 6);
  const held: { at: AtFn } = [5, 6];
  check(viaSignature("ab") + viaSignature(held) === "a5", 7);
  const maybe: { at?: AtFn } = [5, 6];
  check(viaSignatureOptional("ab") + viaSignatureOptional(maybe) + viaSignatureOptional({}) === "a5none", 8);
  check(viaSignatureAsserted("ab") + viaSignatureAsserted(maybe) === "a5", 9);
  const withLength: { at: AtFnWithLength } = [5, 6];
  check(viaSignatureWithLength("ab") + viaSignatureWithLength(withLength) === "a5", 10);
  check(viaBound("xy") + viaBound(held) === "y6", 11);
  check(oneObject(held) === "6", 12);
  // The receiver first, then the field's function, then the arguments;
  // an argument that replaces the field leaves the call as it was read.
  const argument = (): number => {
    log = log + "a";
    return 1;
  };
  check(ordered(receiver(pair), argument) === "6" && log === "ra", 13);
  // (Of an object of the script's: a write onto an array's prototype
  // method is SUB-2357's.)
  const replaced: At = { at: (i: number) => i + 5 };
  const r = ordered(replaced, () => {
    replaced.at = (i: number) => 100 + i;
    return 1;
  });
  check(r === "6" && String(replaced.at(0)) === "100", 14);
  // A function that reads no `this` is called as before.
  check(required("qr") + required({ at: (i: number) => i + 40 }) === "r41", 15);
  return failed;
}
