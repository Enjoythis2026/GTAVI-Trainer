use serde::{Deserialize, Serialize};
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entity {
    pub low: u64,
    pub high: u64,
}

impl Entity {
    pub fn valid(self) -> bool {
        self.low != 0 || self.high != 0
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub reserved: f32,
}

impl Position {
    pub fn finite(self) -> bool {
        [self.x, self.y, self.z].iter().all(|n| n.is_finite())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPlace {
    pub name: String,
    pub position: Position,
    pub heading: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Assist {
    Invincible,
    InfiniteAmmo,
    NoRagdoll,
    Invisible,
    LongBreath,
    BulletproofTyres,
    Noclip,
    Nitro,
    Fuel,
    VehicleProtection,
}

impl Assist {
    pub fn label(self) -> &'static str {
        match self {
            Self::Invincible => "Invincibility",
            Self::InfiniteAmmo => "Unlimited ammunition",
            Self::NoRagdoll => "Prevent ragdoll",
            Self::Invisible => "Invisibility",
            Self::LongBreath => "Extended breath",
            Self::BulletproofTyres => "Bulletproof tyres",
            Self::Noclip => "Free movement",
            Self::Nitro => "Unlimited nitro",
            Self::Fuel => "Unlimited fuel",
            Self::VehicleProtection => "Vehicle damage protection",
        }
    }

    pub const ALL: [Self; 10] = [
        Self::Invincible,
        Self::InfiniteAmmo,
        Self::NoRagdoll,
        Self::Invisible,
        Self::LongBreath,
        Self::BulletproofTyres,
        Self::Noclip,
        Self::Nitro,
        Self::Fuel,
        Self::VehicleProtection,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Toggle(Assist, bool),
    Heal,
    Stamina,
    Armour,
    Repair,
    RefillAmmo,
    RefillFuel,
    Engine(bool),
    CleanVehicle,
    UprightVehicle,
    Waypoint,
    CancelTeleport,
    SavePlace(String),
    DeletePlace(String),
    Teleport(SavedPlace),
    StaminaRates {
        drain: f32,
        recovery: f32,
    },
    ResetStaminaRates,
    NoclipSpeed(f32),
    SetWanted(i32),
    MaxWanted(i32),
    SetCash(i64),
    AddCash(i64),
    GiveWeapon(u32),
    SpawnVehicle {
        model: Option<String>,
        distance: f32,
    },
    CancelSpawn,
    Clock {
        hour: i32,
        minute: i32,
    },
    TimeScale(f32),
    Weather(u32),
    RestoreWeather,
    Attributes {
        character: u32,
        ranks: [i32; 4],
    },
    Relationship(i32),
    CriminalRecord {
        character: u32,
        level: i32,
    },
    VehicleFlag {
        kind: u8,
        value: bool,
    },
    Shutdown,
}

#[derive(Clone, Debug)]
pub struct ViewState {
    pub ready: bool,
    pub status: String,
    pub assists: std::collections::HashMap<Assist, bool>,
    pub places: Vec<SavedPlace>,
    pub weather: Vec<u32>,
    pub hour: i32,
    pub minute: i32,
    pub spawn_busy: bool,
    pub teleport_busy: bool,
    pub assist_bits: usize,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            ready: false,
            status: "Waiting for game runtime".into(),
            assists: Default::default(),
            places: vec![],
            weather: vec![],
            hour: 12,
            minute: 0,
            spawn_busy: false,
            teleport_busy: false,
            assist_bits: 0,
        }
    }
}

#[derive(Default)]
pub struct ShortcutLatch {
    insert: bool,
    chord: bool,
}

impl ShortcutLatch {
    pub fn update(&mut self, focused: bool, insert: bool, chord: bool) -> bool {
        let edge = (insert && !self.insert) || (chord && !self.chord);
        self.insert = insert;
        self.chord = chord;
        focused && edge
    }
}

pub fn surface_height(terrain: f32, water: Option<f32>, clearance: f32) -> Option<f32> {
    if !terrain.is_finite() || !clearance.is_finite() || clearance < 0.0 {
        return None;
    }
    let value = terrain.max(water.filter(|v| v.is_finite()).unwrap_or(terrain)) + clearance;
    value.is_finite().then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn abi() {
        assert_eq!(std::mem::size_of::<Entity>(), 16);
        assert_eq!(std::mem::align_of::<Entity>(), 16);
        assert_eq!(std::mem::size_of::<Position>(), 16);
    }
    #[test]
    fn water_and_land() {
        assert_eq!(surface_height(-12., Some(0.), 0.5), Some(0.5));
        assert_eq!(surface_height(12., Some(0.), 1.), Some(13.));
        assert_eq!(surface_height(4., Some(8.), 0.5), Some(8.5));
        assert_eq!(surface_height(f32::NAN, Some(0.), 1.), None);
        assert_eq!(surface_height(4., Some(f32::NAN), 1.), Some(5.));
    }
    #[test]
    fn shortcuts() {
        let mut s = ShortcutLatch::default();
        assert!(s.update(true, true, false));
        assert!(!s.update(true, true, false));
        assert!(!s.update(false, false, false));
        assert!(!s.update(false, true, true));
        assert!(!s.update(true, true, true));
        assert!(!s.update(true, false, false));
        assert!(s.update(true, false, true));
    }
}
