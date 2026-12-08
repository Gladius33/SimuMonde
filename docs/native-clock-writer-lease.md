# Cooperative writer ownership for the native clock CLI

The native `advance`, `script` and `script-atomic` commands share an
exclusive, nonblocking lease in the checkpoint's private directory.
Sequential scripts acquire before opening the clock and keep the lease for
the entire batch. Sequential scripts still publish each accepted row; use
the existing atomic script contract when the entire batch must publish
together. A competing writer gets an error without applying its request.
`status` and read-only inspections can still read published data. `init`
does not replace an existing checkpoint.

Use a private local filesystem providing reliable locks, and leave the
empty coordination file in place. The lease serializes cooperating
operations in one directory. It does not guard concurrent standalone
services or embedded writers that bypass the lease (including the existing
loopback owner). Do not combine them with a live CLI owner. It does not
make publication power-loss safe or recover an abandoned staging file.
This strengthens scoped checkpoint handling, not legacy World parity.
