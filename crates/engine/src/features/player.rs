use crate::layout::workers;
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{
    Result,
    model::{Entity, Position},
    win,
};
pub fn local_player(api: &GameApi) -> Result<Entity> {
    let ped = invoke!(api, GET_PLAYER_PED, Entity, 0i32)?;
    if !ped.valid() || invoke!(api, DOES_ENTITY_EXIST, u8, ped)? == 0 {
        return Err("Player is not ready".into());
    }
    Ok(ped)
}

pub fn vehicle(api: &GameApi, ped: Entity) -> Result<Entity> {
    let vehicle = invoke!(api, GET_VEHICLE_PED_IS_IN, Entity, ped, false)?;
    if !vehicle.valid() {
        return Err("Enter a vehicle first".into());
    }
    Ok(vehicle)
}

pub fn target(api: &GameApi, ped: Entity) -> Result<Entity> {
    let vehicle = invoke!(api, GET_VEHICLE_PED_IS_IN, Entity, ped, false)?;
    Ok(if vehicle.valid() { vehicle } else { ped })
}

pub fn position(api: &GameApi, entity: Entity) -> Result<Position> {
    let value = invoke!(api, GET_ENTITY_COORDS, Position, entity, true)?;
    if !value.finite() {
        return Err("Invalid entity position".into());
    }
    Ok(value)
}

pub fn resolve(api: &GameApi, entity: Entity) -> Result<usize> {
    let worker: unsafe extern "C" fn(*const Entity) -> usize =
        api.worker(workers::ENTITY_POINTER)?;
    let pointer = unsafe { worker(&entity) };
    if pointer == 0 {
        return Err("Entity pointer unavailable".into());
    }
    Ok(pointer)
}

pub fn optional_component(api: &GameApi, entity: Entity, getter: usize) -> Result<Option<usize>> {
    let pointer = resolve(api, entity)?;
    let id = win::read::<u32>(pointer + 0x9c)?;
    let worker: unsafe extern "C" fn(u32) -> usize = api.worker(getter)?;
    let component = unsafe { worker(id) };
    Ok((component != 0).then_some(component))
}

pub fn component(api: &GameApi, entity: Entity, getter: usize) -> Result<usize> {
    optional_component(api, entity, getter)?
        .ok_or_else(|| "This entity does not provide the required component".into())
}

pub fn heal(api: &GameApi, ped: Entity) -> Result<()> {
    let maximum = invoke!(api, GET_PED_MAX_HEALTH, i32, ped)?;
    if maximum <= 0 {
        return Err("Maximum health unavailable".into());
    }
    invoke!(
        api,
        SET_ENTITY_HEALTH,
        (),
        ped,
        maximum,
        Entity::default(),
        false,
        0i32
    )?;
    let current = invoke!(api, GET_ENTITY_HEALTH, i32, ped)?;
    if current < maximum {
        return Err("Health restoration was not confirmed".into());
    }
    Ok(())
}

pub fn armour(api: &GameApi, ped: Entity) -> Result<()> {
    let mut count = 0;
    for part in 0..6i32 {
        let maximum = invoke!(api, ARMOUR_MAX, f32, ped, part)?;
        if maximum.is_finite() && maximum > 0.0 {
            invoke!(api, ARMOUR_SET, (), ped, maximum, part)?;
            count += 1;
        }
    }
    if count == 0 {
        return Err("No armour parts are available".into());
    }
    Ok(())
}

pub fn upright(api: &GameApi, vehicle: Entity) -> Result<()> {
    let mut rotation = invoke!(api, GET_ENTITY_ROTATION, Position, vehicle, 2i32)?;
    if !rotation.finite() {
        return Err("Vehicle rotation unavailable".into());
    }
    rotation.x = 0.;
    rotation.y = 0.;
    invoke!(api, SET_ENTITY_ROTATION, (), vehicle, rotation, 2i32, true)
}
