// result: a1,1aa1,a0/b1,a0/b1
// A key of a type parameter's object beside a number: its lowered type is no
// primitive's, so it is not held to one (PRF-034).
function keys<T extends object>(o: T): string {
  let s = "";
  for (const k in o) {
    s += k + 1;
  }
  return s;
}
function around<T extends object>(o: T): string {
  let s = "";
  for (const k in o) {
    s = s + k + 1;
    s = 1 + k + s;
  }
  return s;
}
class Box<T extends object> {
  o: T;
  constructor(o: T) {
    this.o = o;
  }
  parts(): string {
    const parts: string[] = [];
    for (const key in this.o) {
      parts.push(key + parts.length);
    }
    return parts.join("/");
  }
}
function indexed<T extends object>(ks: Extract<keyof T, string>[]): string {
  return ks.map((k, i) => k + i).join("/");
}
function main(): string {
  return [
    keys({ a: 1 }),
    around({ a: 1 }),
    new Box({ a: 1, b: 2 }).parts(),
    indexed<{ a: 1; b: 2 }>(["a", "b"]),
  ].join();
}
