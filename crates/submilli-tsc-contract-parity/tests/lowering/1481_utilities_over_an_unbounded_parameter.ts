// result: xx1-+7; x1x1true; x7nonenf; x7; xy; x0; x1x; xempty
// A utility type over a type parameter of no bound, or of another's of none,
// beside an object type (`Readonly<T & Foo>`): read as one bounded by
// `unknown` (I-2937, INT-158).
interface Foo { foo: string; n: number; opt?: string; f: () => number; }
type Mine<X> = { readonly [K in keyof X]: X[K] };
type Opt<X> = { [K in keyof X]?: X[K] };
const foo: Foo & { extra: number } = { foo: "x", n: 1, f: () => 7, extra: 2 };
class Component<P> { constructor(readonly props: Readonly<{ children?: number } & P>) {} }
class Derived<T> extends Component<T & Foo> {
  read(): string { const { foo, n } = this.props; return `${this.props.foo}${foo}${n}${this.props.opt ?? "-"}${this.props.children ?? "+"}`; }
  call(): number { return this.props.f(); }
}
function form1(): string { const d = new Derived<{ extra: number }>({ foo: "x", n: 1, f: () => 7, extra: 2 }); return d.read() + String(d.call()); }
function readonly_<T>(p: Readonly<T & Foo>): string { const k = "foo"; return `${p.foo}${p["n"]}${p[k]}${p.foo.length}${"foo" in p}`; }
function form2(): string { return readonly_(foo); }
function partial<T>(p: Partial<T & Foo>): string { return `${p.foo ?? "none"}${p.f?.() ?? "nf"}`; }
function form3(): string { return partial<{ extra: number }>({ foo: "x", f: () => 7 }) + partial<{ extra: number }>({ extra: 1 }); }
function required<T>(p: Required<Foo & T>): string { return p.foo + String(p.f()); }
function form4(): string { return required<{ extra: number }>({ ...foo, opt: "o" }); }
function mine<T>(p: Mine<T & Foo>, q: Opt<Foo & T>): string { return p.foo + (q.foo ?? "none"); }
function form5(): string { return mine<{ extra: number }>(foo, { foo: "y" }); }
function chained<U, T extends U>(p: Readonly<T & Foo>, q: Readonly<Partial<U & Foo>>): string { return p.foo + String(q.n ?? 0); }
function form6(): string { return chained<{ extra: number }, { extra: number }>(foo, {}); }
function rest<T>(p: Readonly<T & Foo>): string { const { foo, ...others } = p; const copy = { ...p }; return foo + String(others.n) + copy.foo; }
function form7(): string { return rest(foo); }
class Box<T> { constructor(private readonly held: Readonly<Partial<T & Foo>>) {} get text(): string { return this.held.foo ?? "empty"; } }
function form8(): string { return new Box<{ extra: number }>(foo).text + new Box<{ extra: number }>({}).text; }
function main(): string {
  return [form1(), form2(), form3(), form4(), form5(), form6(), form7(), form8()].join("; ");
}
