// throws: RangeError: empty stack
// console: pushed 2
// A failing run of a generic class (INT-064): a generic method that
// throws, called at an instantiation after effects that ran, and the
// error reaching `main` through a subclass of a generic base.
class Stack<T> {
  items: T[] = [];
  push(t: T): this {
    this.items.push(t);
    return this;
  }
  pop(): T {
    const top = this.items.pop();
    if (top === undefined) {
      throw new RangeError("empty stack");
    }
    return top;
  }
}
class Numbers extends Stack<number> {
  drain(): number {
    let sum = 0;
    for (let i = 0; i < 3; i++) {
      sum += this.pop();
    }
    return sum;
  }
}
function main(): number {
  const s = new Numbers().push(1).push(2);
  console.log("pushed " + s.items.length);
  return s.drain();
}
