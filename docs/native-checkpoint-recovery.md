# Inspecting an interrupted native checkpoint write

After the writer has stopped, inspect the committed destination and one
explicit candidate from the same **private, local** checkpoint directory:

```sh
simumonde-clock recovery-check clock.chk .simumonde-stage-1234-0
```

This reports the two checkpoint envelopes independently as `valid-envelope`,
`invalid-envelope`, `missing`, `not-regular-file`, or `unreadable`. The output
does not include state bytes or receipt contents. An inspection report is not
a grant to resume: use normal `simumonde-clock status clock.chk` to validate
the committed file as a clock, then resume only that file. A missing or
invalid destination stays missing or invalid even if the staged envelope
looks complete. The command never searches directories, removes or promotes
files, or resets a clock. Staging names do not prove which destination a file
was intended for; the operator supplies the candidate.

The inspection validates framing and receipt structure, including the CRC of
V2 envelopes; older V1 envelopes have no checksum. It cannot confirm
application-specific contents, detect tampering by a cooperating writer, or
qualify failures during power loss. The exercised interruption case is a
writer process killed after writing the new header and before publication.
