// result: 0
// A checked cast to an object type that names a type parameter (I-711,
// INT-459): a string, an array, a byte array or a function is of `{ length: T
// }` where its member is of the caller's `T`, and is none where it is not (the
// cast throws, O-40).
let failed = 0;
function check(id: number, actual: string, expected: string): void {
  if (actual !== expected) {
    console.log(`${id}: ${actual}`);
    if (failed === 0) {
      failed = id;
    }
  }
}
function attempt(f: () => unknown): string {
  try {
    return `${f()}`;
  } catch (e) {
    return e instanceof TypeError ? "TypeError" : `${e}`;
  }
}
type Sized<T> = { length: T; next?: Sized<T> };
function lengthOf<T>(t: unknown): T {
  return (t as { length: T }).length;
}
function aliased<T>(t: unknown): T {
  return (t as Sized<T>).length;
}
function maybe<T>(t: unknown): T | string {
  const v = t as { length: T } | null | undefined;
  return v === null ? "null" : v === undefined ? "undefined" : v.length;
}
function bytes<T, U>(t: unknown): string {
  const v = t as { length: T; byteLength?: U };
  return `${v.length} ${v.byteLength}`;
}
class Reader<T> {
  read(u: unknown): T {
    return (u as { length: T }).length;
  }
}
function parsed<T>(text: string): T {
  const v: { length: T } = JSON.parse(text);
  return v.length;
}
function kept<T>(t: unknown): boolean {
  const v: unknown = t as { length: T };
  return v === t;
}
// A getter runs where the program reads it, not at the cast.
class Counted {
  reads = 0;
  get length(): number {
    this.reads++;
    return this.reads;
  }
}
class Throwing {
  get length(): number {
    throw new Error("read");
  }
}
function unread<T>(t: unknown): string {
  const v = t as { length: T };
  return typeof v;
}
// A member that no string, array or function has, beside one that they have.
type Tagged<T> = { length: T; tag?: T; "a-b"?: T };
function tagged<T>(t: unknown): string {
  const v = t as Tagged<T>;
  return `${v.length} ${v.tag} ${v["a-b"]}`;
}
function weak<T>(t: unknown): string {
  return `${(t as { tag?: T }).tag}`;
}
// Members that a value has though its kind's interface declares none: a match
// array's own, and an element by its place.
function placed<T, U>(t: unknown): string {
  return `${(t as { length: T; next?: U; index?: U }).index}`;
}
function first<T, U>(t: unknown): string {
  return `${(t as { length: T; tag?: U; 0?: U })[0]}`;
}
function firstNumber<T>(t: unknown): string {
  return `${(t as { length: T; 0?: number })[0]}`;
}
// A type that takes an array whatever its type parameter is: the cast is one of
// the whole type.
function inner<T>(t: unknown): string {
  return `${(t as { length: number; 0?: { length: T } })[0]?.length}`;
}
function innerOf<T>(t: unknown): string {
  return typeof (t as { length: number; 0?: T })[0];
}
function through<T>(t: unknown): string {
  return innerOf<{ length: T }>(t);
}
function again<T>(t: { length: unknown }): T {
  return (t as { length: T }).length;
}
function reason(f: () => unknown): string {
  try {
    return `${f()}`;
  } catch (e) {
    return e instanceof TypeError ? e.message : `${e}`;
  }
}
let effects = 0;
function next(): unknown {
  effects++;
  return "abcd";
}
function once<T>(): T {
  return (next() as { length: T }).length;
}
function main(): number {
  check(1, attempt(() => lengthOf<number>("abc")), "3");
  check(2, attempt(() => lengthOf<number>([1, 2])), "2");
  check(3, attempt(() => lengthOf<number>(new Uint8Array(4))), "4");
  check(4, attempt(() => lengthOf<number>((a: number, b: number) => a + b)), "2");
  check(5, attempt(() => lengthOf<number>({ length: 5 })), "5");
  check(6, attempt(() => lengthOf<string>({ length: "q" })), "q");
  // No value of the type.
  check(7, attempt(() => lengthOf<string>("abc")), "TypeError");
  check(8, attempt(() => lengthOf<string>([1, 2])), "TypeError");
  check(9, attempt(() => lengthOf<string>(new Uint8Array(4))), "TypeError");
  check(10, attempt(() => lengthOf<string>(() => 1)), "TypeError");
  check(11, attempt(() => lengthOf<string>({ length: 5 })), "TypeError");
  check(12, attempt(() => lengthOf<number>(5)), "TypeError");
  check(13, attempt(() => lengthOf<number>({})), "TypeError");
  check(14, attempt(() => lengthOf<number>(null)), "TypeError");
  // A literal type of the member's own value.
  check(15, attempt(() => lengthOf<3>("abc")), "3");
  check(16, attempt(() => lengthOf<2>("abc")), "TypeError");
  // Beside `null` and `undefined`.
  check(17, [
    attempt(() => maybe<number>("abc")),
    attempt(() => maybe<number>(null)),
    attempt(() => maybe<number>(undefined)),
    attempt(() => maybe<string>("abc")),
  ].join(), "3,null,undefined,TypeError");
  // An optional member, and two type parameters.
  check(18, attempt(() => bytes<number, number>("ab")), "2 undefined");
  check(19, attempt(() => bytes<number, number>(new Uint8Array(2))), "2 2");
  check(20, attempt(() => bytes<number, string>(new Uint8Array(2))), "TypeError");
  check(21, attempt(() => aliased<number>("ab")), "2");
  check(22, attempt(() => aliased<number>({ length: 1, next: { length: 2 } })), "1");
  check(23, attempt(() => aliased<number>({ length: 1, next: { length: "s" } })), "TypeError");
  check(24, attempt(() => new Reader<number>().read("ab")), "2");
  check(25, attempt(() => new Reader<string>().read("ab")), "TypeError");
  check(26, attempt(() => parsed<number>("\"abcdef\"")), "6");
  check(27, attempt(() => parsed<number>("[1]")), "1");
  check(28, attempt(() => parsed<string>("[1]")), "TypeError");
  check(29, `${kept<number>("abc")} ${kept<number>([1])}`, "true true");
  const counted = new Counted();
  check(30, `${attempt(() => lengthOf<number>(counted))} ${counted.reads}`, "1 1");
  check(31, attempt(() => unread<number>(new Throwing())), "object");
  check(32, `${attempt(() => once<number>())} ${effects}`, "4 1");
  check(33, [
    attempt(() => tagged<number>("abc")),
    attempt(() => tagged<number>([1])),
    attempt(() => tagged<number>({ length: 1, tag: 2, "a-b": 3 })),
    attempt(() => tagged<number>({ length: 1, tag: "s" })),
    attempt(() => tagged<string>("abc")),
  ].join(), "3 undefined undefined,1 undefined undefined,1 2 3,TypeError,TypeError");
  // No member of the type: TypeScript relates no string to it (TS2559).
  check(34, [
    attempt(() => weak<number>({})),
    attempt(() => weak<number>({ tag: 1 })),
    attempt(() => weak<number>("abc")),
  ].join(), "undefined,1,TypeError");
  check(35, [
    attempt(() => again<number>([1, 2])),
    attempt(() => again<string>([1, 2])),
    attempt(() => again<string>({ length: "s" })),
  ].join(), "2,TypeError,s");
  const match: unknown = "xab".match(/a/);
  check(37, [
    attempt(() => placed<number, number>(match)),
    attempt(() => placed<number, string>(match)),
    attempt(() => placed<number, string>(["a"])),
    attempt(() => first<number, string>(["a"])),
    attempt(() => first<number, string>([1])),
    attempt(() => first<number, string>("b")),
    attempt(() => first<number, number>("b")),
    attempt(() => first<number, number>([])),
    attempt(() => firstNumber<number>([7])),
    attempt(() => firstNumber<number>(["7"])),
  ].join(), "1,TypeError,undefined,a,TypeError,b,TypeError,undefined,7,TypeError");
  check(38, [
    attempt(() => inner<number>(["abc"])),
    attempt(() => inner<number>([[1, 2]])),
    attempt(() => inner<number>("abc")),
    attempt(() => through<number>(["abc"])),
  ].join(), "3,2,1,string");
  // The error names the type as it is written.
  check(36, reason(() => lengthOf<number>(5)), "type mismatch: expected { length: T }, got number");
  return failed;
}
