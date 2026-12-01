# GTAVI Trainer

A Windows x64 single-player trainer written in Rust, with a controller-friendly
menu, guarded resource editing, and a build-specific game adapter.

**Version 1.0.3 is a preview of the Rust rewrite.** All 38 tests pass, including
repeated attachment/shutdown checks in an isolated host. Health/stamina refills,
both continuous refill options, and short controller taps have been confirmed
in gameplay. Broader gameplay regression and protection/restoration checks remain
pending.

**Known limitation:** vehicle damage protection is incomplete. The latest gameplay
report still shows bumper damage with protection enabled. Repair vehicle works;
full collision and body-part protection remain under investigation.

## Upgrading

Extract the new package into a fresh folder and keep all three binaries together.
Restart the game and close any older trainer controller before launching
`gtavi-trainer.exe` from the new folder. Update shortcuts that still point to an
older extracted or staging folder; mixing versions can leave resource controls
unavailable.

## Open the menu

| Input | Action |
| --- | --- |
| **Insert (INS)** | Open or close the menu |
| **Hold LB + RB, then press D-pad Down** | Open or close with a controller |
| D-pad / Up and Down | Move through options |
| D-pad / Left and Right | Adjust the selected value |
| A / Enter / left click | Select or apply |
| B / Escape / Back button | Return; close from Home |
| Mouse wheel | Move through long lists |
| X / keyboard X / footer action | Add the highlighted action to Quick Actions |
| Y / keyboard Y / footer action | Remove its shortcut, after confirmation |

Insert is handled inside the trainer DLL. It does not depend on a global hotkey
registration in the resource controller. Short taps and held keys are handled;
holding the key does not repeatedly toggle the menu. The game or menu must have
focus. Remote-control software must forward the key to the game PC.

Vehicle spawning uses separate **Category** and **Vehicle** dropdowns. Choosing a
category filters the vehicle dropdown and resets its selection. D-pad Up/Down
moves through choices, Left/Right pages through longer lists, A chooses and B
cancels. Search narrows the vehicle choices further. Select **Spawn selected
vehicle** to spawn, or press X on that action to pin the chosen model.

Weapons use the same **Category → Weapon** dropdown workflow. Choose **Add selected
weapon** to acquire it, or press X on that action to pin that specific weapon.

Numeric settings use thin pink sliders. Drag or click the track to choose a
value, or use Left/Right for precise steps. Press A/Enter or click the row label
to apply a setting. Values such as spawn distance are used by their next action.
Character and record choices retain arrow selectors. Right click increments a value.

## Quick Actions

Highlight an action and press **X** to add it. **Y** opens a removal confirmation;
removing a shortcut leaves its original action and saved place intact. The footer
exposes the same actions to the mouse. Shortcuts persist in
`%LOCALAPPDATA%\GTAVI Trainer\data\quick-actions.json`.

To pin a destination, open **Travel > Saved places**, highlight the location's
teleport row and press X. Activating it from Quick Actions shows the destination
and a confirmation prompt before teleporting. If that saved place is deleted,
its shortcut becomes unavailable rather than using stale coordinates.

Every waypoint or saved-location teleport requires confirmation. Prompts default
to **Cancel**; choose the other button with the D-pad/arrow keys and press A/Enter,
or click it. B/Escape cancels. Closing the menu also cancels any pending prompt.
Controls beneath the dialog are blocked.

## Run

Start a supported VIctory session, then run `gtavi-trainer.exe`. Keep
`gtavi-native.dll` and `gtavi-native-cli.exe` beside it. Close any other trainer
before attaching this one.

```powershell
.\gtavi-trainer.exe --game-exe 'C:\Games\VIctory\victory.exe'
```

The path is optional when one supported runner is found. `--inspect` reads
resource information without loading the DLL or writing game memory.

Use **Tools > Unload trainer** to close the resource controller, restore active
overrides and unload the DLL. Unpause gameplay if shutdown is waiting for the
game's script thread. Cleanup failure retains the DLL instead of unloading code
that the game might still call.

For manual attachment:

```powershell
.\gtavi-native-cli.exe list
.\gtavi-native-cli.exe attach <PID>
.\gtavi-native-cli.exe detach <PID>
```

Logs and saved locations are stored under `%LOCALAPPDATA%\GTAVI Trainer\data`.
The controller also writes `native-loader.log` beside its executable.

## Features

- Player health/stamina refills, continuous resource assists, armour, protection,
  visibility, ragdoll, breath and noclip controls.
- Wanted level, cash actions, character attributes, relationship and criminal record.
- Vehicle catalog, repair, fuel/charge, nitro, tyres, damage protection, cleaning,
  engine controls and upright recovery.
- Weapon catalog and ammunition controls.
- Waypoint teleportation and saved locations. Waypoints use the higher of terrain
  and water, plus clearance, after collision loading.
- Clock, simulation speed and loaded weather types.

Lua scripting has been removed. The source tree contains no project-owned C or
C++ implementation. MinHook remains a third-party **C** dependency used by its
Rust wrapper; this is not a dependency-free or pure-Rust binary.

## Build 1.0.3

Requirements: Windows x64, Rust 1.98.1 MSVC (pinned in `rust-toolchain.toml`), the Visual Studio Build
Tools C/C++ workload, Windows SDK, CMake (for the MinHook dependency), and PowerShell.

```powershell
.\scripts\build.ps1
```

Use `-Offline` when Cargo's locked dependencies are already cached. The script
checks formatting, runs Clippy with warnings denied, builds release binaries,
runs unit and isolated integration tests, and packages:

```text
%LOCALAPPDATA%\GTAVI Trainer\build\GTAVI-Trainer-1.0.3-windows-x64.zip
```

A SHA-256 file is written beside the archive. Build outputs stay outside the
source tree. The isolated test host is used for validation and is not shipped
in the player package.

## Source layout

| Directory | Responsibility |
| --- | --- |
| `controller/src` | Process selection, resource discovery, guarded refills and DLL connection |
| `crates/core/src` | Shared models, Windows handles, IPC, storage and catalog data |
| `crates/engine/src` | Build validation, native calls, script-thread queue and gameplay features |
| `crates/overlay/src` | Rust menu, controller navigation and DirectComposition rendering |
| `crates/loader/src` | DLL attachment, cooperative detachment and isolated test host |

Build-specific handler IDs and relative addresses live in `profile.rs`,
`handler_map.rs` and `layout.rs`. Request structures document the game ABI and
have layout tests. Menu pages have separate builder functions; asynchronous
actions use explicit state structures rather than retained Rust callbacks.

See [architecture](docs/architecture.md), [validation](docs/validation.md), and
[third-party notices](THIRD_PARTY_NOTICES.md).

## Compatibility and limits

The adapter targets the tested Scarlett 1.0.2.1 mapped image. It validates the
image identity and native-handler locations before enabling game actions.
Other builds remain unavailable rather than accepting unchecked writes.

- The resource controller must find validated player records before health and
  stamina toggles become available.
- Vehicle ownership flags are experimental. Clearing a stolen flag and marking
  a vehicle previously owned do **not** establish tracker removal or registration.
- Nitro and damage protection still need gameplay verification for each vehicle.
- Cash actions require a spend/persistence check in the new Rust build.
- Some vehicle models need water, aircraft clearance or a different creation path.
- The glass effect depends on Windows composition and Transparency effects.
- The menu is a separate owned overlay window; some game-only capture modes can omit it.

No game executable, assets, saves or proprietary fonts are included.
