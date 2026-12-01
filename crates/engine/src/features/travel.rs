use super::player;
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{
    Result,
    model::{Entity, Position, surface_height},
};
use std::time::{Duration, Instant};
pub struct TeleportJob {
    ped: Entity,
    entity: Entity,
    destination: Position,
    heading: f32,
    find_surface: bool,
    started: Instant,
    placed: Option<Instant>,
    ready_samples: u32,
}

impl TeleportJob {
    pub fn begin(
        api: &GameApi,
        ped: Entity,
        destination: Position,
        heading: f32,
        find_surface: bool,
    ) -> Result<Self> {
        if !destination.finite() || !heading.is_finite() {
            return Err("Invalid teleport destination".into());
        }
        let entity = player::target(api, ped)?;
        invoke!(api, FOCUS, (), destination, Position::default())?;
        invoke!(api, COLLISION_REQUEST, (), destination)?;
        Ok(Self {
            ped,
            entity,
            destination,
            heading,
            find_surface,
            started: Instant::now(),
            placed: None,
            ready_samples: 0,
        })
    }

    pub fn cancel(api: &GameApi) -> Result<()> {
        invoke!(api, CLEAR_FOCUS, ())
    }

    pub fn tick(&mut self, api: &GameApi) -> Result<Option<String>> {
        let ped = player::local_player(api)?;
        if ped != self.ped || player::target(api, ped)? != self.entity {
            return Err("Player changed; teleport cancelled".into());
        }
        if self.started.elapsed() > Duration::from_secs(12) {
            return Err("Teleport timed out while loading collision".into());
        }
        if let Some(placed) = self.placed {
            if placed.elapsed() < Duration::from_millis(100) {
                return Ok(None);
            }
            let actual = player::position(api, self.entity)?;
            let distance = ((actual.x - self.destination.x).powi(2)
                + (actual.y - self.destination.y).powi(2)
                + (actual.z - self.destination.z).powi(2))
            .sqrt();
            return Ok(Some(
                if distance < 5. {
                    "Teleport position verified"
                } else {
                    "Teleport submitted; position not confirmed"
                }
                .into(),
            ));
        }
        invoke!(api, COLLISION_REQUEST, (), self.destination)?;
        if self.find_surface {
            let mut probe = self.destination;
            probe.z = probe.z.max(1000.);
            let mut terrain = 0f32;
            let mut normal = Position::default();
            if invoke!(
                api,
                GROUND_QUERY,
                u8,
                probe,
                &mut terrain as *mut _,
                &mut normal as *mut _
            )? == 0
            {
                return Ok(None);
            }
            let mut water = f32::NAN;
            let (mut material, mut kind) = (0u32, 0u32);
            let valid = invoke!(
                api,
                SURFACE_QUERY,
                u8,
                probe,
                0x80u32,
                0u32,
                &mut water as *mut _,
                &mut material as *mut _,
                &mut kind as *mut _
            )? != 0
                && kind == 0x80;
            self.destination.z = surface_height(
                terrain,
                valid.then_some(water),
                if self.entity == ped { 0.5 } else { 1. },
            )
            .ok_or("Surface height unavailable")?;
        }
        if invoke!(api, COLLISION_READY, u8, self.destination)? == 0 {
            self.ready_samples = 0;
            return Ok(None);
        }
        self.ready_samples += 1;
        if self.ready_samples < 3 || self.started.elapsed() < Duration::from_millis(200) {
            return Ok(None);
        }
        invoke!(
            api,
            MOVE,
            (),
            self.entity,
            self.destination,
            self.heading,
            false,
            0i32,
            0f32
        )?;
        self.placed = Some(Instant::now());
        Ok(None)
    }
}
