// result: 0
// An interface whose member holds an alias with a utility type applied
// inside its own definition, at type arguments no expression has: its
// runtime test meets the application inside itself.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
interface Box<T> {
  readonly length: number;
  v: Tree<T[]>;
}
type Tree<T> = { x: T; kids: Partial<Tree<T>>[] } | null;
function id<U>(x: U): U {
  return x;
}
function main(): number {
  const b = id<Box<string> | string>("abc");
  const c = id<Box<number> | null>(null);
  check(String(b) === "abc", 1);
  check(String(c) === "null", 2);
  return failed;
}
