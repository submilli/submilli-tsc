// `JSON.stringify` takes 1 to 3 arguments, its space a number or a string;
// `JSON.parse` takes one string.
const none = JSON.stringify();
const spaced = JSON.stringify(1, null, true);
const unparsed = JSON.parse();
const parsed = JSON.parse(1);
