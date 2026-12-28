// result: 0
// A value with a setter alone given to functions of the program (PRF-145,
// I-1734): what may be another value that has the property, and what reads
// none, is TypeScript's.
class W {
  v = 1;
  set w(n: number) {
    this.v = n;
  }
}
class X extends W {
  override get w(): number {
    return 9;
  }
  override set w(n: number) {
    this.v = n;
  }
}
class Box<T> {
  constructor(readonly value: T) {}
  at<K extends keyof T>(k: K): T[K] {
    return this.value[k];
  }
}
class Store<T> {
  private held: Partial<T> = {};
  set<K extends keyof T>(k: K, v: T[K]): void {
    this.held[k] = v;
  }
  get<K extends keyof T>(k: K): T[K] | undefined {
    return this.held[k];
  }
}
class Open {
  view: Readonly<W> = ro(new W());
}
class Base {
  made(): Readonly<W> {
    return ro(new W());
  }
}
class Below extends Base {
  override made(): Readonly<W> {
    return { v: 1, w: 2 };
  }
}
function ro<T>(x: T): Readonly<T> {
  return x;
}
function id<T>(x: T): T {
  return x;
}
function pick<T>(x: T, p: Readonly<T>): Readonly<T> {
  return p;
}
function either<T>(x: T, p: Readonly<T>, c: boolean): Readonly<T> {
  const r = c ? p : x;
  return ro(r);
}
function held<T>(x: T, p: Readonly<T>, c: boolean): Readonly<T> {
  return { b: c ? p : x }.b;
}
function boxed<T>(x: T, p: Readonly<T>, c: boolean): Readonly<T> {
  return new Box(c ? p : x).value;
}
function run<T>(x: T, f: (x: T) => Readonly<T>): Readonly<T> {
  return f(x);
}
function or<T>(x: T, p?: Readonly<T>): Readonly<T> {
  return p ?? x;
}
function part<T>(x: T, p: Partial<T>): Readonly<T> {
  return x;
}
function both<A extends object, B>(a: A, b: B): A & B {
  return Object.assign(a, b);
}
function open<T>(x: T): { value: Readonly<T> } {
  return { value: x };
}
function nobody(): { v: number; w: number } | null {
  return null;
}
function main(): number {
  const o = new W();
  const plain: Readonly<W> = { v: 1, w: 2 };
  if (pick(o, plain).w !== 2) return 1;
  if (either<W>(o, plain, true).w !== 2) return 2;
  if (held<W>(o, plain, true).w !== 2) return 3;
  if (boxed<W>(o, plain, true).w !== 2) return 4;
  if (run<W>(o, () => plain).w !== 2) return 5;
  if (or<W>(o, plain).w !== 2) return 6;
  if (part(new X(), {}).w !== 9 || new Box(new X()).at("w") !== 9) return 7;
  const store = new Store<W>();
  store.set("w", 3);
  if (store.get("w") !== 3) return 8;
  const h = open(o);
  h.value = plain;
  if (h.value.w !== 2) return 9;
  const kept = new Open();
  kept.view = plain;
  if (kept.view.w !== 2) return 10;
  const b: Base = new Below();
  if (b.made().w !== 2) return 11;
  const r = part(o, {});
  if (r instanceof X) return r.w;
  if (r.v !== 1) return 12;
  const both1 = both(new W(), { w: 3 });
  both1.w = 5;
  if (both1.v !== 5) return 13;
  // The right side of a `??` is of no type of the left's.
  const beside = nobody() ?? ro(o);
  if (beside.v !== 1) return 14;
  const xs: Readonly<W>[] = [ro(o)];
  xs[0] = plain;
  for (const x of xs) if (x.w !== 2) return 15;
  return id(part(o, {})).v - 1;
}
