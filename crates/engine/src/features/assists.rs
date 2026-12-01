use super::player;
use crate::layout::workers;
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{
    Result,
    Win32::{
        System::Threading::GetCurrentProcessId,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    model::{Assist, Entity, Position},
    win,
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
enum OriginalState {
    Flag(bool),
    Ragdoll(i32),
    Breath(f32),
    Motion {
        collision: bool,
        frozen: bool,
    },
    Ammo {
        inventory: bool,
        weapon: Option<bool>,
    },
    None,
}

#[derive(Clone, Copy)]
struct AppliedAssist {
    entity: Entity,
    original: OriginalState,
}

struct NitroInstallation {
    vehicle: Entity,
    previous_part: u32,
    started: Instant,
    confirmed: bool,
}

struct StaminaRates {
    ped: Entity,
    original_drain: f32,
    original_recovery: f32,
    drain: f32,
    recovery: f32,
}

#[derive(Default)]
pub struct AssistManager {
    pub desired: HashMap<Assist, bool>,
    applied: HashMap<Assist, AppliedAssist>,
    failures: HashMap<Assist, String>,
    nitro: Option<NitroInstallation>,
    rates: Option<StaminaRates>,
    pub speed: f32,
    last_motion: Option<Instant>,
}

impl AssistManager {
    pub fn set(&mut self, assist: Assist, enabled: bool) {
        self.failures.remove(&assist);
        self.desired.insert(assist, enabled);
    }

    pub fn set_rates(
        &mut self,
        api: &GameApi,
        ped: Entity,
        drain: f32,
        recovery: f32,
    ) -> Result<()> {
        if !drain.is_finite()
            || !recovery.is_finite()
            || !(0.0..=10.).contains(&drain)
            || !(0.0..=10.).contains(&recovery)
        {
            return Err("Invalid stamina rates".into());
        }
        if self.rates.as_ref().is_some_and(|saved| saved.ped != ped) {
            self.restore_rates(api)?;
        }
        if self.rates.is_none() {
            self.rates = Some(StaminaRates {
                ped,
                original_drain: invoke!(api, GET_STAMINA_DEPLETION, f32, ped)?,
                original_recovery: invoke!(api, GET_STAMINA_RECHARGE, f32, ped)?,
                drain,
                recovery,
            });
        }
        if let Some(rates) = self.rates.as_mut() {
            rates.drain = drain;
            rates.recovery = recovery;
        }
        Ok(())
    }

    pub fn restore_rates(&mut self, api: &GameApi) -> Result<()> {
        if let Some(rates) = self.rates.as_ref()
            && invoke!(api, EXISTS, u8, rates.ped)? != 0
        {
            invoke!(
                api,
                SET_STAMINA_DEPLETION,
                (),
                rates.ped,
                rates.original_drain
            )?;
            invoke!(
                api,
                SET_STAMINA_RECHARGE,
                (),
                rates.ped,
                rates.original_recovery
            )?;
        }
        self.rates = None;
        Ok(())
    }

    fn capture(api: &GameApi, assist: Assist, entity: Entity) -> Result<OriginalState> {
        Ok(match assist {
            Assist::Invisible => OriginalState::Flag(invoke!(api, IS_VISIBLE, u8, entity)? != 0),
            Assist::NoRagdoll => {
                let component = player::component(api, entity, workers::RAGDOLL_COMPONENT)?;
                OriginalState::Ragdoll((win::read::<u32>(component + 0x4ac)? & 15) as i32)
            }
            Assist::LongBreath => {
                let data = match player::optional_component(api, entity, workers::BREATH_COMPONENT)?
                {
                    Some(component) => win::read::<usize>(component + 0x20)?,
                    None => 0,
                };
                let value = if data != 0 {
                    win::read::<f32>(data + 0x1c)?
                } else {
                    let getter: unsafe extern "C" fn(usize) -> f32 =
                        api.worker(workers::DEFAULT_BREATH_LIMIT)?;
                    unsafe { getter(player::resolve(api, entity)?) }
                };
                if !value.is_finite() {
                    return Err("Breath limit unavailable".into());
                }
                OriginalState::Breath(value)
            }
            Assist::BulletproofTyres => {
                let component = player::component(api, entity, workers::TYRE_COMPONENT)?;
                OriginalState::Flag(win::read::<u32>(component + 0x10)? & 0x20 == 0)
            }
            Assist::Noclip => OriginalState::Motion {
                collision: invoke!(api, COLLISION_DISABLED, u8, entity)? == 0,
                frozen: invoke!(api, IS_FROZEN, u8, entity)? != 0,
            },
            Assist::VehicleProtection | Assist::Invincible => {
                OriginalState::Flag(super::protection::original(api, entity)?)
            }
            Assist::InfiniteAmmo => {
                let component = player::component(api, entity, workers::INVENTORY_COMPONENT)?;
                let inventory = win::read::<u8>(component + 0x44e)? & 1 != 0;
                let pointer = player::resolve(api, entity)?;
                let get: unsafe extern "C" fn(usize) -> usize =
                    api.worker(workers::ACTIVE_WEAPON)?;
                let weapon = unsafe { get(pointer) };
                let weapon = if weapon != 0 {
                    Some(win::read::<u32>(weapon + 0x15d4)? & (1 << 11) != 0)
                } else {
                    None
                };
                OriginalState::Ammo { inventory, weapon }
            }
            Assist::Fuel | Assist::Nitro => OriginalState::None,
        })
    }

    fn restore_one(&mut self, api: &GameApi, assist: Assist) -> Result<()> {
        let Some(saved) = self.applied.get(&assist).copied() else {
            return Ok(());
        };
        if invoke!(api, EXISTS, u8, saved.entity)? != 0 {
            match (assist, saved.original) {
                (Assist::Invisible, OriginalState::Flag(value)) => {
                    invoke!(api, VISIBLE, (), saved.entity, value)?
                }
                (Assist::Invincible, OriginalState::Flag(value)) => {
                    invoke!(api, INVINCIBLE, (), saved.entity, value)?
                }
                (Assist::VehicleProtection, OriginalState::Flag(value)) => {
                    invoke!(api, CAN_BE_DAMAGED, (), saved.entity, !value)?;
                    if super::protection::original(api, saved.entity)? != value {
                        return Err("Vehicle damage state could not be restored".into());
                    }
                    gtavi_core::storage::log("Vehicle protection: original damage state restored");
                }
                (Assist::BulletproofTyres, OriginalState::Flag(value)) => {
                    invoke!(api, TYRES, (), saved.entity, value)?
                }
                (Assist::LongBreath, OriginalState::Breath(value)) => {
                    invoke!(api, BREATH, (), saved.entity, value)?
                }
                (Assist::NoRagdoll, OriginalState::Ragdoll(value)) => {
                    let component =
                        player::component(api, saved.entity, workers::RAGDOLL_COMPONENT)?;
                    let set: unsafe extern "C" fn(usize, i32) =
                        api.worker(workers::SET_RAGDOLL_MODE)?;
                    unsafe { set(component, value) }
                }
                (Assist::Noclip, OriginalState::Motion { collision, frozen }) => {
                    invoke!(api, VELOCITY, (), saved.entity, Position::default())?;
                    invoke!(api, COLLISION, (), saved.entity, collision, true)?;
                    invoke!(api, FREEZE, (), saved.entity, frozen)?;
                    self.last_motion = None;
                }
                (Assist::InfiniteAmmo, OriginalState::Ammo { inventory, weapon }) => {
                    invoke!(api, SET_INFINITE_AMMO, (), saved.entity, inventory)?;
                    if let Some(enabled) = weapon {
                        let pointer = player::resolve(api, saved.entity)?;
                        let get: unsafe extern "C" fn(usize) -> usize =
                            api.worker(workers::ACTIVE_WEAPON)?;
                        let current = unsafe { get(pointer) };
                        if current != 0 {
                            let flags = win::read::<u32>(current + 0x15d4)?;
                            win::write(
                                current + 0x15d4,
                                &((flags & !(1 << 11)) | ((enabled as u32) << 11)),
                            )?;
                        }
                    }
                }
                _ => {}
            }
        }
        self.applied.remove(&assist);
        Ok(())
    }

    pub fn tick(&mut self, api: &GameApi, menu_open: bool) -> Result<()> {
        let ped = player::local_player(api)?;
        let vehicle = invoke!(api, CURRENT_VEHICLE, Entity, ped, false)?;
        if let Some(rates) = self.rates.as_ref() {
            if rates.ped != ped {
                self.restore_rates(api)?;
            } else {
                invoke!(api, SET_STAMINA_DEPLETION, (), ped, rates.drain)?;
                invoke!(api, SET_STAMINA_RECHARGE, (), ped, rates.recovery)?;
            }
        }
        let mut errors = Vec::new();
        let result = self.tick_nitro(api, vehicle);
        self.record_result(Assist::Nitro, result, &mut errors);
        for assist in Assist::ALL {
            if assist != Assist::Nitro {
                let result = self.tick_assist(api, assist, ped, vehicle, menu_open);
                self.record_result(assist, result, &mut errors);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }

    fn record_result(&mut self, assist: Assist, result: Result<()>, errors: &mut Vec<String>) {
        match result {
            Ok(()) => {
                self.failures.remove(&assist);
            }
            Err(error) => {
                // Disable the failed request, retaining its original state until restoration succeeds.
                self.desired.insert(assist, false);
                if self.failures.get(&assist) != Some(&error) {
                    errors.push(format!("{}: {error}", assist.label()));
                    self.failures.insert(assist, error);
                }
            }
        }
    }

    fn tick_assist(
        &mut self,
        api: &GameApi,
        assist: Assist,
        ped: Entity,
        vehicle: Entity,
        menu_open: bool,
    ) -> Result<()> {
        let target = match assist {
            Assist::Fuel | Assist::VehicleProtection | Assist::BulletproofTyres => vehicle,
            Assist::Noclip if vehicle.valid() => vehicle,
            _ => ped,
        };
        let enabled = self.desired.get(&assist).copied().unwrap_or(false);
        if !enabled
            || self
                .applied
                .get(&assist)
                .is_some_and(|old| old.entity != target)
        {
            self.restore_one(api, assist)?;
        }
        if !enabled || !target.valid() {
            return Ok(());
        }
        let first_application = !self.applied.contains_key(&assist);
        if let std::collections::hash_map::Entry::Vacant(e) = self.applied.entry(assist) {
            e.insert(AppliedAssist {
                entity: target,
                original: Self::capture(api, assist, target)?,
            });
        }
        match assist {
            Assist::Invincible => invoke!(api, INVINCIBLE, (), target, true)?,
            Assist::VehicleProtection => {
                // This native updates vehicle-specific damage state as well as the
                // shared protection bit. SET_ENTITY_INVINCIBLE only changes that bit.
                if first_application || !super::protection::original(api, target)? {
                    invoke!(api, CAN_BE_DAMAGED, (), target, false)?;
                }
                if !super::protection::original(api, target)? {
                    return Err("The game did not retain vehicle damage protection".into());
                }
                if first_application {
                    gtavi_core::storage::log(&format!(
                        "Vehicle protection: damage-disabled flag verified for {target:?}"
                    ));
                }
            }
            Assist::InfiniteAmmo => invoke!(api, SET_INFINITE_AMMO, (), target, true)?,
            Assist::NoRagdoll => invoke!(api, RAGDOLL, (), target, false)?,
            Assist::Invisible => invoke!(api, VISIBLE, (), target, false)?,
            Assist::LongBreath => invoke!(api, BREATH, (), target, 100_000f32)?,
            Assist::BulletproofTyres => invoke!(api, TYRES, (), target, false)?,
            Assist::Fuel => invoke!(api, FUEL_SET, (), target, 1f32)?,
            Assist::Noclip => self.move_freely(api, target, menu_open)?,
            Assist::Nitro => {}
        }
        Ok(())
    }

    fn current_nitro_part(api: &GameApi, vehicle: Entity) -> Result<u32> {
        let pointer = player::resolve(api, vehicle)?;
        let id = win::read::<u32>(pointer + 0x9c)?;
        if player::optional_component(api, vehicle, workers::VEHICLE_MOD_COMPONENT)?.is_none() {
            return Err("This vehicle does not support nitro modifications".into());
        }
        let mut part = 0u32;
        let get: unsafe extern "C" fn(*mut u32, u32, u32) =
            api.worker(workers::VEHICLE_MOD_PART)?;
        unsafe { get(&mut part, id, 0xcf237743) };
        Ok(part)
    }

    fn restore_nitro(&mut self, api: &GameApi) -> Result<()> {
        if let Some(nitro) = self.nitro.as_ref()
            && invoke!(api, EXISTS, u8, nitro.vehicle)? != 0
            && nitro.previous_part != 0x587b20f4
        {
            invoke!(api, MOD_REMOVE, (), nitro.vehicle, 0x587b20f4u32)?;
            if nitro.previous_part != 0 {
                invoke!(api, MOD_ADD, (), nitro.vehicle, nitro.previous_part)?;
            }
        }
        self.nitro = None;
        Ok(())
    }

    fn tick_nitro(&mut self, api: &GameApi, vehicle: Entity) -> Result<()> {
        let enabled = self.desired.get(&Assist::Nitro).copied().unwrap_or(false);
        if !enabled
            || self
                .nitro
                .as_ref()
                .is_some_and(|old| old.vehicle != vehicle)
        {
            self.restore_nitro(api)?;
        }
        if !enabled || !vehicle.valid() {
            return Ok(());
        }
        if self.nitro.is_none() {
            let previous_part = Self::current_nitro_part(api, vehicle)?;
            if previous_part != 0x587b20f4 {
                if previous_part != 0 {
                    invoke!(api, MOD_REMOVE, (), vehicle, previous_part)?;
                }
                invoke!(api, MOD_ADD, (), vehicle, 0x587b20f4u32)?;
            }
            self.nitro = Some(NitroInstallation {
                vehicle,
                previous_part,
                started: Instant::now(),
                confirmed: false,
            });
        }
        let installation = self.nitro.as_mut().unwrap();
        if Self::current_nitro_part(api, vehicle)? == 0x587b20f4 {
            installation.confirmed = true;
            invoke!(api, NITRO_FILL, (), vehicle, 1f32)?;
        } else if installation.confirmed || installation.started.elapsed() > Duration::from_secs(5)
        {
            self.desired.insert(Assist::Nitro, false);
            self.restore_nitro(api)?;
            return Err("Nitro installation could not be confirmed".into());
        }
        Ok(())
    }

    fn move_freely(&mut self, api: &GameApi, entity: Entity, menu_open: bool) -> Result<()> {
        let now = Instant::now();
        let elapsed = self
            .last_motion
            .map(|old| now.duration_since(old).as_secs_f32().min(0.05))
            .unwrap_or(0.);
        self.last_motion = Some(now);
        invoke!(api, FREEZE, (), entity, true)?;
        invoke!(api, COLLISION, (), entity, false, true)?;
        invoke!(api, VELOCITY, (), entity, Position::default())?;
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut owner) };
        if menu_open || owner != unsafe { GetCurrentProcessId() } {
            return Ok(());
        }
        let key = |code: i32| {
            if unsafe { GetAsyncKeyState(code) } & 0x8000u16 as i16 != 0 {
                1f32
            } else {
                0.
            }
        };
        let forward = key(87) - key(83);
        let side = key(68) - key(65);
        let up = key(VK_SPACE as i32) - key(VK_CONTROL as i32);
        let length = (forward * forward + side * side + up * up).sqrt();
        if length == 0. {
            return Ok(());
        }
        let rotation = invoke!(api, CAMERA_ROTATION, Position, 2i32)?;
        let mut position = player::position(api, entity)?;
        if !rotation.finite() {
            return Err("Camera orientation unavailable".into());
        }
        let step =
            self.speed.clamp(1., 100.) * elapsed * if key(VK_SHIFT as i32) > 0. { 3. } else { 1. }
                / length;
        position.x +=
            (-rotation.z.sin() * rotation.x.cos() * forward + rotation.z.cos() * side) * step;
        position.y +=
            (rotation.z.cos() * rotation.x.cos() * forward + rotation.z.sin() * side) * step;
        position.z += (rotation.x.sin() * forward + up) * step;
        invoke!(
            api,
            MOVE,
            (),
            entity,
            position,
            invoke!(api, HEADING_GET, f32, entity)?,
            false,
            0i32,
            0f32
        )
    }

    pub fn restore_all(&mut self, api: &GameApi) -> Result<()> {
        self.restore_rates(api)?;
        self.restore_nitro(api)?;
        for assist in Assist::ALL {
            self.desired.insert(assist, false);
            self.restore_one(api, assist)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failing_assist_is_disabled_without_disabling_others_or_losing_restore_state() {
        let mut manager = AssistManager::default();
        manager.set(Assist::Fuel, true);
        manager.set(Assist::Nitro, true);
        manager.nitro = Some(NitroInstallation {
            vehicle: Entity { low: 1, high: 0 },
            previous_part: 42,
            started: Instant::now(),
            confirmed: true,
        });
        let mut errors = Vec::new();
        manager.record_result(
            Assist::Nitro,
            Err("Unsupported vehicle".into()),
            &mut errors,
        );
        assert!(!manager.desired[&Assist::Nitro]);
        assert!(manager.desired[&Assist::Fuel]);
        assert_eq!(manager.nitro.as_ref().unwrap().previous_part, 42);
        assert!(errors[0].starts_with("Unlimited nitro:"));
        manager.record_result(
            Assist::Nitro,
            Err("Unsupported vehicle".into()),
            &mut errors,
        );
        assert_eq!(errors.len(), 1);
        manager.set(Assist::Nitro, true);
        manager.record_result(
            Assist::Nitro,
            Err("Unsupported vehicle".into()),
            &mut errors,
        );
        assert_eq!(errors.len(), 2);
    }
}
