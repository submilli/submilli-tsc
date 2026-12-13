// DIA-007 own fixture (P-0477, P-0478): a pattern and a read past the end
// of the shortest tuple of a union.
declare const either: [number] | [number, string];
const [first, second, third] = either;
const fourth = either[3];
