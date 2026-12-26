// Writes tests/fixtures/urlsearchparams.tsv: what Node's URLSearchParams (the
// WHATWG URL standard's reference behaviour) makes of generated forms.
//
//   node tests/fixtures/capture/urlsearchparams.mjs > tests/fixtures/urlsearchparams.tsv
//
// Lines are tab-separated, strings are hex of their UTF-8 bytes:
//   parse      <input>  <name> <value> <name> <value> ...
//   serialize  <name>   <value>  <output as plain text>
//
// The inputs to parse are ASCII, with everything else escaped, which is what a
// browser sends. Node gets a character beyond ASCII wrong when it stands next
// to an escape in the same input ("%41✓" comes out as "A\x13").

let seed = 0x9e3779b9;
function random(n) {
  // xorshift32, so the file is the same on every run
  seed ^= seed << 13; seed >>>= 0;
  seed ^= seed >>> 17;
  seed ^= seed << 5; seed >>>= 0;
  return seed % n;
}
const pick = (items) => items[random(items.length)];
const hex = (s) => Buffer.from(s, "utf8").toString("hex");

const pieces = [
  "a", "b", "Z", "0", "9", "&", "&", "=", "=", "+", "%", "%2", "%20", "%26", "%3D", "%2B",
  "%41", "%c3%a9", "%C3%A9", "%E2%9C%93", "%FF", "%C3", "%zz", "%%", " ", "é", "✓", "𝄞",
  "*", "-", ".", "_", "~", "!", "'", "(", ")", "/", "?", "#", ";", ":", "@", "$", ",", "\"",
  "<", ">", "\\", "^", "`", "{", "|", "}", "[", "]", "\t", "\n", "\r", "\0",
];

const ascii = pieces.filter((p) => /^[\x00-\x7f]*$/.test(p));
const lines = [];
for (let i = 0; i < 600; i++) {
  let input = "";
  for (let n = random(12); n > 0; n--) input += pick(ascii);
  if (input.startsWith("?")) continue; // URLSearchParams drops a leading "?"
  const fields = ["parse", hex(input)];
  for (const [name, value] of new URLSearchParams(input)) fields.push(hex(name), hex(value));
  lines.push(fields.join("\t"));
}
const plain = pieces.filter((p) => !p.startsWith("%") || p === "%");
for (let i = 0; i < 400; i++) {
  let name = "", value = "";
  for (let n = random(5); n > 0; n--) name += pick(plain);
  for (let n = random(8); n > 0; n--) value += pick(plain);
  lines.push(["serialize", hex(name), hex(value), new URLSearchParams([[name, value]]).toString()].join("\t"));
}
process.stdout.write(lines.join("\n") + "\n");
