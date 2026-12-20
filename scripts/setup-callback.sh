#!/bin/bash
# Trust a single self-signed TLS leaf for 127.0.0.1 in the current user's login keychain.
set -euo pipefail
umask 077
dir="$HOME/.config/momoni/loopback"
mkdir -p "$dir"
cd "$dir"
if [[ ! -f server.der ]]; then
    stage=$(mktemp -d "$dir/setup.XXXXXX")
    trap 'rm -rf "$stage"' EXIT
    cat > "$stage/openssl.cnf" <<'CONFIG'
[req]
prompt = no
distinguished_name = subject
x509_extensions = extensions
[subject]
CN = Momoni local return
[extensions]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = IP:127.0.0.1
CONFIG
    openssl req -new -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 365 -sha256 \
        -config "$stage/openssl.cnf" -keyout "$stage/leaf.key" -outform DER -out "$stage/server.der"
    openssl pkcs8 -topk8 -nocrypt -in "$stage/leaf.key" -outform DER -out "$stage/key.der"
    mv "$stage/key.der" "$stage/server.der" .
fi
test -s key.der
security add-trusted-cert -r trustRoot -p ssl -k "$HOME/Library/Keychains/login.keychain-db" "$dir/server.der"
security verify-cert -c "$dir/server.der" -p ssl -s 127.0.0.1
