// result: 0
// A class whose field holds an instance of itself or `null` (INT-024,
// D-414): a method that returns a new instance, recursion through `this`,
// a read narrowed by a truthiness test and optional chains of instances.
let failed = 0;
function check(ok: boolean, id: number): void {
  if (!ok) {
    console.log(id);
    if (failed === 0) {
      failed = id;
    }
  }
}
class Node2 {
  next: Node2 | null = null;
  constructor(public value: number) {}
  append(v: number): Node2 { const n = new Node2(v); this.next = n; return n; }
  sum(): number { return this.value + (this.next === null ? 0 : this.next.sum()); }
}
function main(): number {
  const head = new Node2(1);
  head.append(2).append(3);
  check(head.sum() === 6, 1);
  let c: Node2 | null = head.next;
  if (c) { check(c.value === 2, 2); }
  check(head.next?.next?.value === 3, 3);
  check(head.next?.next?.next?.value === undefined, 4);
  return failed;
}
