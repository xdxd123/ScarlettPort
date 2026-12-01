# Security

The launcher and the runtime download and run program files (launcher updates and vendor files from Microsoft, NVIDIA and AMD), so security reports matter here.

## Reporting a problem

Please do not post the details in a public issue.

1. Use GitHub's private report: on the repository page open **Security**, then **Report a vulnerability**.
2. If that button is not there, open an issue that says only that you have a security report, with no details, and ask for a private contact.

Say which version you used, what you did and what happened. A short way to reproduce it helps most.

## Checking a download

Only download from the [Releases](https://github.com/ZigZagBoi1/ScarlettPort/releases) page. Each release lists SHA-256 checksums, and from v0.5.6 every file has a signed GitHub build attestation: `gh attestation verify ScarlettPort.exe --repo ZigZagBoi1/ScarlettPort`. The files are not code-signed.
