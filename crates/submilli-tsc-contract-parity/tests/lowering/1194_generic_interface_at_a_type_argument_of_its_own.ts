// result: 1
// A generic interface whose member names it at a type argument that holds a
// field no other code names (`q`): the back end's validator of `A<string>` asks
// for the field's name, which its collection of names lacked before
// `submilli-engine` 0.6.8 (I-1467, SUB-2858).
interface A<V> {
  v: number;
  n?: A<{ q: number }>;
}
function f(a: A<string>): number {
  return a.v;
}
function main(): number {
  return f({ v: 1 });
}
