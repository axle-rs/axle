# axle-benchmarks

Checks Axle's speed budgets on generated repositories, in a release build, so a change that makes Axle slower fails CI.

The budgets are listed in the [testing guide](../../docs/testing.md#speed-budgets). The start-up budget and the full cache hit are checked by `tests/speed.rs` in `axle-cli`, which has the binary. The budgets that start Git are checked only on Linux, where they are set.
