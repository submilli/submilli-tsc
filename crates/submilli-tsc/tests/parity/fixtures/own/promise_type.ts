// The runtime's `Promise` is not supported (P-0370, P-0660).
function load(): Promise<number> {
  throw new Error("no");
}
const ready = Promise.resolve(1);
