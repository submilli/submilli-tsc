// result: true|true|true|true
// A class's `private` field and `private` parameter property are own
// properties in JavaScript: `in` and `JSON.stringify` see them (row
// `private-field-visibility`, SUB-2484, I-318: the back end hid them until
// `465e9495`, INT-091's re-pin). The keys' order is row `sorted-keys`'s, so
// the JSON is tested for the key alone.
class P {
  private secret = 1;
  pub = 2;
}
class Q {
  constructor(private hidden: number) {}
}
function main(): string {
  const p = new P();
  const q = new Q(3);
  return [
    "secret" in p,
    JSON.stringify(p).includes('"secret":1'),
    "hidden" in q,
    JSON.stringify(q) === '{"hidden":3}',
  ].join("|");
}
