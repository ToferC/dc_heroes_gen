# Test fixtures

`test_oidc_key.pem` is an RSA key generated only for `tests/google.rs`, where a fake identity provider signs ID tokens with it. It protects nothing; never use it outside tests.
