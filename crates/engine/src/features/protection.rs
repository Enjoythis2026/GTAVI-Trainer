//! Read the state used by SET_ENTITY_INVINCIBLE before applying an override.
use super::player;
use crate::{layout::workers, runtime::GameApi};
use gtavi_core::{Result, model::Entity, win};

const INVINCIBILITY_TAG: u32 = 0x48391b87;
const GROUP_BYTES: usize = 0x90;

pub fn original(api: &GameApi, entity: Entity) -> Result<bool> {
    let pointer = player::resolve(api, entity)?;
    if win::read::<u8>(pointer + 0x30)? == 3 {
        let get: unsafe extern "C" fn(usize) -> usize = api.worker(workers::PED_PROTECTION)?;
        let protection = unsafe { get(pointer) };
        if protection != 0 {
            // The ped branch adds/removes an owner-tag pair in protection slot 1.
            // Preserve this caller's entry without claiming another script's protection.
            let owner: unsafe extern "C" fn() -> u32 = api.worker(workers::SCRIPT_OWNER)?;
            let key = u64::from(unsafe { owner() }) | (u64::from(INVINCIBILITY_TAG) << 32);
            let groups = win::read::<u32>(protection + 0x28)? as usize;
            let table = win::read::<usize>(protection + 0x30)?;
            if groups > 4096 || (groups != 0 && table == 0) {
                return Err("Player protection table is invalid".into());
            }
            for index in 0..groups {
                let group = win::read::<[u8; GROUP_BYTES]>(table + index * GROUP_BYTES)?;
                if group_contains(&group, key) {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
    }
    // Non-peds allocate their damage component lazily when protection is enabled.
    match player::optional_component(api, entity, workers::DAMAGE_COMPONENT)? {
        Some(component) => Ok(win::read::<u32>(component + 0x10)? & 0x10 != 0),
        None => Ok(false),
    }
}

fn group_contains(group: &[u8; GROUP_BYTES], key: u64) -> bool {
    (0..16).any(|slot| {
        let start = 16 + slot * 8;
        group[slot] & 0x80 == 0
            && u64::from_le_bytes(group[start..start + 8].try_into().unwrap()) == key
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_lookup_distinguishes_owners_and_deleted_entries() {
        let mut group = [0xff; GROUP_BYTES];
        let key = 7 | (u64::from(INVINCIBILITY_TAG) << 32);
        group[3] = (INVINCIBILITY_TAG & 0x7f) as u8;
        group[40..48].copy_from_slice(&key.to_le_bytes());
        assert!(group_contains(&group, key));
        assert!(!group_contains(&group, key + 1));
        group[3] = 0x80;
        assert!(!group_contains(&group, key));
    }
}
