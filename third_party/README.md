# Third-party code with local changes

Both crates come from [gfx-rs/wgpu](https://github.com/gfx-rs/wgpu), version 31.0.1 on
crates.io, licensed under MIT or Apache 2.0 (texts in each folder). Every changed place is
marked `Engine V3`, and the patches next to this file show the same changes.

| Crate | Change | Patch |
| --- | --- | --- |
| `naga` | Float operations in compute shaders carry `NoContraction`, so the driver may not reorder or fuse them | `naga-keine-umordnung.patch` |
| `wgpu-hal` | Reports the Vulkan memory budget | `wgpu-hal-budget.patch` |
| `wgpu-hal` | Waiting for the next window image reports `Timeout` instead of losing the device | `wgpu-hal-warten.patch` |

Backends this project does not use were removed from both copies.
