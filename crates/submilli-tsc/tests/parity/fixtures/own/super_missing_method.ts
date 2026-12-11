// The runtime's `no method `{}` on the parent class` (P-0312): TS2339 on
// `super`, with the parent's methods.
class Base {
  greet(): string { return "hi"; }
}
class Child extends Base {
  hello(): string { return super.gret(); }
}
