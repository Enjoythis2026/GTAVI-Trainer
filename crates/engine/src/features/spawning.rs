use super::player;
use crate::layout::{globals, workers};
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{
    Result,
    model::{Entity, Position},
    vehicles::VEHICLES,
    win,
};
use std::time::{Duration, Instant};

#[repr(C, align(16))]
struct VehicleRequest {
    model: u64,
    random_type: u32,
    reserved0: u32,
    variation: usize,
    variation_hash: u32,
    region: i32,
    position: Position,
    heading: f32,
    ground_offset: f32,
    flags: [u8; 24],
    tuning: f32,
    placement_radius: f32,
    reserved1: u64,
    mod_capacity: u32,
    mod_count: u32,
    mods: *const u32,
    inline_mods: [u32; 9],
    reserved2: [u32; 3],
    rotation: Position,
    script_hash: u32,
    source_index: i32,
    extra_tuning: f32,
    reserved3: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct VehiclePool {
    storage: usize,
    stride: u32,
    capacity: u32,
    used: u32,
    reserved: u32,
    pages: usize,
    free_head: u64,
    slots: usize,
    mask: u32,
    padding: u32,
}

impl VehiclePool {
    fn load(api: &GameApi) -> Result<Self> {
        let address = win::read::<usize>(api.base + globals::VEHICLE_POOL)?;
        let pool = win::read::<Self>(address)?;
        if pool.storage == 0
            || pool.slots == 0
            || pool.stride != 0x100
            || pool.capacity == 0
            || pool.capacity > 16384
            || pool.mask != 0x1ffff
        {
            return Err("Vehicle pool layout unavailable".into());
        }
        Ok(pool)
    }

    fn generations(&self) -> Result<Vec<u32>> {
        let bytes = win::read_memory(
            unsafe { gtavi_core::Win32::System::Threading::GetCurrentProcess() } as usize,
            self.slots,
            self.capacity as usize * 4,
        )?;
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect())
    }
}

struct Submission {
    pool: VehiclePool,
    before: Vec<u32>,
    request_id: u32,
}

pub struct VehicleSpawn {
    player: Entity,
    model: u64,
    destination: Position,
    heading: f32,
    started: Instant,
    next_poll: Instant,
    submission: Option<Submission>,
}

impl VehicleSpawn {
    pub fn start(api: &GameApi, ped: Entity, model: Option<String>, distance: f32) -> Result<Self> {
        let model = if let Some(name) = model {
            VEHICLES
                .iter()
                .find(|entry| entry.1 == name)
                .map(|entry| entry.0)
                .ok_or("Unknown vehicle model")?
        } else {
            invoke!(api, ENTITY_MODEL, u64, player::vehicle(api, ped)?)?
        };
        if invoke!(api, MODEL_VALID, u8, model)? == 0
            || invoke!(api, MODEL_VEHICLE, u8, model)? == 0
        {
            return Err("Model is not an available vehicle".into());
        }
        let mut destination = player::position(api, ped)?;
        let heading = invoke!(api, HEADING, f32, ped)?;
        if !heading.is_finite() || !distance.is_finite() {
            return Err("Invalid spawn position".into());
        }
        let distance = distance.clamp(5., 30.);
        destination.x -= heading.sin() * distance;
        destination.y += heading.cos() * distance;
        destination.z += 1.;
        invoke!(api, MODEL_REQUEST, (), model)?;
        Ok(Self {
            player: ped,
            model,
            destination,
            heading,
            started: Instant::now(),
            next_poll: Instant::now(),
            submission: None,
        })
    }

    pub fn finish(&self, api: &GameApi) -> Result<()> {
        invoke!(api, MODEL_RELEASE, (), self.model)
    }

    pub fn tick(&mut self, api: &GameApi) -> Result<Option<String>> {
        if player::local_player(api)? != self.player {
            return Err("Player changed; vehicle spawn tracking stopped".into());
        }
        if self.started.elapsed() > Duration::from_secs(20) {
            return Err(if self.submission.is_some() {
                "Vehicle request accepted but not confirmed"
            } else {
                "Vehicle loading timed out"
            }
            .into());
        }
        if Instant::now() < self.next_poll {
            return Ok(None);
        }
        self.next_poll = Instant::now() + Duration::from_millis(100);
        invoke!(api, COLLISION_REQUEST, (), self.destination)?;
        if self.submission.is_none() {
            return self.submit_when_loaded(api);
        }
        self.confirm_created_vehicle(api)
    }

    fn submit_when_loaded(&mut self, api: &GameApi) -> Result<Option<String>> {
        if invoke!(api, MODEL_LOADED, u8, self.model)? == 0 {
            return Ok(None);
        }
        let pool = VehiclePool::load(api)?;
        let before = pool.generations()?;
        let mut request: VehicleRequest = unsafe { std::mem::zeroed() };
        request.model = self.model;
        request.region = -1;
        request.position = self.destination;
        request.heading = self.heading;
        request.placement_radius = 3.;
        request.mod_capacity = 9;
        request.mods = request.inline_mods.as_ptr();
        request.source_index = -1;
        request.flags[2] = 1;
        request.flags[13] = 1;
        #[repr(C, align(16))]
        struct Callbacks([usize; 12]);
        let callbacks = Callbacks([0; 12]);
        let mut status = 0i32;
        let create: unsafe extern "C" fn(*const VehicleRequest, *const Callbacks, *mut i32) -> u32 =
            api.worker(workers::SUBMIT_VEHICLE)?;
        let request_id = unsafe { create(&request, &callbacks, &mut status) };
        if status == 1 && request_id == u32::MAX {
            self.next_poll = Instant::now() + Duration::from_millis(250);
            return Ok(None);
        }
        if status != 5 || request_id == u32::MAX {
            return Err("Vehicle spawn request rejected".into());
        }
        self.submission = Some(Submission {
            pool,
            before,
            request_id,
        });
        Ok(None)
    }

    fn confirm_created_vehicle(&self, api: &GameApi) -> Result<Option<String>> {
        let submitted = self.submission.as_ref().ok_or("Missing spawn submission")?;
        let pool = VehiclePool::load(api)?;
        if pool.storage != submitted.pool.storage
            || pool.slots != submitted.pool.slots
            || pool.capacity != submitted.pool.capacity
        {
            return Err("Vehicle pool changed; spawn tracking stopped".into());
        }
        let after = pool.generations()?;
        let mut matches = 0;
        let resolve: unsafe extern "C" fn(usize, *mut Entity, i32) =
            api.worker(workers::ENTITY_HANDLE)?;
        for (index, generation) in after.iter().enumerate() {
            if *generation == submitted.before[index] || generation & pool.mask != pool.mask {
                continue;
            }
            let pointer = pool.storage + index * pool.stride as usize;
            if win::read::<u8>(pointer + 0x30)? != 2 {
                continue;
            }
            let archetype = win::read::<usize>(pointer + 0x20)?;
            if archetype == 0 || win::read::<u64>(archetype + 0x60)? != self.model {
                continue;
            }
            let mut entity = Entity::default();
            unsafe { resolve(pointer, &mut entity, 2) };
            if !entity.valid() || invoke!(api, EXISTS, u8, entity)? == 0 {
                continue;
            }
            let actual = player::position(api, entity)?;
            let distance = ((actual.x - self.destination.x).powi(2)
                + (actual.y - self.destination.y).powi(2)
                + (actual.z - self.destination.z).powi(2))
            .sqrt();
            if distance > 20. || win::read::<u32>(pool.slots + index * 4)? != *generation {
                continue;
            }
            matches += 1;
        }
        match matches {
            0 => Ok(None),
            1 => Ok(Some(format!(
                "Vehicle spawn verified (request {})",
                submitted.request_id
            ))),
            _ => Err("Several matching vehicles appeared; result is ambiguous".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_layout() {
        assert_eq!(std::mem::size_of::<VehicleRequest>(), 0xc0);
        assert_eq!(std::mem::offset_of!(VehicleRequest, position), 0x20);
        assert_eq!(std::mem::offset_of!(VehicleRequest, mods), 0x68);
        assert_eq!(std::mem::offset_of!(VehicleRequest, inline_mods), 0x70);
        assert_eq!(std::mem::offset_of!(VehicleRequest, extra_tuning), 0xb8);
        assert_eq!(std::mem::size_of::<VehiclePool>(), 0x38);
    }
}
