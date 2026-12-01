use super::player;
use crate::layout::{globals, workers};
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{Result, model::Entity, win};
use std::time::{Duration, Instant};

#[repr(C, align(16))]
struct InventorySearch {
    result: *mut usize,
    filter: u32,
    name: u32,
    reserved: [u8; 64],
    callback: usize,
}

#[repr(C)]
struct CashReward {
    hash: u32,
    amount: f32,
    flags: u32,
}

#[repr(C)]
struct RewardRequest {
    vtable: usize,
    context: u64,
    kind: u32,
    flags: u32,
    reason: u32,
    reserved: u32,
    capacity: u32,
    count: u32,
    rewards: *const CashReward,
    extra_capacity: u32,
    extra_count: u32,
    extra: usize,
}

#[repr(C, align(16))]
struct WeaponRequest {
    bytes: [u8; 0x90],
}

fn inventory(api: &GameApi) -> Result<usize> {
    let get: unsafe extern "C" fn() -> usize = api.worker(workers::PLAYER_INVENTORY)?;
    let owner = unsafe { get() };
    if owner == 0 {
        return Err("Player inventory unavailable".into());
    }
    Ok(owner)
}

fn balance(api: &GameApi, owner: usize) -> Result<i64> {
    let get: unsafe extern "C" fn(usize, u32, u32) -> i64 =
        api.worker(workers::INVENTORY_BALANCE)?;
    let balance = unsafe { get(owner, 0x7c407083, 0x96f2de61) };
    if balance < 0 {
        return Err("Inventory balance is invalid".into());
    }
    Ok(balance)
}

pub fn set_cash(api: &GameApi, amount: i64) -> Result<()> {
    if !(0..=10_000_000).contains(&amount) {
        return Err("Cash amount is out of range".into());
    }
    let owner = inventory(api)?;
    let definition: unsafe extern "C" fn(u32) -> usize = api.worker(workers::ITEM_DEFINITION)?;
    let definition = unsafe { definition(0x96f2de61) };
    if definition == 0 {
        return Err("Cash definition unavailable".into());
    }
    let mut item = 0usize;
    let mut search = InventorySearch {
        result: &mut item,
        filter: 0,
        name: 0x7c407083,
        reserved: [0; 64],
        callback: api.base + workers::INVENTORY_SEARCH_CALLBACK,
    };
    let visit: unsafe extern "C" fn(usize, usize, *mut InventorySearch) =
        api.worker(workers::SEARCH_INVENTORY)?;
    unsafe { visit(owner, definition, &mut search) };
    if item == 0 {
        return Err("Cash item unavailable".into());
    }
    win::write(item + 0x18, &amount)?;
    if win::read::<i64>(item + 0x18)? != amount {
        return Err("Cash readback did not match".into());
    }
    Ok(())
}

pub struct CashTransaction {
    player: Entity,
    owner: usize,
    remaining: i64,
    expected: i64,
    submitted: Instant,
}

impl CashTransaction {
    pub fn start(api: &GameApi, player: Entity, amount: i64) -> Result<Self> {
        if !(1..=10_000_000).contains(&amount) {
            return Err("Cash grant is out of range".into());
        }
        let mut transaction = Self {
            player,
            owner: inventory(api)?,
            remaining: amount,
            expected: 0,
            submitted: Instant::now(),
        };
        transaction.submit_batch(api)?;
        Ok(transaction)
    }

    fn submit_batch(&mut self, api: &GameApi) -> Result<()> {
        let amount = self.remaining.min(100_000);
        self.expected = balance(api, self.owner)?
            .checked_add(amount)
            .ok_or("Cash balance overflow")?;
        let reward = CashReward {
            hash: 0x64c35a35,
            amount: amount as f32,
            flags: 0,
        };
        let request = RewardRequest {
            vtable: api.base + globals::REWARD_REQUEST_VTABLE,
            context: 0,
            kind: 0xbc9403c8,
            flags: 0,
            reason: 0xe9458527,
            reserved: 0,
            capacity: 1,
            count: 1,
            rewards: &reward,
            extra_capacity: 0,
            extra_count: 0,
            extra: 0,
        };
        let invalid = win::read::<u32>(api.base + globals::INVALID_TRANSACTION)?;
        let mut transaction = invalid;
        let submit: unsafe extern "C" fn(usize, *mut u32, *const RewardRequest, u8) =
            api.worker(workers::SUBMIT_REWARD)?;
        // This worker copies the request before returning; no Rust callback is retained.
        unsafe { submit(self.owner, &mut transaction, &request, 2) };
        if transaction == invalid {
            return Err("Cash transaction rejected".into());
        }
        self.remaining -= amount;
        self.submitted = Instant::now();
        Ok(())
    }

    pub fn tick(&mut self, api: &GameApi) -> Result<bool> {
        if player::local_player(api)? != self.player || inventory(api)? != self.owner {
            return Err("Player changed; cash transaction stopped".into());
        }
        if balance(api, self.owner)? == self.expected {
            if self.remaining == 0 {
                return Ok(true);
            }
            self.submit_batch(api)?;
        } else if self.submitted.elapsed() > Duration::from_secs(10) {
            return Err("Cash transaction could not be confirmed".into());
        }
        Ok(false)
    }
}

pub struct WeaponAcquisition {
    player: Entity,
    weapon: u32,
    started: Instant,
}

impl WeaponAcquisition {
    pub fn start(api: &GameApi, player: Entity, weapon: u32) -> Result<Self> {
        if invoke!(api, IS_WEAPON_VALID, u8, weapon)? == 0 {
            return Err("Weapon is unavailable".into());
        }
        if invoke!(api, HAS_PED_GOT_WEAPON, u8, player, weapon, 0i32, false)? != 0 {
            return Err("Weapon already owned".into());
        }
        let entity = player::resolve(api, player)?;
        let id = win::read::<u32>(entity + 0x9c)?;
        let get: unsafe extern "C" fn(u32) -> usize = api.worker(workers::INVENTORY_COMPONENT)?;
        let owner = unsafe { get(id) };
        if owner == 0 {
            return Err("Inventory component unavailable".into());
        }
        let mut request = WeaponRequest { bytes: [0; 0x90] };
        request.bytes[0x28..0x30].copy_from_slice(&0x100000001u64.to_le_bytes());
        request.bytes[0x64..0x68].copy_from_slice(&weapon.to_le_bytes());
        request.bytes[0x70..0x74].copy_from_slice(&0xe5191663u32.to_le_bytes());
        request.bytes[0x78..0x7c].copy_from_slice(&0xa1212100u32.to_le_bytes());
        let invalid = win::read::<u32>(api.base + globals::INVALID_TRANSACTION)?;
        let mut transaction = invalid;
        #[repr(C, align(16))]
        struct Callbacks([u64; 13]);
        let mut callbacks = Callbacks([0; 13]);
        let submit: unsafe extern "C" fn(usize, *mut u32, *mut WeaponRequest, *mut Callbacks) =
            api.worker(workers::SUBMIT_WEAPON)?;
        unsafe {
            submit(
                owner + 0x190,
                &mut transaction,
                &mut request,
                &mut callbacks,
            )
        };
        if transaction == invalid {
            return Err("Weapon request rejected".into());
        }
        Ok(Self {
            player,
            weapon,
            started: Instant::now(),
        })
    }

    pub fn tick(&self, api: &GameApi) -> Result<bool> {
        if player::local_player(api)? != self.player {
            return Err("Player changed; weapon request stopped".into());
        }
        if invoke!(
            api,
            HAS_PED_GOT_WEAPON,
            u8,
            self.player,
            self.weapon,
            0i32,
            false
        )? != 0
        {
            return Ok(true);
        }
        if self.started.elapsed() > Duration::from_secs(5) {
            return Err("Weapon request could not be confirmed".into());
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_layouts() {
        assert_eq!(std::mem::offset_of!(InventorySearch, callback), 0x50);
        assert_eq!(std::mem::size_of::<RewardRequest>(), 0x40);
        assert_eq!(std::mem::offset_of!(RewardRequest, rewards), 0x28);
        assert_eq!(std::mem::size_of::<WeaponRequest>(), 0x90);
    }
}
