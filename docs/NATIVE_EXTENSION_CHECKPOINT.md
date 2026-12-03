# Native extension checkpoints

`simumonde_core::extension_checkpoint` stores a complete, explicitly
registered set of extension sections. This is a library boundary, not
a plug-in loader, dynamic executable format, or legacy save migration.
Each extension supplies a stable lowercase ASCII namespace, a nonzero
schema version, a payload bound, and a pure validator. If an incompatible
schema changes, register a new version and perform any migration outside
this boundary; reading a checkpoint does not silently migrate it.

Namespaces are dot-separated, with each segment starting with a
lowercase letter and containing only lowercase ASCII letters, digits
and hyphens. A manifest and the committed section set must name each
extension exactly once. Unknown or absent sections, mismatched versions,
bad format and noncanonical order are errors. Input order is not
meaningful; native serialization sorts by namespace. Limits: 32
sections, 63 bytes per namespace, 256 KiB for one section and 1 MiB
including all section framing. Each spec can impose a smaller bound.

The existing V2 CRC envelope contains one `SMEXTN01` state payload.
It starts with a little-endian u16 row count. Each row has a u8
namespace length, little-endian u32 schema version and payload length,
then the namespace bytes and opaque payload. Payloads should define
their own portable encoding (e.g. explicitly little-endian integers).
No command receipts are accepted.

Fresh initialization is no-clobber. Replacement validates the complete
set and checks the published source before a single staged write.
The live owner changes only after success. This requires one serialized
writer in a private local directory. Checksums do not authenticate files,
and the boundary is not a concurrent compare-and-swap or a power-loss
recovery guarantee.
