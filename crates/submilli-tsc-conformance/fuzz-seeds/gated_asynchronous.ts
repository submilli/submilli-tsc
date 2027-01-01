// Async functions, generators and `using`, which the gate refuses.
async function load(url: string): Promise<number> {
  const response = await Promise.resolve({ ok: true, url });
  for await (const part of parts(3)) { if (part > 1) return part; }
  return response.ok ? 1 : 0;
}
async function* parts(n: number): AsyncGenerator<number, void, unknown> { for (let i = 0; i < n; i++) yield i; }
function* numbers(): Generator<number, string, boolean> {
  const goes = yield 1;
  if (goes) yield* [2, 3];
  return "end";
}
class Held implements Disposable { [Symbol.dispose](): void {} async close(): Promise<void> { await null; } }
function main(): number {
  using held = new Held();
  const all = [...numbers()];
  const later = async () => { await using other = null; return load("a"); };
  later().then((n) => n + 1, () => 0);
  return all.length;
}
