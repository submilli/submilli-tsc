// result: 0
// An element of a tuple that may be missing, read off the value of
// `Object.assign` (PRF-111, I-1359).
function each(t: [number, string] | undefined): string {
  const r = Object.assign({ z: 1 }, t);
  const a: number | undefined = r[0];
  const b: string | undefined = r[1];
  return String(a) + String(b) + r.z;
}
function optional(t: [number, string?] | null): string {
  const r = Object.assign({ z: 1 }, t);
  return String(r[0] ?? "u") + String(r[1] ?? "v");
}
function keyed(t: readonly [number, string] | undefined, i: number): string {
  const r = Object.assign({ z: 1 }, t);
  return String(r[i] ?? "u");
}
function beside(t: [number, string] | undefined): string {
  const r = Object.assign({ 0: 7 }, t);
  return String(r[0]) + String(r[1] ?? "v");
}
function tested(t: [number, string] | undefined): string {
  const r = Object.assign({ z: 1 }, t);
  if (r[1] !== undefined) {
    return r[1].toUpperCase();
  }
  return Object.keys(r).join();
}
function more(t: [number, string] | undefined, u: { q: number } | undefined): string {
  const r = Object.assign({ z: 1 }, t, u);
  return String(r[0] ?? "u") + String(r.q ?? "n") + r.z;
}
function main(): number {
  if (each([5, "a"]) + each(undefined) !== "5a1undefinedundefined1") return 1;
  if (optional([5]) + optional(null) + optional([1, "q"]) !== "5vuv1q") return 2;
  if (keyed([5, "a"], 1) + keyed(undefined, 0) !== "au") return 3;
  if (beside([5, "a"]) + beside(undefined) !== "5a7v") return 4;
  if (tested([5, "a"]) + tested(undefined) !== "Az") return 5;
  if (more([5, "a"], { q: 2 }) + more(undefined, undefined) !== "521un1") return 6;
  return 0;
}
