# Changelog

## Unreleased

- Follow the native stub's identity branch when validating handlers; restores all
  6,818 handlers in the supported live image, including current-vehicle lookup.
- Restore 275 ms initial D-pad repeat delay and 50 ms repeat intervals. Ignore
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
