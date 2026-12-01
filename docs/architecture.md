# Architecture

## Ownership and threading

`gtavi-trainer.exe` owns the hidden resource controller. It discovers supported
processes, validates encoded player records and publishes assist readiness through
a bounded window-message protocol. Health and stamina assists start disabled.

`gtavi-native-cli.exe` opens a per-process startup mapping and events before
loading `gtavi-native.dll`. It resolves the target process's loader address from
module-relative offsets, waits for startup, and reports failure explicitly.
Detachment signals a stop event and waits for the DLL to leave the process.

The DLL creates its menu on a dedicated Windows thread. Window callbacks enqueue
input events rather than borrowing menu state during a reentrant callback.
The renderer owns its D3D11 device and DirectComposition tree; it does not replace
the game's renderer. UI input produces typed actions.

A validated script-update hook drains the action queue on the game thread.
`FeatureEngine` owns ongoing spawn, teleport, inventory and progression requests.
Each request records its owner and deadline, and reports completion or failure.
Game workers receive transient ABI buffers; Rust closures are not passed into the game.

## Compatibility boundary

`profile.rs` names native handler hashes. `handler_map.rs` contains build-specific
hash/RVA pairs, checked against the loaded executable section. `layout.rs` names
worker and global-data RVAs. `abi.rs` owns the aligned argument/return frame.
Layout tests protect structures that cross the game ABI.

The adapter checks the mapped PE identity, a unique update signature and native
handler literals. Memory reads use checked Windows calls. Data writes require
committed writable memory; executable import patches use a separate guarded path.
This cannot establish compatibility with arbitrary future game versions.

## Menu

Page builders create typed rows. Navigation keeps page history and selection.
The presentation layer draws labels, values, selection, context help and status.
Input supports controller polling, mouse events, keyboard navigation and Insert.
Window DPI is passed as native pixel density, avoiding a second UI zoom factor.

## Shutdown

The menu closes and gameplay input is restored. The game thread restores tracked
overrides and releases pending streaming/model requests. The hook and import
patches are removed only after their callbacks become idle. If cleanup cannot
complete, the DLL stays loaded and logs why. Paused gameplay must resume to run
script-thread restoration.

Persistent data and build outputs are separate from source. Lua is not part of
this architecture.
