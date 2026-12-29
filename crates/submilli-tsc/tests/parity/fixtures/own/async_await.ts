// DIA-004 own fixture (P-0142, P-0219, P-0220, P-0330): `async`, `await` and
// `for await`, where the feature is off.
async function load(id: number): Promise<string> {
  const text = await fetchText(id);
  return text;
}
function fetchText(id: number): string {
  return `${id}`;
}
async function each(rows: string[]): Promise<void> {
  for await (const row of rows) {
    console.log(row);
  }
}
load(1);
each([]);
