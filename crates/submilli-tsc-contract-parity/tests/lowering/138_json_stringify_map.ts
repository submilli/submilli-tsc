// result: {}
// A `Map` has no enumerable property of its own: JavaScript's
// `JSON.stringify` writes `{}`. (The map comes from the runtime's own
// `submilli:url`, so node does not run this script.) Upstream defect, row
// `json-stringify-collections`: the back end writes the map's entries.
import { decodeQuery } from "submilli:url";
function main(): string {
  return JSON.stringify(decodeQuery("a=1&b=2"));
}
