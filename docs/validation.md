# Validation — 1.0.3

## Automated checks

The build script runs formatting, strict Clippy, the Rust unit suite and an
isolated Windows integration test. Tests cover:

- Native argument, inventory-request and vehicle-request layouts.
- Encoded health/stamina records and optional upgrade layouts.
- Rejection of unknown resource records and unavailable readiness state.
- Focus-gated shortcut edges and held-key behavior.
- Terrain/water surface selection.
- Menu back navigation, disabled actions and vehicle catalog filtering.
- Quick Action serialization, duplicate rejection and current toggle/location resolution.
- Confirmation cancellation, exactly-once teleport dispatch and retained shortcuts on cancel.
- Canonical executable-path matching.
- Two DLL attach/detach cycles without terminating the isolated host.
- Rejection of gameplay commands when the supported game image is absent.

The test host is a small Rust Win32 window with no game runtime. Successful
attachment tests prove lifecycle behavior, not correctness of game addresses.

## Initial 1.0.1 visual check

The isolated host was inspected at the current Windows scaling. Insert opened
and closed the menu. Mouse selection and Back navigation worked. The scaling
mismatch found during the check was corrected; the final panel and footer fit
inside the rounded window. The removal prompt was inspected visually, and Cancel
kept the selected shortcut. Keyboard navigation also captures brief taps between
render frames. X added a vehicle action, the action survived detach/reattach,
and Y plus explicit confirmation removed it. The test shortcut was removed
after verification; the original four shortcuts remain.

## Still required in gameplay

The original 1.0.1 rewrite was validated in an isolated host. The 1.0.2 follow-up
was also attached to gameplay as described below. Before treating it as stable,
verify resource refills, movement, vehicle and weapon creation, money spending
and persistence, progression, water/terrain teleportation, world overrides,
controller input blocking, and restoration when unloading.

Previously observed C++ behavior is not counted as a passing Rust gameplay test.

## 1.0.2 gameplay fixes

All 28 tests pass, with strict Clippy and formatting checks. Additional regression
coverage includes handler IDs beyond the former 128-byte scan, invalid branch
targets, navigation repeat, mouse jitter, weather names and dependent vehicle
selection. A live reload reports 6,818 verified handlers, with no recurrence of
the current-vehicle lookup error after reload. This validates attachment and
handler discovery; full gameplay action validation is still pending.


### Component and responsiveness follow-up

All 32 tests pass, including isolated DLL attach/detach; strict Clippy and
formatting checks pass. New tests cover owner-specific protection lookup,
failed-assist isolation and retained restoration data, reading menu state while
the game execution lock is held, and category-filtered weapon Quick Actions.

The supported image's invincibility setter was inspected: peds use protection
slot 1 with owner/tag 0x48391b87; other entities lazily allocate a damage component.
The new lookup preserves the caller's existing entry. This still needs controlled
in-game damage and unload/restoration testing; unit tests alone do not prove it.

The updated DLL was reattached to game PID 23468. The weapon category and model
selectors, named selected weapon, pink switch and circular prompts were visible.
The live log confirmed a weapon acquisition and rejected a duplicate as already
owned. Input latency has not been measured; the game was around 11–13 FPS during
visual inspection. Version 1.0.2 is packaged separately; the published 1.0.1 package is retained.


### Final 1.0.2 candidate

All 33 tests pass with strict Clippy and formatting. The additional slider test
checks endpoint clamping and discrete steps for mouse input. Numeric rows keep
controller adjustment and explicit application; categorical rows retain selectors.

Vehicle protection now uses SET_ENTITY_CAN_BE_DAMAGED (0x46F179E0F2F92ADD), whose
validated image implementation sets the shared flag and invokes extra vehicle
state handling. Applying and restoring protection are checked by reading the
flag back. This candidate was reattached for a user collision test; the result
is pending and flag verification alone does not establish collision immunity.


### Resource message correction

The user confirmed player invincibility works. Health/stamina requests were
rejected because the menu supplied a null sender while the controller requires
the bound menu window. The request now carries that HWND and checks posting
errors. A Windows message-queue regression test verifies the actual transmitted
sender; refill controls are disabled until resources are ready. All 34 tests pass.

### Published 1.0.2 validation

All 35 tests pass, along with formatting and strict Clippy checks. The release
ZIP passed its integrity check; its three binaries match the release output,
and the companion SHA-256 matches the archive.

A live refill raised the authoritative health records from 85 to 170/170.
The display aggregate remained at 85, so the controller now refreshes it from
freshly read records after validating the player and resource layout. A regression
test covers a full resource with a stale display cache. Live confirmation of
that display refresh remains pending.

The user confirmed player invincibility works and narrowed the remaining vehicle
damage report to the bumper. Vehicle protection is incomplete; setting and reading
back its general flag does not prove body-part or collision immunity. No speculative
bumper flag changes are included. Repair vehicle was reported working.

## 1.0.3 input and resource validation

The input sampler runs separately from DirectComposition rendering. Four tests
cover two taps during a stalled render, repeat backlog prevention, focus loss,
and releasing the opening chord without an accidental navigation step. The
previous repeat test is superseded by this coverage. All 38 tests pass, including
isolated repeated attach/detach, formatting and strict Clippy checks.

The active game had been loading an older staging package. Its resource controller
reported ready, and the current source could read health and stamina, but that
older DLL predated the sender fix. Both components were replaced together.

The user confirmed that refill, both keep-full options, and short D-pad/A taps now
work. A subsequent read showed health 170/170 with cache 170, stamina
40.800003/40.800003 with matching cache, and readiness plus both continuous
refill bits enabled. This confirms this session's resource and input behavior;
it is not an exhaustive gameplay or latency benchmark. Vehicle bumper protection
remains incomplete.
