// Signs release files in minisign format and writes the update manifest.
//
//   node scripts/release-sign.mjs keygen
//   MARDIQ_SIGNING_KEY=... node scripts/release-sign.mjs <version> <mardiq.exe> [more files]
//
// The key is base64 of an 8-byte key id followed by the 32-byte Ed25519 seed. It never belongs in
// the repository. The matching public key is embedded in src/update.rs.
import { createHash, createPrivateKey, createPublicKey, randomBytes, sign } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { basename, dirname, join } from "node:path";

const REPOSITORY = "rihokirss/Mardiq";
const PKCS8 = Buffer.from("302e020100300506032b657004220420", "hex");

function keys(secret) {
  const raw = Buffer.from(secret.trim(), "base64");
  if (raw.length !== 40) throw new Error("MARDIQ_SIGNING_KEY must hold a key id and a 32-byte seed");
  const id = raw.subarray(0, 8);
  const key = createPrivateKey({ key: Buffer.concat([PKCS8, raw.subarray(8)]), format: "der", type: "pkcs8" });
  const publicKey = createPublicKey(key).export({ format: "der", type: "spki" }).subarray(-32);
  return { id, key, public: Buffer.concat([Buffer.from("Ed"), id, publicKey]).toString("base64") };
}

// The trusted comment is covered by the second signature, so a file signed for one version
// cannot be offered as another, and the installer cannot stand in for the application.
function signature({ id, key }, data, comment) {
  const digest = createHash("blake2b512").update(data).digest();
  const body = sign(null, digest, key);
  const global = sign(null, Buffer.concat([body, Buffer.from(comment)]), key);
  return [
    "untrusted comment: Mardiq release signature",
    Buffer.concat([Buffer.from("ED"), id, body]).toString("base64"),
    `trusted comment: ${comment}`,
    global.toString("base64"),
    "",
  ].join("\n");
}

const [command, ...files] = process.argv.slice(2);
if (command === "keygen") {
  const secret = Buffer.concat([randomBytes(8), randomBytes(32)]).toString("base64");
  console.log(JSON.stringify({ secret, public: keys(secret).public }));
} else {
  if (!/^\d+\.\d+\.\d+$/.test(command ?? "") || !files.length) {
    throw new Error("Usage: release-sign.mjs <version> <mardiq.exe> [more files]");
  }
  if (!process.env.MARDIQ_SIGNING_KEY) throw new Error("MARDIQ_SIGNING_KEY is not set");
  const pair = keys(process.env.MARDIQ_SIGNING_KEY);
  let manifest;
  for (const file of files) {
    const name = basename(file);
    const text = signature(pair, await readFile(file), `version:${command} file:${name}`);
    await writeFile(`${file}.minisig`, text);
    // The first file is the application the updater installs.
    manifest ??= {
      version: command,
      url: `https://github.com/${REPOSITORY}/releases/download/v${command}/${name}`,
      signature: text,
    };
  }
  await writeFile(join(dirname(files[0]), "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  console.log(`Signed ${files.length} file(s) for ${command} with key ${pair.public}`);
}
