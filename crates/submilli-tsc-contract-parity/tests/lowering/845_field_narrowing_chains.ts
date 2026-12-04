// result: 0
// The operator's O-163 (row `field-redeclaration-narrowing`, INT-121) on a
// chain of classes, a generic base, an optional base field and the static
// form: the read of a field a subclass redeclares at a narrower type tests
// the value against the subclass's type, a value it excludes throwing a
// `TypeError` that names the field. Down a chain the test is against the
// topmost declaration's slot; through a generic base, at the instance's
// type, and a field of a type parameter at the instance's type argument
// where it is read; a static field read before its own initializer has
// run reads the base's value (JavaScript's), checked at the field's type
// (I-422).
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
function throwsNaming(read: () => unknown, field: string): boolean {
  try {
    read();
  } catch (e) {
    return (
      e instanceof TypeError &&
      e.message.startsWith("field `" + field + "` holds a value its declaration does not admit")
    );
  }
  return false;
}
class A {
  v: string | number | null = null;
  w(x: string | number | null): void {
    this.v = x;
  }
}
class B extends A {
  v: string | null = null;
}
class C extends B {
  v: string = "c";
}
class D extends C {}
class Box<T> {
  item: T | null = null;
  clear(): void {
    this.item = null;
  }
}
class Text extends Box<string> {
  item: string = "t";
}
class Held<T> extends Box<T> {
  constructor(public item: T) {
    super();
  }
}
class Either<T> {
  value: T | string;
  constructor(value: T | string) {
    this.value = value;
  }
  spoil(): void {
    this.value = "s";
  }
}
class Only<T> extends Either<T> {
  value: T;
  constructor(value: T) {
    super(value);
    this.value = value;
  }
}
class Maybe {
  name?: string;
  forget(): void {
    this.name = undefined;
  }
}
class Sure extends Maybe {
  name: string = "s";
}
class Wide {
  static s: number | string = "w";
  static t: number | string = 3;
}
class Narrow extends Wide {
  static early: string = Narrow.read();
  static fits: number = Narrow.readT() + 1;
  static s: number = 5;
  static t: number = 6;
  static readT(): number {
    return Narrow.t;
  }
  static read(): string {
    try {
      return String(Narrow.s);
    } catch (e) {
      return e instanceof TypeError && e.message.startsWith("field `s` holds a value")
        ? "checked"
        : "other";
    }
  }
}
function main(): number {
  const d = new D();
  check(d.v === "c", 1);
  d.w(5);
  check(throwsNaming(() => d.v, "v"), 2);
  const b: B = d;
  check(throwsNaming(() => b.v, "v"), 3);
  const a: A = d;
  check(a.v === 5, 4);
  d.w("again");
  check(d.v === "again", 5);
  const text = new Text();
  text.clear();
  check(throwsNaming(() => text.item, "item"), 6);
  const held = new Held<number>(3);
  check(held.item === 3, 7);
  const sure = new Sure();
  sure.forget();
  check(throwsNaming(() => sure.name, "name"), 8);
  check(Narrow.early === "checked" && Narrow.s === 5, 9);
  // `T` over `T | string`: tested at the instance's type where it is read.
  const only = new Only<number>(1);
  check(only.value === 1, 11);
  only.spoil();
  check(throwsNaming(() => only.value, "value"), 12);
  check(Narrow.fits === 4 && Narrow.t === 6 && Wide.s === "w", 10);
  return failed;
}
