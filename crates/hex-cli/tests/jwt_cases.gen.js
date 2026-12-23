// Makes `jwt_cases.node`: a key set and tokens from Node's `crypto`, with
// new keys each time, for `jwt_cases.hex` (D369).
//
//   node jwt_cases.gen.js > jwt_cases.node
const crypto = require("crypto");

const rsa = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
const ec = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" });
const ed = crypto.generateKeyPairSync("ed25519");
const jwk = (pair, more) => ({ ...pair.publicKey.export({ format: "jwk" }), ...more });
const sign = {
  RS256: (data) => crypto.sign("sha256", data, rsa.privateKey),
  ES256: (data) =>
    crypto.sign("sha256", data, { key: ec.privateKey, dsaEncoding: "ieee-p1363" }),
  EdDSA: (data) => crypto.sign(null, data, ed.privateKey),
};
const part = (value) => Buffer.from(JSON.stringify(value)).toString("base64url");
const claims = {
  iss: "https://issuer.example",
  aud: ["web", "api"],
  sub: "ada",
  exp: 2000000000,
  nbf: 1700000000.5,
  iat: 1700000000,
};
const token = (alg, kid) => {
  const signed = `${part({ alg, kid, typ: "JWT" })}.${part(claims)}`;
  return `${signed}.${sign[alg](Buffer.from(signed)).toString("base64url")}`;
};
const hello = Buffer.from("hello");
console.log(
  JSON.stringify(
    {
      jwks: JSON.stringify({
        keys: [
          jwk(rsa, { kid: "r", alg: "RS256", use: "sig" }),
          jwk(ec, { kid: "e" }),
          jwk(ed, { kid: "d", alg: "EdDSA" }),
          // Left out: a secret, a key for encryption, another algorithm.
          { kty: "oct", k: "AA", kid: "s" },
          jwk(rsa, { kid: "enc", use: "enc" }),
          jwk(rsa, { kid: "ps", alg: "PS256" }),
        ],
      }),
      rs256: token("RS256", "r"),
      es256: token("ES256", "e"),
      eddsa: token("EdDSA", "d"),
      privateKey: ec.privateKey.export({ type: "pkcs8", format: "der" }).toString("hex"),
      publicKey: ec.publicKey.export({ type: "spki", format: "der" }).subarray(-65).toString("hex"),
      der: crypto.sign("sha256", hello, ec.privateKey).toString("hex"),
    },
    null,
    2,
  ),
);
