//! Build-specific relative addresses for the validated Scarlett 1.0.2.1 image.
//! These are RVAs, never absolute addresses. Resolve them through GameApi.

pub mod workers {
    pub const RAGDOLL_COMPONENT: usize = 0x050f21c0;
    pub const BREATH_COMPONENT: usize = 0x05049640;
    pub const DEFAULT_BREATH_LIMIT: usize = 0x00a78f00;
    pub const TYRE_COMPONENT: usize = 0x0515d910;
    pub const PED_PROTECTION: usize = 0x051ccaf0;
    pub const SCRIPT_OWNER: usize = 0x011712a0;
    pub const DAMAGE_COMPONENT: usize = 0x003ddb40;
    pub const INVENTORY_COMPONENT: usize = 0x004dd470;
    pub const ACTIVE_WEAPON: usize = 0x052da260;
    pub const SET_RAGDOLL_MODE: usize = 0x00ec7d40;
    pub const VEHICLE_MOD_COMPONENT: usize = 0x04e681d0;
    pub const VEHICLE_MOD_PART: usize = 0x01244dc0;
    pub const PLAYER_INVENTORY: usize = 0x02ede700;
    pub const INVENTORY_BALANCE: usize = 0x00b1ef00;
    pub const ITEM_DEFINITION: usize = 0x03338d40;
    pub const INVENTORY_SEARCH_CALLBACK: usize = 0x02eb7310;
    pub const SEARCH_INVENTORY: usize = 0x02eb7360;
    pub const SUBMIT_REWARD: usize = 0x01bdfab0;
    pub const SUBMIT_WEAPON: usize = 0x02ee4c60;
    pub const SUBMIT_VEHICLE: usize = 0x04abe250;
    pub const ENTITY_HANDLE: usize = 0x002a6520;
    pub const ENTITY_POINTER: usize = 0x007ba630;
}

pub mod globals {
    pub const REWARD_REQUEST_VTABLE: usize = 0x0670ed20;
    pub const INVALID_TRANSACTION: usize = 0x0ab3cd80;
    pub const VEHICLE_POOL: usize = 0x0abbe8c8;
    pub const RELATIONSHIP_STATE: usize = 0x0a94b7a8;
    pub const WEATHER_COUNT: usize = 0x0ab45e80;
    pub const WEATHER_TABLE: usize = 0x0ab45eb8;
    pub const TIME_SCALE: usize = 0x06dd88f4;
    pub const WEATHER_FROZEN: usize = 0x0ab461d0;
}
