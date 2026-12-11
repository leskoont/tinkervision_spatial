# Security

This is development software with access to a camera and, when explicitly armed, the Windows mouse. Keep the HTTP service on loopback and use authenticated SSH transport. Do not expose it directly to an untrusted network.

Do not publish credentials, camera recordings or exploitable details in a public issue. Use GitHub private vulnerability reporting if enabled; otherwise contact [the maintainer](https://github.com/leskoont) privately to agree on a reporting channel.

If a credential is accidentally disclosed, revoke or rotate it. Rewriting Git history does not revoke credentials or remove copies already obtained by others.
