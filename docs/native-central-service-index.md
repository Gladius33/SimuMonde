# Scheduled Central food service across restart

The scheduled **single-market** food pass now begins with the live spatial
rectangle query after movement. This lookup reduces the residents examined
for service eligibility; it does not change overall movement or decision
complexity. Actual location, completed route, destination, hunger, funding
and the building's open state still gate eligibility. Existing FIFO wait age
and rotating tie-break decide service order, not grid traversal order.
There is no change to the paired-market owner, other services or checkpoint
format. This does not broaden the native goal-inside check to every
historical Central edge case.

The known-hash historical archive was run with neutral, controlled Central
food-only scenarios. The numerical fixture checks rotation and waiting after
a saved restart (case 255), eligibility and stock-out through indexed
selection (food portions of 256/258), and bounded throughput for one
six-second step versus ten 0.6-second steps (food portion of 260). Both
subdivisions serve 40 customers, leave 80 units and transfer 80 units of the
example currency, conserving wallet plus market balances. The fixture
keeps each actual order and queue trace instead of asserting all wait
observations are invariant to subdivision.

The native test executes real movement and purchases in the existing
scheduled owner, including an approaching resident who crosses into the
building in the current tick. It reopens native typed files, compares
aggregate and stable-ID records against the archive, and compares final disk
bytes with uninterrupted runs. No clinic, treatment or whole-world parity
is asserted.

```sh
cargo test --locked -p simumonde-agents --features legacy-full \
  archived_indexed_food_selection_rotation_and_capacity_survive_actual_file_resume
```
