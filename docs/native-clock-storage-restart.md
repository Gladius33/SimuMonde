# Recovery after a write failure in the loopback clock owner

A loopback clock owner exits with a nonzero status after a command's
persistence returns an error. When possible, it first returns an HTTP 500
with the exact error code `clock_restart_required`. A dropped connection
does not keep the failed writer alive. The native client exits nonzero and
does not silently retry, reopen the clock or reset its state.

Correct the underlying storage failure, then independently inspect the
published clock and its exact receipt before relaunching the owner. If
the latest outcome could not be established, do not infer it from the
failed response or promote a temporary stage. Reuse an exact request key
only after reviewing the published receipt and the pause or advance
arguments the key represents. The limited saved receipt window matters.

The test disables the writer's destination while an actual private
loopback owner is alive. It proves that the previous published clock
remains exact, the failed writer cannot resume after storage is restored,
and an explicit new owner can replay one durable receipt and apply a
previously refused request once. This addresses the failure-handling part
of historical case 205 (M06-02/M07-01), not the legacy World format,
its journal contents, arbitrary storage failure modes or power-loss
recovery. No browser, module or external network service is required.
