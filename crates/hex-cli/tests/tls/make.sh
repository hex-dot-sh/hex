#!/usr/bin/env bash
# Makes the certificates of the `Tls` tests again (T122), with OpenSSL 3.4
# or later: a test CA, a certificate for localhost, 127.0.0.1 and ::1, the
# same expired, an intermediate with a certificate it signed, and an
# unrelated CA. All are valid until 2126 except `expired.pem`; the keys of
# the authorities are thrown away.
set -euo pipefail
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat > "$work/ext.cnf" <<'CNF'
[ca]
basicConstraints = critical, CA:TRUE
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash
[leaf]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = DNS:localhost, IP:127.0.0.1, IP:::1
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
[inter]
basicConstraints = critical, CA:TRUE, pathlen:0
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
CNF
key() { openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out "$1"; }
from=(-not_before 20200101000000Z -not_after 21260101000000Z)
key "$work/ca-key.pem"
key "$work/other-key.pem"
key "$work/inter-key.pem"
key server-key.pem
openssl req -new -x509 -key "$work/ca-key.pem" -subj "/O=Hex/CN=Hex Test CA" "${from[@]}" \
  -extensions ca -config "$work/ext.cnf" -set_serial 1 -out ca.pem
openssl req -new -x509 -key "$work/other-key.pem" -subj "/O=Other/CN=Other Test CA" "${from[@]}" \
  -extensions ca -config "$work/ext.cnf" -set_serial 2 -out other-ca.pem
openssl req -new -key server-key.pem -subj "/O=Hex/CN=localhost" -out "$work/server.csr"
openssl x509 -req -in "$work/server.csr" -CA ca.pem -CAkey "$work/ca-key.pem" -set_serial 0x1001 \
  "${from[@]}" -extfile "$work/ext.cnf" -extensions leaf -out server.pem
openssl x509 -req -in "$work/server.csr" -CA ca.pem -CAkey "$work/ca-key.pem" -set_serial 0x1002 \
  -not_before 20200101000000Z -not_after 20210101000000Z \
  -extfile "$work/ext.cnf" -extensions leaf -out expired.pem
openssl req -new -key "$work/inter-key.pem" -subj "/O=Hex/CN=Hex Test Intermediate" -out "$work/inter.csr"
openssl x509 -req -in "$work/inter.csr" -CA ca.pem -CAkey "$work/ca-key.pem" -set_serial 0x2001 \
  "${from[@]}" -extfile "$work/ext.cnf" -extensions inter -out inter.pem
openssl x509 -req -in "$work/server.csr" -CA inter.pem -CAkey "$work/inter-key.pem" -set_serial 0x3001 \
  "${from[@]}" -extfile "$work/ext.cnf" -extensions leaf -out chained.pem
