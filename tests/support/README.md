# The private key here is not a secret

`test-only-not-secret.key.der` is public on purpose, and it protects nothing. If a secret scanner sent you here, it's a false positive: there is nothing to revoke or rotate.

- **What it's for.** The tests run a fake Obsidian over HTTPS on 127.0.0.1 (`obsidian.rs`), and an HTTPS server needs a key and certificate. Only test code loads them. They are not built into `pour`.
- **Where it came from.** It was generated for this folder. It isn't from Obsidian, the Local REST API plugin or anyone's machine, and it has never been used anywhere else.
- **What someone could do with it.** Nothing they couldn't do with a key they made themselves. Pour doesn't verify the certificate on its local connection to Obsidian, so this one gets no special trust.

Don't use it for anything else, and don't add the certificate to a trust store. If someone did, it still can't sign other certificates (`CA:FALSE`), and it only names 127.0.0.1.

To replace the pair, run this here:

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 36500 \
  -subj "/CN=pour tests only - key is public - do not trust" \
  -addext "subjectAltName=IP:127.0.0.1" -addext "basicConstraints=critical,CA:FALSE" \
  -addext "keyUsage=critical,digitalSignature" -addext "extendedKeyUsage=serverAuth" \
  -outform DER -out test-only-not-secret.cert.der -keyout key.pem
openssl pkcs8 -topk8 -nocrypt -in key.pem -outform DER -out test-only-not-secret.key.der
rm key.pem
```
