// result: 11 5 1 3 7 x|1 9 7 o 8
import { make, over, point } from "@test/lib";
import { bumped } from "@test/mid";

function main(): string {
  const v = bumped();
  const key = "count";
  const fresh = make();
  const p = point();
  p.y = p.y + 1;
  p["z"] = 4;
  let names = "";
  for (const name in p) {
    if (name === "x") {
      names = names + name;
    }
  }
  const first = `${v[key]} ${v.extra} ${fresh["count"]} ${p.y} ${p.y + p.z} ${names}`;
  // A declared member read and written by its key, and a field an
  // interface inherits from a class.
  const before = p["x"];
  p["x"] = 9;
  const o = over();
  o["x"] = o["x"] + 1;
  return `${first}|${before} ${p.x} ${over()["x"]} ${o["label"]} ${o.x}`;
}
