# Native extension compatibility and rejection evidence

The release accepts four explicit neutral checkpoint profiles, all inside
the checksummed native V2 envelope:

| Profile | State signature | Accepted by |
| --- | --- | --- |
| Plain registered extension sections | `SMEXTN01` | Plain extension owner with the matching manifest; no receipts |
| Receipted phase | `SMEXRP01` | Receipted extension owner with the matching manifest and registered phase |
| Clocked phase | `SMEXCT01` | Clocked extension owner with the matching manifest and registered phase |
| Explicitly migrated clocked phase | `SMEXCM01` | Clocked extension owner with the approved new manifest and phase; the saved clock origin starts its new receipt generation |

The first three signatures remain readable under the matching profiles;
the newer migrated format does not replace them. The clocked reader
supports both clocked signatures, not interchangeable schemas or phase
registrations. Ordinary opening never adds, drops, upgrades, or
downgrades registered sections. A legacy unchecksummed native
`SMCMIT01` envelope remains readable by the generic command checkpoint
loader, but **is not authoritative for an extension owner**. Old World
saves, command reattachment across a phase migration, authentication,
and an automatic conversion between these profiles are outside this
compatibility boundary.

The deterministic test creates four current fixtures through their real
writers. For each fixture, every strict byte prefix of the native file
is refused. The test also truncates each typed payload at every strict
prefix inside an otherwise valid native CRC envelope. All original
fixtures are under 1 KiB. Invalid section counts, foreign receipts and
unknown state signatures are refused. Original published paths never
change while candidates are checked. A separate process reopens the
original profiles with their exact manifests; the migrated owner then
continues from its saved revision after wrong-schema/phase rejections.
These are defensive read/reopen checks, not a fuzzing or power-loss
qualification.
