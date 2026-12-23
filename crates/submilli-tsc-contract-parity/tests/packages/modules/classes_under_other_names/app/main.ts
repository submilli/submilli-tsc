// result: 2 2 30 6 3 true B A 7 7 x
import { Level, ALevel, next, high, S1, B1, "B#2" as B2, A, B, H, I, under, Holder } from "@t/lib";
import { L, mk } from "@t/mid";

function main(): string {
  const level: ALevel = next(Level.Low);
  const top: Level = high();
  const base: B2 = mk();
  const sub: S1 = new L();
  const other: B = new A().a();
  const h: I<number> = new H(7);
  const held: Holder<string> = { x: "x", g: new H("x") };
  return [
    level,
    top,
    base.get(),
    sub.up(B1.make()),
    B2.make().get(),
    base instanceof B1,
    new A().read(),
    other.read(),
    h.same().get(),
    under("a", h).get(),
    held.g.get(),
  ].join(" ");
}
