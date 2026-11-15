// A recursive function that tests, assigns and reads a parameter of its
// own: each call has its own parameter.
function f(n: number, v: string | number): number {
  if (n === 0) {
    v = 5;
    return 0;
  }
  if (typeof v === "string") {
    f(0, v);
    return v.length;
  }
  return -1;
}
function main(): string {
  return String(f(1, "ab"));
}
