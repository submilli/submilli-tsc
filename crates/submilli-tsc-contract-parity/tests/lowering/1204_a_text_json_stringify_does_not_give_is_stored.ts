// result: none none 0 none | "a" "a" 3 "a"
// `JSON.stringify` of a value that has no JSON text, stored into a module-level
// binding, a field and a parameter whose types name `undefined`, and checked
// there (I-1017).
let S: string | undefined = "";
class Box {
  text: string | undefined = "";
}
function show(v: string | undefined): string {
  return v === undefined ? "none" : v;
}
function parameter(v: unknown, p: string | undefined): string {
  p = JSON.stringify(v);
  return p ?? "none";
}
function stored(v: unknown): string {
  S = JSON.stringify(v);
  const box = new Box();
  box.text = JSON.stringify(v);
  return [show(S), box.text ?? "none", (S ?? "").length, parameter(v, "")].join(" ");
}
function main(): string {
  return stored(undefined) + " | " + stored("a");
}
