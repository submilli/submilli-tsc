// throws: TypeError
// trusts its guards: it tells no truth, as JavaScript shows
// A guard that tells no truth (INT-065): `this.greet()` of an instance of
// a class that has no `greet`, which JavaScript calls as `undefined`.
interface Greeter {
  greet(): string;
}
class C {
  isGreeter(): this is Greeter {
    return true;
  }
  call(): string {
    if (this.isGreeter()) {
      return this.greet();
    }
    return "none";
  }
}
class D extends C {
  greet(): string {
    return "hi";
  }
}
function main(): number {
  return new D().call().length + new C().call().length;
}
