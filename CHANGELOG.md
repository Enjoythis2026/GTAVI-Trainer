# Changelog

## 1.0.2 — 2026-12-01

- Known limitation: bumpers can still take damage with vehicle protection enabled.
  This release does not claim complete collision or body-part protection.

- Refresh the displayed health/stamina aggregate from verified underlying records
  after refilling, including when the resource is full but its display is stale.

- Include the menu sender in resource-controller messages so health/stamina
  refills and continuous resource toggles are accepted by the bound controller.

- Build and test from a fresh staging directory, allowing packaging while an
  existing trainer DLL is loaded in the game.

- Match the supplied HUD controls with outlined pink sliders, narrow thumbs,
  mouse dragging, and capsule switches with outlined white knobs and state labels.
- Use the vehicle-specific damage native and verify its protection flag when
  enabling and restoring the option. Log named toggle changes for diagnosis.

- Publish a separate menu snapshot so drawing and navigation never wait for native
  game actions to finish.
- Add dependent category/weapon dropdowns, paging and named weapon Quick Actions.
- Read player invincibility from its owner-tag table rather than vehicle damage state.
  Accept absent optional damage/breath components with their game defaults.
- Disable and name failed assists without blocking the remaining options or losing
  the state needed for restoration; avoid repeating the same error every frame.

- Follow the native stub's identity branch when validating handlers; restores all
  6,818 handlers in the supported live image, including current-vehicle lookup.
- Use a 220 ms initial D-pad repeat delay and 50 ms repeat intervals. Ignore
  incidental mouse hover after navigation; controller input leaves search editing.
- Restore circular A/B/X/Y prompts and pink GTA-style toggle switches.
- Use named weather presets and separate category/vehicle dropdowns, with paging.

## 1.0.1 — Rust rewrite preview

- Replace the project-owned C++ adapter, menu and loader with Rust modules.
- Remove Lua scripting, bindings and examples.
- Add persistent Quick Actions with X to add and Y to request removal.
- Confirm every teleport and shortcut removal, including pinned saved locations.
- Organize feature state, compatibility addresses, UI pages and Windows lifecycle code.
- Handle Insert in the DLL; retain LB + RB + D-pad Down and controller navigation.
- Render a rounded, outlined menu with local glass and correct native DPI scaling.
- Keep health/stamina writes in the guarded resource controller.
- Add ABI, navigation, compatibility and repeated attach/detach checks.
- Build a versioned Windows x64 package with locked dependencies and SHA-256 output.

Gameplay regression testing of the rewritten adapter remains pending.
