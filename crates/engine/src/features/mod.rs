mod assists;
mod inventory;
mod player;
mod progress;
mod protection;
mod spawning;
mod travel;
mod world;

use crate::{
    invoke,
    profile::*,
    runtime::{self, GameApi},
};
use assists::AssistManager;
use gtavi_core::{
    Result,
    model::{Action, SavedPlace, ViewState},
    storage,
};
use inventory::{CashTransaction, WeaponAcquisition};
use progress::{CriminalRecordChange, RelationshipChange};
use spawning::VehicleSpawn;
use std::{
    collections::VecDeque,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use travel::TeleportJob;
use world::WorldOverrides;

static ACTIONS: Mutex<VecDeque<Action>> = Mutex::new(VecDeque::new());
static VIEW: OnceLock<Mutex<ViewState>> = OnceLock::new();
static NOTICES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static STATE: OnceLock<Mutex<FeatureEngine>> = OnceLock::new();
pub static MENU_OPEN: AtomicBool = AtomicBool::new(false);
pub static CLEANUP_DONE: AtomicBool = AtomicBool::new(false);
fn state() -> &'static Mutex<FeatureEngine> {
    STATE.get_or_init(|| Mutex::new(FeatureEngine::new()))
}

pub fn view() -> ViewState {
    VIEW.get_or_init(|| Mutex::new(ViewState::default()))
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

pub fn report(message: impl Into<String>) {
    let mut notices = NOTICES.lock().unwrap_or_else(|error| error.into_inner());
    if notices.len() < 64 {
        notices.push(message.into());
    }
}

pub fn enqueue(action: Action) -> Result<()> {
    if !runtime::ready() {
        return Err("Game runtime is not ready".into());
    }
    let mut queue = ACTIONS.lock().map_err(|_| "Action queue is unavailable")?;
    if queue.len() >= 64 {
        return Err("Action queue is full".into());
    }
    queue.push_back(action);
    Ok(())
}

pub fn tick(api: &GameApi) {
    let actions = if let Ok(mut queue) = ACTIONS.lock() {
        queue.drain(..).collect::<Vec<_>>()
    } else {
        return;
    };
    let Ok(mut engine) = state().lock() else {
        return;
    };
    engine.view.ready = true;
    for action in actions {
        if let Err(error) = engine.execute(api, action) {
            engine.report(error);
        }
    }
    engine.update(api);
    for notice in std::mem::take(&mut *NOTICES.lock().unwrap_or_else(|error| error.into_inner())) {
        engine.report(notice);
    }
    *VIEW
        .get_or_init(|| Mutex::new(ViewState::default()))
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = engine.view.clone();
}

struct FeatureEngine {
    view: ViewState,
    assists: AssistManager,
    world: WorldOverrides,
    teleport: Option<TeleportJob>,
    spawn: Option<VehicleSpawn>,
    cash: Option<CashTransaction>,
    weapon: Option<WeaponAcquisition>,
    relationship: Option<RelationshipChange>,
    records: [Option<CriminalRecordChange>; 2],
    last_world_refresh: Instant,
    stopping: bool,
}

impl FeatureEngine {
    fn new() -> Self {
        let view = ViewState {
            places: storage::load_places().unwrap_or_default(),
            ..Default::default()
        };
        let mut assists = AssistManager::default();
        assists.speed = 10.;
        Self {
            view,
            assists,
            world: WorldOverrides::default(),
            teleport: None,
            spawn: None,
            cash: None,
            weapon: None,
            relationship: None,
            records: [None, None],
            last_world_refresh: Instant::now() - Duration::from_secs(1),
            stopping: false,
        }
    }

    fn report(&mut self, message: String) {
        if self.view.status != message {
            storage::log(&message);
            self.view.status = message;
        }
    }

    fn execute(&mut self, api: &GameApi, action: Action) -> Result<()> {
        if self.stopping {
            return Err("Trainer is shutting down".into());
        }
        if matches!(action, Action::Shutdown) {
            self.stopping = true;
            return Ok(());
        }
        let ped = player::local_player(api)?;
        match action {
            Action::Toggle(assist, value) => {
                self.assists.set(assist, value);
                self.report(format!(
                    "{} {}",
                    assist.label(),
                    if value { "enabled" } else { "disabled" }
                ));
                return Ok(());
            }
            Action::Heal => player::heal(api, ped)?,
            Action::Stamina => invoke!(api, SET_PED_STAMINA_FULL_FRACTION, (), ped, 1f32)?,
            Action::Armour => player::armour(api, ped)?,
            Action::Repair => invoke!(api, SET_VEHICLE_FIXED, (), player::vehicle(api, ped)?)?,
            Action::RefillAmmo => {
                if invoke!(api, REFILL_AMMO_IN_CURRENT_PED_WEAPON, u8, ped)? == 0 {
                    return Err("Equip a weapon to refill its ammunition".into());
                }
            }
            Action::RefillFuel => invoke!(api, FUEL_SET, (), player::vehicle(api, ped)?, 1f32)?,
            Action::Engine(on) => invoke!(
                api,
                SET_VEHICLE_ENGINE_ON,
                (),
                player::vehicle(api, ped)?,
                on,
                true,
                false
            )?,
            Action::CleanVehicle => invoke!(
                api,
                SET_VEHICLE_DIRT_LEVEL,
                (),
                player::vehicle(api, ped)?,
                0f32
            )?,
            Action::UprightVehicle => player::upright(api, player::vehicle(api, ped)?)?,
            Action::Waypoint => {
                if self.teleport.is_some() {
                    return Err("A teleport is already in progress".into());
                }
                if invoke!(api, IS_WAYPOINT_ACTIVE, u8)? == 0 {
                    return Err("Set a waypoint on the map first".into());
                }
                let position = invoke!(api, GET_WAYPOINT_COORDS, gtavi_core::model::Position)?;
                if position.x == 0. && position.y == 0. {
                    return Err("Waypoint position is invalid".into());
                }
                let target = player::target(api, ped)?;
                self.teleport = Some(TeleportJob::begin(
                    api,
                    ped,
                    position,
                    invoke!(api, GET_ENTITY_HEADING, f32, target)?,
                    true,
                )?);
            }
            Action::CancelTeleport => {
                TeleportJob::cancel(api)?;
                self.teleport = None;
            }
            Action::SavePlace(name) => {
                let name = name.trim();
                if name.is_empty() || name.len() > 128 {
                    return Err("Enter a short location name".into());
                }
                let target = player::target(api, ped)?;
                let place = SavedPlace {
                    name: name.into(),
                    position: player::position(api, target)?,
                    heading: invoke!(api, GET_ENTITY_HEADING, f32, target)?,
                };
                self.view.places.retain(|old| old.name != name);
                self.view.places.push(place);
                storage::save_places(&self.view.places)?;
            }
            Action::DeletePlace(name) => {
                self.view.places.retain(|old| old.name != name);
                storage::save_places(&self.view.places)?;
            }
            Action::Teleport(place) => {
                if self.teleport.is_some() {
                    return Err("A teleport is already in progress".into());
                }
                self.teleport = Some(TeleportJob::begin(
                    api,
                    ped,
                    place.position,
                    place.heading,
                    false,
                )?);
            }
            Action::StaminaRates { drain, recovery } => {
                self.assists.set_rates(api, ped, drain, recovery)?
            }
            Action::ResetStaminaRates => self.assists.restore_rates(api)?,
            Action::NoclipSpeed(speed) => {
                if !speed.is_finite() {
                    return Err("Invalid movement speed".into());
                }
                self.assists.speed = speed.clamp(1., 100.);
            }
            Action::SetWanted(level) => {
                invoke!(api, SET_PLAYER_WANTED_LEVEL, (), ped, level.clamp(0, 6))?
            }
            Action::MaxWanted(level) => invoke!(api, SET_MAX_WANTED_LEVEL, (), level.clamp(0, 6))?,
            Action::SetCash(amount) => {
                if self.cash.is_some() {
                    return Err("A cash transaction is in progress".into());
                }
                inventory::set_cash(api, amount)?;
            }
            Action::AddCash(amount) => {
                if self.cash.is_some() {
                    return Err("A cash transaction is in progress".into());
                }
                self.cash = Some(CashTransaction::start(api, ped, amount)?);
            }
            Action::GiveWeapon(weapon) => {
                if self.weapon.is_some() {
                    return Err("A weapon request is in progress".into());
                }
                self.weapon = Some(WeaponAcquisition::start(api, ped, weapon)?);
            }
            Action::SpawnVehicle { model, distance } => {
                if self.spawn.is_some() {
                    return Err("A vehicle spawn is in progress".into());
                }
                self.spawn = Some(VehicleSpawn::start(api, ped, model, distance)?);
            }
            Action::CancelSpawn => {
                if let Some(spawn) = self.spawn.take() {
                    spawn.finish(api)?;
                }
            }
            Action::Clock { hour, minute } => self.world.clock(api, hour, minute)?,
            Action::TimeScale(scale) => self.world.time_scale(api, scale)?,
            Action::Weather(hash) => self.world.weather(api, hash)?,
            Action::RestoreWeather => self.world.restore_weather(api)?,
            Action::Attributes { character, ranks } => progress::attributes(api, character, ranks)?,
            Action::Relationship(points) => {
                if self.relationship.is_some() {
                    return Err("A relationship change is in progress".into());
                }
                self.relationship = Some(RelationshipChange::start(api, points)?);
            }
            Action::CriminalRecord { character, level } => {
                let slot = self
                    .records
                    .get_mut(character as usize)
                    .ok_or("Unknown character")?;
                if slot.is_some() {
                    return Err("A record change is in progress".into());
                }
                *slot = Some(CriminalRecordChange::new(character, level)?);
            }
            Action::VehicleFlag { kind, value } => {
                let hash = match kind {
                    0 => 0x200da36593cd037e,
                    1 => 0x12c6863a44a5c057,
                    _ => return Err("Unknown vehicle flag".into()),
                };
                invoke!(api, hash, (), player::vehicle(api, ped)?, value)?;
            }
            Action::Shutdown => unreachable!(),
        }
        self.view.assists = self.assists.desired.clone();
        self.report("Action accepted".into());
        Ok(())
    }

    fn update(&mut self, api: &GameApi) {
        if self.stopping {
            let cleanup = (|| {
                self.assists.restore_all(api)?;
                self.world.restore(api)?;
                if self.teleport.is_some() {
                    TeleportJob::cancel(api)?;
                    self.teleport = None;
                }
                if let Some(spawn) = self.spawn.as_ref() {
                    spawn.finish(api)?;
                    self.spawn = None;
                }
                Ok::<_, String>(())
            })();
            match cleanup {
                Ok(()) => {
                    self.cash = None;
                    self.weapon = None;
                    self.relationship = None;
                    self.records = [None, None];
                    CLEANUP_DONE.store(true, Ordering::Release);
                }
                Err(error) => self.report(error),
            }
            return;
        }
        if let Err(error) = self.assists.tick(api, MENU_OPEN.load(Ordering::Acquire)) {
            self.report(error);
        }
        if self.last_world_refresh.elapsed() > Duration::from_millis(500) {
            let _ = WorldOverrides::refresh(api, &mut self.view);
            self.last_world_refresh = Instant::now();
        }
        if let Some(job) = self.teleport.as_mut() {
            match job.tick(api) {
                Ok(Some(message)) => {
                    let _ = TeleportJob::cancel(api);
                    self.teleport = None;
                    self.report(message);
                }
                Err(error) => {
                    let _ = TeleportJob::cancel(api);
                    self.teleport = None;
                    self.report(error);
                }
                _ => {}
            }
        }
        if let Some(job) = self.spawn.as_mut() {
            match job.tick(api) {
                Ok(Some(message)) => {
                    let _ = job.finish(api);
                    self.spawn = None;
                    self.report(message);
                }
                Err(error) => {
                    let _ = job.finish(api);
                    self.spawn = None;
                    self.report(error);
                }
                _ => {}
            }
        }
        if let Some(job) = self.cash.as_mut() {
            match job.tick(api) {
                Ok(true) => {
                    self.cash = None;
                    self.report("Cash transaction verified".into());
                }
                Err(error) => {
                    self.cash = None;
                    self.report(error);
                }
                _ => {}
            }
        }
        if let Some(job) = self.weapon.as_ref() {
            match job.tick(api) {
                Ok(true) => {
                    self.weapon = None;
                    self.report("Weapon added".into());
                }
                Err(error) => {
                    self.weapon = None;
                    self.report(error);
                }
                _ => {}
            }
        }
        if let Some(job) = self.relationship.as_ref() {
            match job.tick(api) {
                Ok(true) => {
                    self.relationship = None;
                    self.report("Relationship updated".into());
                }
                Err(error) => {
                    self.relationship = None;
                    self.report(error);
                }
                _ => {}
            }
        }
        for index in 0..self.records.len() {
            if let Some(job) = self.records[index].as_mut() {
                match job.tick(api) {
                    Ok(true) => {
                        self.records[index] = None;
                        self.report("Criminal record updated".into());
                    }
                    Err(error) => {
                        self.records[index] = None;
                        self.report(error);
                    }
                    _ => {}
                }
            }
        }
        self.view.assists = self.assists.desired.clone();
        self.view.spawn_busy = self.spawn.is_some();
        self.view.teleport_busy = self.teleport.is_some();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_snapshot_does_not_need_the_game_execution_lock() {
        let engine = state().lock().unwrap();
        let snapshot = view();
        assert!(!snapshot.ready);
        report("UI remains responsive during game work");
        drop(engine);
        NOTICES.lock().unwrap().clear();
    }
}
