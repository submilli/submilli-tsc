// result: 0
// What a base's static member reads of its `this` where that is a subclass,
// which has its own `name` and `length` (INT-098, I-661, D-1781): the
// subclass's own at a type that takes it, and a `TypeError` where the run
// meets one at a type that does not (JavaScript calls a string), which
// leaves the member as it is for the class that declares the static.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class A {
  static name: string | undefined = undefined;
  static length: number | null = null;
  static text(): string { return this.name ?? "none"; }
  static upper(): string {
    if (this.name !== undefined) {
      return this.name.toUpperCase();
    }
    return "none";
  }
  static size(): number { return this.length === null ? -1 : this.length; }
}
class Below extends A {
  constructor(public n: number) { super(); }
}
class N {
  static name: unknown = 3;
  static kind(): string { return typeof this.name; }
}
class M extends N {}
class F {
  static name(): string { return "f"; }
  static call(run: boolean): string { return run ? this.name() : "no"; }
}
class G extends F {}
class One {
  static name = 1;
  static next(): number { return this.name + 1; }
}
class Two extends One {}
function thrown(f: () => unknown): boolean {
  try {
    f();
    return false;
  } catch (e) {
    return e instanceof TypeError;
  }
}
function main(): number {
  check(A.text() === "none" && Below.text() === "Below", 1);
  check(A.upper() === "none" && Below.upper() === "BELOW", 2);
  check(A.size() === -1 && Below.size() === 1, 3);
  check((Below.name ?? "x") === "Below" && (Below.length ?? 9) === 1, 4);
  check(N.kind() === "number" && M.kind() === "string" && M.name === "M", 5);
  check(F.call(true) === "f" && G.call(false) === "no", 6);
  check(thrown(() => G.call(true)), 7);
  check(One.next() === 2 && thrown(() => Two.next()), 8);
  return failed;
}
