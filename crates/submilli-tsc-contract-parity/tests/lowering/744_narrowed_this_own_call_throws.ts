// throws: TypeError
// trusts its guards: it tells no truth, as JavaScript shows
// The call of a guard's member on an instance whose class does not declare
// it and that holds no own property of the name (INT-075, D-499): the
// function the property holds is called, and where it holds none,
// JavaScript throws a `TypeError` (a guard that lies reaches it).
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
    return "no";
  }
}
class D extends C {
  greet(): string {
    return "d";
  }
}
function main(): string {
  return new D().call() + new C().call();
}
