// result: ["threw","k"]
// A cast of a getter's narrowed value to a primitive's type is checked
// against the type before the test (PRF-031, I-857; O-40): where JavaScript
// goes on with `null` typed `string`, the cast throws.
class C { n: number = 0; get g(): string | null { this.n = this.n + 1; return this.n % 2 === 1 ? "a" : null; } }
function cast(c: C): string { if (c.g !== null) { return c.g as string; } return "n"; }
function ok(c: C): string { if (c.n >= 0 && c.g !== null) { return c.g as string | null ?? "k"; } return "n"; }
function main(): string {
  let r = "none";
  try { r = cast(new C()); } catch (e) { r = "threw"; }
  return JSON.stringify([r, ok(new C())]);
}
