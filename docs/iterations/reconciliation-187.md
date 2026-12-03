# Functional iteration 187

[#72](https://github.com/Gladius33/SimuMonde/pull/72) merged at
`66aad8a735950164ed7e8f4805ebebbe736a5021` after qualified
[PR CI 47011811073](https://github.com/Gladius33/SimuMonde/actions/runs/47011811073).
[Main CI 47012063194](https://github.com/Gladius33/SimuMonde/actions/runs/47012063194)
passed 126 all-feature workspace tests on each of Linux, Windows and macOS;
isolated profile reruns are excluded. The bounded native receipt store is not
an HTTP restart integration, legacy serialization format, or disk journal.

[#73](https://github.com/Gladius33/SimuMonde/pull/73) covers the observable
assertions of historical cases 186 and 189; it is not a functional iteration.
Cases 36 and 37 remain partial: typed snapshots cover replay/conflicts and bounded
retention, but not HTTP restart or malformed persisted response shapes.
Inventory: 8 verified, 87 partial, 225 unassessed, 320 total.
