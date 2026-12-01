//! Menu navigation and presentation, independent of the game thread.
macro_rules! page {
    ($rows:expr, $label:expr, $page:ident, $help:expr) => {
        $rows.push(Row::new($label, "›", $help, Effect::Page(Page::$page)))
    };
}

macro_rules! action {
    ($rows:expr, $label:expr, $action:expr, $help:expr) => {
        $rows.push(Row::new(
            $label,
            "",
            $help,
            Effect::Command(Command::Game($action)),
        ))
    };
}

macro_rules! setting {
    ($rows:expr, $label:expr, $value:expr, $setting:expr, $help:expr) => {
        $rows.push(Row::new(
            $label,
            format!("‹ {} ›", $value),
            $help,
            Effect::Adjust($setting),
        ))
    };
}

macro_rules! toggle {
    ($rows:expr, $state:expr, $label:expr, $assist:ident, $help:expr) => {{
        let active = $state
            .assists
            .get(&Assist::$assist)
            .copied()
            .unwrap_or(false);
        $rows.push(Row::new(
            $label,
            if active { "ON" } else { "OFF" },
            $help,
            Effect::Command(Command::Game(Action::Toggle(Assist::$assist, !active))),
        ));
    }};
}
use crate::{
    confirmation::{Confirmation, Decision, Pending},
    quick_actions::{QuickActions, Shortcut, Target},
};
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use gtavi_core::{
    model::{Action, Assist, ViewState},
    vehicles::*,
    weapons::*,
};

const TEXT: Color32 = Color32::from_rgb(236, 236, 241);
const MUTED: Color32 = Color32::from_rgb(166, 167, 183);
const PINK: Color32 = Color32::from_rgb(239, 139, 183);

#[derive(Clone, Debug)]
pub enum Command {
    Game(Action),
    Resource(usize),
    Close,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Home,
    Quick,
    Player,
    Resources,
    Movement,
    Wanted,
    Money,
    Progress,
    Vehicle,
    Spawn,
    VehicleFlags,
    Weapons,
    Travel,
    Places,
    World,
    Weather,
    Tools,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Home => "HOME",
            Self::Quick => "QUICK ACTIONS",
            Self::Player => "PLAYER",
            Self::Resources => "HEALTH & ENERGY",
            Self::Movement => "MOVEMENT",
            Self::Wanted => "POLICE",
            Self::Money => "MONEY",
            Self::Progress => "PROGRESSION",
            Self::Vehicle => "VEHICLE",
            Self::Spawn => "VEHICLE CATALOG",
            Self::VehicleFlags => "OWNERSHIP & SECURITY",
            Self::Weapons => "WEAPONS",
            Self::Travel => "TRAVEL",
            Self::Places => "SAVED PLACES",
            Self::World => "WORLD",
            Self::Weather => "WEATHER",
            Self::Tools => "TOOLS",
        }
    }
}

#[derive(Clone)]
enum Effect {
    Page(Page),
    Command(Command),
    Adjust(Setting),
    SavePlace,
    DeletePlace(String),
    Quick(Target),
    Picker(crate::picker::Kind),
}

#[derive(Clone, Copy)]
enum Setting {
    Cash,
    Wanted,
    WantedLimit,
    Speed,
    Drain,
    Recovery,
    Distance,
    Hour,
    Minute,
    Scale,
    Character,
    Rank(usize),
    Relationship,
    Record,
}

struct Row {
    label: String,
    value: String,
    help: String,
    effect: Effect,
    enabled: bool,
}

impl Row {
    fn new(
        label: impl Into<String>,
        value: impl Into<String>,
        help: impl Into<String>,
        effect: Effect,
    ) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            help: help.into(),
            effect,
            enabled: true,
        }
    }
}

#[derive(Default, Clone, Copy)]
pub struct Navigation {
    pub vertical: i32,
    pub horizontal: i32,
    pub select: bool,
    pub back: bool,
    pub add_quick: bool,
    pub remove_quick: bool,
    pub controller: bool,
}

pub struct Menu {
    page: Page,
    history: Vec<(Page, usize)>,
    selected: usize,
    search: String,
    place_name: String,
    cash: i64,
    vehicle_category: i32,
    vehicle_index: usize,
    picker: Option<crate::picker::Picker>,
    weapon_category: i32,
    weapon_index: usize,
    wanted: i32,
    wanted_limit: i32,
    speed: f32,
    drain: f32,
    recovery: f32,
    distance: f32,
    hour: i32,
    minute: i32,
    scale: f32,
    character: u32,
    ranks: [i32; 4],
    relationship: i32,
    record: i32,
    quick: QuickActions,
    confirmation: Option<Confirmation>,
    notice: String,
    quick_storage_error: Option<String>,
    mouse_selection: crate::selection::MouseSelection,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            page: Page::Home,
            history: vec![],
            selected: 0,
            search: String::new(),
            place_name: String::new(),
            cash: 10000,
            vehicle_category: -1,
            vehicle_index: 0,
            picker: None,
            weapon_category: -1,
            weapon_index: 0,
            wanted: 0,
            wanted_limit: 5,
            speed: 10.,
            drain: 1.,
            recovery: 1.,
            distance: 8.,
            hour: 12,
            minute: 0,
            scale: 1.,
            character: 0,
            ranks: [1; 4],
            relationship: 50,
            record: 0,
            quick: QuickActions::default(),
            confirmation: None,
            notice: String::new(),
            quick_storage_error: None,
            mouse_selection: crate::selection::MouseSelection::default(),
        }
    }
}

impl Menu {
    pub fn cancel_confirmation(&mut self) {
        self.confirmation = None;
        self.picker = None;
    }

    pub fn new() -> Self {
        let mut menu = Self::default();
        match QuickActions::load() {
            Ok(quick) => menu.quick = quick,
            Err(error) => {
                menu.notice = error.clone();
                menu.quick_storage_error = Some(error);
            }
        }
        menu
    }

    fn shortcut_for_row(&self, row: &Row) -> Option<Shortcut> {
        let command = match &row.effect {
            Effect::Command(command) => command.clone(),
            Effect::Adjust(setting) => Command::Game(self.setting_action(*setting)?),
            Effect::Quick(target) => {
                return Some(Shortcut {
                    label: row.label.clone(),
                    target: target.clone(),
                });
            }
            Effect::DeletePlace(name) => Command::Game(Action::DeletePlace(name.clone())),
            Effect::SavePlace if !self.place_name.trim().is_empty() => {
                Command::Game(Action::SavePlace(self.place_name.trim().into()))
            }
            _ => return None,
        };
        let target = Target::from_command(&command)?;
        let label = match &command {
            Command::Game(Action::Teleport(place)) => format!("Go to {}", place.name),
            Command::Game(Action::AddCash(amount) | Action::SetCash(amount)) => {
                format!("{} (${amount})", row.label)
            }
            Command::Game(Action::SetWanted(level) | Action::MaxWanted(level)) => {
                format!("{} ({level})", row.label)
            }
            Command::Game(Action::Clock { hour, minute }) => {
                format!("Set clock ({hour:02}:{minute:02})")
            }
            Command::Game(Action::TimeScale(scale)) => format!("Simulation speed ({scale:.2}x)"),
            Command::Game(Action::SpawnVehicle {
                model: Some(model), ..
            }) => {
                let name = VEHICLES
                    .iter()
                    .find(|entry| entry.1 == model)
                    .map_or(model.as_str(), |entry| entry.2);
                format!("Spawn {name}")
            }
            Command::Game(Action::GiveWeapon(hash)) => {
                let name = WEAPONS
                    .iter()
                    .find(|entry| entry.0 == *hash)
                    .map_or("weapon", |entry| entry.1);
                format!("Add {name}")
            }
            _ => row.label.clone(),
        };
        Some(Shortcut { label, target })
    }

    fn save_quick_actions(&mut self, updated: QuickActions, notice: &str) {
        if let Some(error) = &self.quick_storage_error {
            self.notice = format!("Quick Actions were not changed: {error}");
            return;
        }
        match updated.save() {
            Ok(()) => {
                self.quick = updated;
                self.notice = notice.into();
            }
            Err(error) => self.notice = format!("Quick Actions were not saved: {error}"),
        }
    }

    fn add_shortcut(&mut self, shortcut: Shortcut) {
        if self.quick.contains(&shortcut.target) {
            self.notice = "Already in Quick Actions".into();
            return;
        }
        let mut updated = self.quick.clone();
        if updated.add(shortcut) {
            self.save_quick_actions(updated, "Added to Quick Actions");
        } else {
            self.notice = "Quick Actions is full (128 shortcuts)".into();
        }
    }

    fn request_remove_shortcut(&mut self, shortcut: Shortcut) {
        if !self.quick.contains(&shortcut.target) {
            return;
        }
        self.confirmation = Some(Confirmation::new(
            "REMOVE QUICK ACTION",
            format!(
                "Remove {} from Quick Actions? The original action or saved place will remain available.",
                shortcut.label
            ),
            "Remove",
            Pending::RemoveShortcut(shortcut.target),
        ));
    }

    fn finish_confirmation(&mut self, decision: Decision, commands: &mut Vec<Command>) {
        if decision == Decision::Waiting {
            return;
        }
        let Some(prompt) = self.confirmation.take() else {
            return;
        };
        if decision == Decision::Cancel {
            return;
        }
        match prompt.pending {
            Pending::Execute(command) => commands.push(command),
            Pending::DeleteLocation(name) => {
                commands.push(Command::Game(Action::DeletePlace(name)))
            }
            Pending::RemoveShortcut(target) => {
                let mut updated = self.quick.clone();
                updated.remove(&target);
                self.save_quick_actions(updated, "Removed from Quick Actions");
            }
        }
    }

    fn home_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        page!(
            rows,
            "Quick actions",
            Quick,
            "Heal, repair and lose the police."
        );
        page!(
            rows,
            "Player",
            Player,
            "Health, movement, money and progression."
        );
        page!(
            rows,
            "Vehicles",
            Vehicle,
            "Your current vehicle and the vehicle catalog."
        );
        page!(
            rows,
            "Weapons",
            Weapons,
            "Browse weapons and refill ammunition."
        );
        page!(
            rows,
            "Travel",
            Travel,
            "Waypoints and your saved locations."
        );
        page!(rows, "World", World, "Time, weather and simulation speed.");
        page!(
            rows,
            "Tools",
            Tools,
            "Connection details and trainer controls."
        );

        rows
    }

    fn quick_rows(&self, state: &ViewState) -> Vec<Row> {
        self.quick
            .entries
            .iter()
            .map(|shortcut| {
                let resolved = shortcut.target.resolve(state);
                let available = match &resolved {
                    Some(Command::Game(_)) => state.ready,
                    Some(Command::Resource(_)) => state.assist_bits & 0x100 != 0,
                    _ => false,
                };
                let value = match &shortcut.target {
                    Target::Toggle(assist) => {
                        if state.assists.get(assist) == Some(&true) {
                            "ON"
                        } else {
                            "OFF"
                        }
                    }
                    Target::Resource(id @ 1..=2) => {
                        if state.assist_bits & (1 << (*id - 1)) != 0 {
                            "ON"
                        } else {
                            "OFF"
                        }
                    }
                    _ => "",
                };
                let help = if resolved.is_none() {
                    "This saved location is unavailable. Y removes the shortcut."
                } else {
                    "Select to run. Y removes this shortcut after confirmation."
                };
                let mut row = Row::new(
                    &shortcut.label,
                    value,
                    help,
                    Effect::Quick(shortcut.target.clone()),
                );
                row.enabled = available;
                row
            })
            .collect()
    }

    fn player_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        page!(
            rows,
            "Health & energy",
            Resources,
            "Resource refills and protection."
        );
        page!(
            rows,
            "Movement",
            Movement,
            "Noclip, ragdoll and visibility."
        );
        page!(rows, "Police", Wanted, "Wanted level and pursuit limits.");
        page!(
            rows,
            "Money",
            Money,
            "Apply verified inventory transactions."
        );
        page!(
            rows,
            "Progression",
            Progress,
            "Attributes, relationship and criminal record."
        );

        rows
    }

    fn resources_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        for (label, bit, id) in [("Keep health full", 1, 1), ("Keep stamina full", 2, 2)] {
            let mut row = Row::new(
                label,
                if state.assist_bits & bit != 0 {
                    "ON"
                } else {
                    "OFF"
                },
                "Requires the resource controller and a loaded player.",
                Effect::Command(Command::Resource(id)),
            );
            row.enabled = state.assist_bits & 0x100 != 0;
            rows.push(row);
        }
        let mut refill = Row::new(
            "Refill health & stamina",
            "",
            "Restore both resources once.",
            Effect::Command(Command::Resource(3)),
        );
        refill.enabled = state.assist_bits & 0x100 != 0;
        rows.push(refill);
        action!(
            rows,
            "Restore armour",
            Action::Armour,
            "Restore all supported armour parts."
        );
        toggle!(
            rows,
            state,
            "Invincible",
            Invincible,
            "Protect the current player from damage."
        );
        toggle!(
            rows,
            state,
            "Extended breath",
            LongBreath,
            "Keep the player's breath allowance extended."
        );
        setting!(
            rows,
            "Stamina drain",
            format!("{:.1}×", self.drain),
            Setting::Drain,
            "Left/right changes the rate; select applies both rates."
        );
        setting!(
            rows,
            "Stamina recovery",
            format!("{:.1}×", self.recovery),
            Setting::Recovery,
            "Left/right changes the rate; select applies both rates."
        );
        action!(
            rows,
            "Reset stamina rates",
            Action::ResetStaminaRates,
            "Restore the original stamina rates."
        );

        rows
    }

    fn movement_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        toggle!(
            rows,
            state,
            "Noclip",
            Noclip,
            "Move with W/A/S/D, Space and Ctrl; Shift speeds up."
        );
        setting!(
            rows,
            "Noclip speed",
            format!("{:.0}", self.speed),
            Setting::Speed,
            "Select applies the movement speed."
        );
        toggle!(
            rows,
            state,
            "Prevent ragdoll",
            NoRagdoll,
            "Keep the player from falling into ragdoll."
        );
        toggle!(
            rows,
            state,
            "Invisible",
            Invisible,
            "Hide the current player model."
        );

        rows
    }

    fn wanted_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        setting!(
            rows,
            "Wanted level",
            self.wanted,
            Setting::Wanted,
            "Select applies this wanted level."
        );
        setting!(
            rows,
            "Maximum wanted level",
            self.wanted_limit,
            Setting::WantedLimit,
            "Select applies the pursuit limit."
        );
        action!(
            rows,
            "Clear wanted level",
            Action::SetWanted(0),
            "Remove the current pursuit."
        );

        rows
    }

    fn money_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        setting!(
            rows,
            "Amount",
            format!("${}", self.cash),
            Setting::Cash,
            "Left/right changes the amount in steps of $1,000."
        );
        action!(
            rows,
            "Add money",
            Action::AddCash(self.cash),
            "Credit the real inventory balance and verify completion."
        );
        action!(
            rows,
            "Set balance",
            Action::SetCash(self.cash),
            "Adjust the inventory balance to the selected amount."
        );

        rows
    }

    fn progress_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        setting!(
            rows,
            "Character",
            if self.character == 0 {
                "Jason"
            } else {
                "Lucia"
            },
            Setting::Character,
            "Choose whose progression to change."
        );
        for (index, label) in ["Maximum health", "Maximum stamina", "Melee", "Focus"]
            .iter()
            .enumerate()
        {
            setting!(
                rows,
                *label,
                self.ranks[index],
                Setting::Rank(index),
                "Choose the rank, then apply attributes below."
            );
        }
        action!(
            rows,
            "Apply attributes",
            Action::Attributes {
                character: self.character,
                ranks: self.ranks
            },
            "Apply the four selected attribute ranks."
        );
        setting!(
            rows,
            "Relationship",
            self.relationship,
            Setting::Relationship,
            "Select applies the relationship value."
        );
        setting!(
            rows,
            "Criminal record",
            self.record,
            Setting::Record,
            "Select applies the record level for this character."
        );

        rows
    }

    fn vehicle_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        page!(
            rows,
            "Spawn a vehicle",
            Spawn,
            "Search the vehicle catalog."
        );
        action!(
            rows,
            "Repair vehicle",
            Action::Repair,
            "Repair the current vehicle."
        );
        action!(
            rows,
            "Refill fuel / charge",
            Action::RefillFuel,
            "Restore the current vehicle's energy."
        );
        toggle!(
            rows,
            state,
            "Unlimited fuel / charge",
            Fuel,
            "Keep vehicle energy full."
        );
        toggle!(
            rows,
            state,
            "Unlimited nitro",
            Nitro,
            "Install supported nitro and keep it charged."
        );
        toggle!(
            rows,
            state,
            "Prevent vehicle damage",
            VehicleProtection,
            "Protect the current vehicle."
        );
        toggle!(
            rows,
            state,
            "Bulletproof tyres",
            BulletproofTyres,
            "Prevent tyre punctures."
        );
        action!(
            rows,
            "Clean vehicle",
            Action::CleanVehicle,
            "Remove dirt from the current vehicle."
        );
        action!(
            rows,
            "Set vehicle upright",
            Action::UprightVehicle,
            "Recover an overturned vehicle."
        );
        action!(
            rows,
            "Start engine",
            Action::Engine(true),
            "Start the current vehicle's engine."
        );
        action!(
            rows,
            "Stop engine",
            Action::Engine(false),
            "Stop the current vehicle's engine."
        );
        page!(
            rows,
            "Ownership & security",
            VehicleFlags,
            "Tracker and registration settings."
        );

        rows
    }

    fn vehicle_flags_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        action!(
            rows,
            "Clear stolen flag",
            Action::VehicleFlag {
                kind: 0,
                value: false
            },
            "Experimental flag; this does not confirm tracker removal."
        );
        action!(
            rows,
            "Mark previously player-owned",
            Action::VehicleFlag {
                kind: 1,
                value: true
            },
            "Experimental flag; this does not register the vehicle."
        );

        rows
    }

    fn vehicle_choices(&self) -> Vec<&'static (u64, &'static str, &'static str, usize)> {
        let query = self.search.to_lowercase();
        VEHICLES
            .iter()
            .filter(|(_, model, name, category)| {
                (self.vehicle_category < 0 || *category == self.vehicle_category as usize)
                    && format!("{name} {model} {}", VEHICLE_CATEGORIES[*category])
                        .to_lowercase()
                        .contains(&query)
            })
            .collect()
    }

    fn spawn_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::new();
        let choices = self.vehicle_choices();
        let selected = choices.get(self.vehicle_index.min(choices.len().saturating_sub(1)));
        rows.push(Row::new(
            "Category",
            VEHICLE_CATEGORIES
                .get(self.vehicle_category as usize)
                .copied()
                .unwrap_or("All"),
            "Choose a category to narrow the vehicle dropdown.",
            Effect::Picker(crate::picker::Kind::VehicleCategory),
        ));
        let mut vehicle = Row::new(
            "Vehicle",
            selected.map_or("No matches", |entry| entry.2),
            format!(
                "{} matching vehicles. Open to choose; Left/Right changes pages in the dropdown.",
                choices.len()
            ),
            Effect::Picker(crate::picker::Kind::VehicleModel),
        );
        vehicle.enabled = selected.is_some();
        rows.push(vehicle);
        setting!(
            rows,
            "Spawn distance",
            format!("{:.0} m", self.distance),
            Setting::Distance,
            "Choose the distance ahead of the player."
        );
        if let Some(selected) = selected {
            action!(
                rows,
                "Spawn selected vehicle",
                Action::SpawnVehicle {
                    model: Some(selected.1.into()),
                    distance: self.distance
                },
                format!("Spawn {}. X pins this particular vehicle.", selected.2)
            );
        }
        action!(
            rows,
            "Duplicate current vehicle",
            Action::SpawnVehicle {
                model: None,
                distance: self.distance
            },
            "Spawn another instance of the current vehicle model."
        );
        if state.spawn_busy {
            action!(
                rows,
                "Cancel pending spawn",
                Action::CancelSpawn,
                "Stop waiting for the pending vehicle."
            );
        }
        rows
    }

    fn open_picker(&mut self, kind: crate::picker::Kind) {
        use crate::picker::{Kind, Picker};
        let (choices, selected) = match kind {
            Kind::VehicleCategory => (
                std::iter::once("All".to_owned())
                    .chain(VEHICLE_CATEGORIES.iter().map(|name| (*name).into()))
                    .collect(),
                (self.vehicle_category + 1) as usize,
            ),
            Kind::WeaponCategory => (
                std::iter::once("All".to_owned())
                    .chain(WEAPON_CATEGORIES.iter().map(|name| (*name).into()))
                    .collect(),
                (self.weapon_category + 1) as usize,
            ),
            Kind::WeaponModel => (
                self.weapon_choices()
                    .iter()
                    .map(|entry| entry.1.to_owned())
                    .collect(),
                self.weapon_index,
            ),
            Kind::VehicleModel => (
                self.vehicle_choices()
                    .iter()
                    .map(|entry| entry.2.to_owned())
                    .collect(),
                self.vehicle_index,
            ),
        };
        self.picker = Some(Picker {
            kind,
            choices,
            selected,
            anchor: None,
        });
    }

    fn choose_catalog_option(&mut self, kind: crate::picker::Kind, index: usize) {
        match kind {
            crate::picker::Kind::VehicleCategory => {
                self.vehicle_category = index as i32 - 1;
                self.vehicle_index = 0;
            }
            crate::picker::Kind::VehicleModel => self.vehicle_index = index,
            crate::picker::Kind::WeaponCategory => {
                self.weapon_category = index as i32 - 1;
                self.weapon_index = 0;
            }
            crate::picker::Kind::WeaponModel => self.weapon_index = index,
        }
    }

    fn weapon_choices(&self) -> Vec<&'static (u32, &'static str, usize)> {
        let query = self.search.trim().to_lowercase();
        WEAPONS
            .iter()
            .filter(|(_, name, category)| {
                (self.weapon_category < 0 || *category == self.weapon_category as usize)
                    && format!("{name} {}", WEAPON_CATEGORIES[*category])
                        .to_lowercase()
                        .contains(&query)
            })
            .collect()
    }

    fn weapons_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::new();
        let choices = self.weapon_choices();
        let selected = choices.get(self.weapon_index.min(choices.len().saturating_sub(1)));
        rows.push(Row::new(
            "Category",
            WEAPON_CATEGORIES
                .get(self.weapon_category as usize)
                .copied()
                .unwrap_or("All"),
            "Choose a category to narrow the weapon dropdown.",
            Effect::Picker(crate::picker::Kind::WeaponCategory),
        ));
        let mut weapon = Row::new(
            "Weapon",
            selected.map_or("No matches", |entry| entry.1),
            format!(
                "{} matching weapons. Left/Right changes pages in the dropdown.",
                choices.len()
            ),
            Effect::Picker(crate::picker::Kind::WeaponModel),
        );
        weapon.enabled = selected.is_some();
        rows.push(weapon);
        if let Some(selected) = selected {
            action!(
                rows,
                "Add selected weapon",
                Action::GiveWeapon(selected.0),
                format!("Add {}. X pins this particular weapon.", selected.1)
            );
        }
        action!(
            rows,
            "Refill ammunition",
            Action::RefillAmmo,
            "Refill ammunition for the current weapon."
        );
        toggle!(
            rows,
            state,
            "Unlimited ammunition",
            InfiniteAmmo,
            "Keep weapon ammunition available."
        );
        rows
    }

    fn travel_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        action!(
            rows,
            "Go to waypoint",
            Action::Waypoint,
            "Loads collision, then uses the higher terrain or water surface."
        );
        page!(
            rows,
            "Saved places",
            Places,
            "Save, revisit or remove a location."
        );
        if state.teleport_busy {
            action!(
                rows,
                "Cancel teleport",
                Action::CancelTeleport,
                "Stop the pending teleport and clear streaming focus."
            );
        }

        rows
    }

    fn places_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        rows.push(Row::new(
            "Save current location",
            "",
            "Enter a name above, then select to save.",
            Effect::SavePlace,
        ));
        for place in &state.places {
            action!(
                rows,
                &place.name,
                Action::Teleport(place.clone()),
                "Teleport to this saved location."
            );
            rows.push(Row::new(
                format!("Remove {}", place.name),
                "",
                "Delete this saved location.",
                Effect::DeletePlace(place.name.clone()),
            ));
        }

        rows
    }

    fn world_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        setting!(
            rows,
            "Hour",
            format!("{:02}", self.hour),
            Setting::Hour,
            "Select applies the selected hour and minute."
        );
        setting!(
            rows,
            "Minute",
            format!("{:02}", self.minute),
            Setting::Minute,
            "Select applies the selected hour and minute."
        );
        setting!(
            rows,
            "Simulation speed",
            format!("{:.2}×", self.scale),
            Setting::Scale,
            "Select applies the speed; 1.00 is normal."
        );
        page!(
            rows,
            "Weather",
            Weather,
            "Choose a weather type loaded by the game."
        );
        action!(
            rows,
            "Restore weather",
            Action::RestoreWeather,
            "Release the trainer's weather override."
        );
        action!(
            rows,
            "Normal simulation speed",
            Action::TimeScale(1.),
            "Return simulation speed to normal."
        );

        rows
    }

    fn weather_rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        action!(
            rows,
            "Restore weather",
            Action::RestoreWeather,
            "Release the weather override."
        );
        for &hash in &state.weather {
            action!(
                rows,
                crate::weather::name(hash),
                Action::Weather(hash),
                "Apply this loaded weather type."
            );
        }

        rows
    }

    fn tools_rows(&self, _state: &ViewState) -> Vec<Row> {
        let mut rows = Vec::with_capacity(12);

        rows.push(Row::new(
            "Close menu",
            "INS / B",
            "Return control to the game.",
            Effect::Command(Command::Close),
        ));
        rows.push(Row::new(
            "Unload trainer",
            "",
            "Restore active overrides before unloading.",
            Effect::Command(Command::Quit),
        ));

        rows
    }

    fn rows(&self, state: &ViewState) -> Vec<Row> {
        let mut rows = match self.page {
            Page::Home => self.home_rows(state),
            Page::Quick => self.quick_rows(state),
            Page::Player => self.player_rows(state),
            Page::Resources => self.resources_rows(state),
            Page::Movement => self.movement_rows(state),
            Page::Wanted => self.wanted_rows(state),
            Page::Money => self.money_rows(state),
            Page::Progress => self.progress_rows(state),
            Page::Vehicle => self.vehicle_rows(state),
            Page::VehicleFlags => self.vehicle_flags_rows(state),
            Page::Spawn => self.spawn_rows(state),
            Page::Weapons => self.weapons_rows(state),
            Page::Travel => self.travel_rows(state),
            Page::Places => self.places_rows(state),
            Page::World => self.world_rows(state),
            Page::Weather => self.weather_rows(state),
            Page::Tools => self.tools_rows(state),
        };
        for row in &mut rows {
            if matches!(row.effect, Effect::Command(Command::Game(_))) {
                row.enabled &= state.ready;
            }
        }
        rows
    }

    fn slider_setting(&self, setting: Setting) -> Option<(crate::slider::Range, f32)> {
        let (minimum, maximum, step, value) = match setting {
            Setting::Cash => (0., 10_000_000., 1000., self.cash as f32),
            Setting::Wanted => (0., 5., 1., self.wanted as f32),
            Setting::WantedLimit => (0., 5., 1., self.wanted_limit as f32),
            Setting::Speed => (1., 100., 1., self.speed),
            Setting::Drain => (0., 10., 0.1, self.drain),
            Setting::Recovery => (0., 10., 0.1, self.recovery),
            Setting::Distance => (5., 30., 1., self.distance),
            Setting::Hour => (0., 23., 1., self.hour as f32),
            Setting::Minute => (0., 59., 1., self.minute as f32),
            Setting::Scale => (0.1, 1., 0.05, self.scale),
            Setting::Rank(index) => (0., 100., 1., self.ranks[index] as f32),
            Setting::Relationship => (0., 100., 5., self.relationship as f32),
            Setting::Character | Setting::Record => return None,
        };
        Some((
            crate::slider::Range {
                minimum,
                maximum,
                step,
            },
            value,
        ))
    }

    fn drag_setting(&mut self, setting: Setting, fraction: f32) {
        let Some((range, _)) = self.slider_setting(setting) else {
            return;
        };
        let value = range.value_at(fraction);
        match setting {
            Setting::Cash => self.cash = value as i64,
            Setting::Wanted => self.wanted = value as i32,
            Setting::WantedLimit => self.wanted_limit = value as i32,
            Setting::Speed => self.speed = value,
            Setting::Drain => self.drain = value,
            Setting::Recovery => self.recovery = value,
            Setting::Distance => self.distance = value,
            Setting::Hour => self.hour = value as i32,
            Setting::Minute => self.minute = value as i32,
            Setting::Scale => self.scale = value,
            Setting::Rank(index) => self.ranks[index] = value as i32,
            Setting::Relationship => self.relationship = value as i32,
            Setting::Character | Setting::Record => {}
        }
    }

    fn change_setting(&mut self, setting: Setting, direction: i32) {
        match setting {
            Setting::Cash => {
                self.cash = (self.cash + i64::from(direction) * 1000).clamp(0, 10_000_000)
            }
            Setting::Wanted => self.wanted = (self.wanted + direction).clamp(0, 5),
            Setting::WantedLimit => self.wanted_limit = (self.wanted_limit + direction).clamp(0, 5),
            Setting::Speed => self.speed = (self.speed + direction as f32).clamp(1., 100.),
            Setting::Drain => self.drain = (self.drain + direction as f32 * 0.1).clamp(0., 10.),
            Setting::Recovery => {
                self.recovery = (self.recovery + direction as f32 * 0.1).clamp(0., 10.)
            }
            Setting::Distance => self.distance = (self.distance + direction as f32).clamp(5., 30.),
            Setting::Hour => self.hour = (self.hour + direction).rem_euclid(24),
            Setting::Minute => self.minute = (self.minute + direction).rem_euclid(60),
            Setting::Scale => self.scale = (self.scale + direction as f32 * 0.05).clamp(0.1, 1.),
            Setting::Character => self.character = 1 - self.character,
            Setting::Rank(index) => {
                self.ranks[index] = (self.ranks[index] + direction).clamp(0, 100)
            }
            Setting::Relationship => {
                self.relationship = (self.relationship + direction * 5).clamp(0, 100)
            }
            Setting::Record => self.record = (self.record + direction).clamp(0, 3),
        }
    }

    fn setting_action(&self, setting: Setting) -> Option<Action> {
        Some(match setting {
            Setting::Wanted => Action::SetWanted(self.wanted),
            Setting::WantedLimit => Action::MaxWanted(self.wanted_limit),
            Setting::Speed => Action::NoclipSpeed(self.speed),
            Setting::Drain | Setting::Recovery => Action::StaminaRates {
                drain: self.drain,
                recovery: self.recovery,
            },
            Setting::Hour | Setting::Minute => Action::Clock {
                hour: self.hour,
                minute: self.minute,
            },
            Setting::Scale => Action::TimeScale(self.scale),
            Setting::Relationship => Action::Relationship(self.relationship),
            Setting::Record => Action::CriminalRecord {
                character: self.character,
                level: self.record,
            },
            _ => return None,
        })
    }

    fn request_command(&mut self, command: Command, commands: &mut Vec<Command>) {
        if let Some(prompt) = Confirmation::for_teleport(&command) {
            self.confirmation = Some(prompt);
        } else if let Command::Game(Action::DeletePlace(name)) = command {
            self.confirmation = Some(Confirmation::new(
                "REMOVE SAVED PLACE",
                format!("Delete {name}? Any Quick Action for this place will become unavailable."),
                "Remove",
                Pending::DeleteLocation(name),
            ));
        } else {
            commands.push(command);
        }
    }

    fn activate(&mut self, effect: Effect, state: &ViewState, commands: &mut Vec<Command>) {
        self.notice.clear();
        match effect {
            Effect::Picker(kind) => self.open_picker(kind),
            Effect::Page(page) => {
                self.history.push((self.page, self.selected));
                self.page = page;
                self.selected = 0;
                self.search.clear();
            }
            Effect::Command(command) => self.request_command(command, commands),
            Effect::Quick(target) => {
                if let Some(command) = target.resolve(state) {
                    self.request_command(command, commands);
                }
            }
            Effect::Adjust(setting) => {
                if let Some(action) = self.setting_action(setting) {
                    self.request_command(Command::Game(action), commands);
                }
            }
            Effect::SavePlace => {
                if !self.place_name.trim().is_empty() {
                    self.request_command(
                        Command::Game(Action::SavePlace(self.place_name.trim().to_owned())),
                        commands,
                    );
                }
            }
            Effect::DeletePlace(name) => {
                self.request_command(Command::Game(Action::DeletePlace(name)), commands)
            }
        }
    }

    fn back(&mut self, commands: &mut Vec<Command>) {
        if let Some((page, selected)) = self.history.pop() {
            self.page = page;
            self.selected = selected;
            self.search.clear();
        } else {
            commands.push(Command::Close);
        }
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, state: &ViewState, nav: Navigation) -> Vec<Command> {
        let mut commands = Vec::new();
        let modal_open = self.confirmation.is_some() || self.picker.is_some();
        let navigating = nav.vertical != 0
            || nav.horizontal != 0
            || nav.select
            || nav.back
            || nav.add_quick
            || nav.remove_quick;
        let hover_can_select = ui.input(|input| {
            self.mouse_selection.allow_hover(
                input.pointer.hover_pos(),
                input.pointer.delta(),
                navigating,
                input.time,
            )
        });
        let interaction = if modal_open {
            Sense::hover()
        } else {
            Sense::click()
        };
        let panel = ui.max_rect().shrink(1.);
        ui.painter().rect(
            panel,
            8,
            Color32::from_rgba_unmultiplied(27, 29, 43, 215),
            Stroke::new(1.2, Color32::from_gray(160)),
            StrokeKind::Inside,
        );
        ui.set_clip_rect(panel.shrink(2.));
        let left = panel.left() + 18.;
        let top = panel.top() + 16.;
        ui.painter().text(
            Pos2::new(left, top),
            egui::Align2::LEFT_TOP,
            "GTAVI  /  TRAINER",
            FontId::proportional(15.),
            PINK,
        );
        ui.painter().text(
            Pos2::new(left, top + 27.),
            egui::Align2::LEFT_TOP,
            self.page.title(),
            FontId::proportional(24.),
            TEXT,
        );
        let input_page = matches!(self.page, Page::Spawn | Page::Weapons | Page::Places);
        if input_page {
            let rect = Rect::from_min_size(
                Pos2::new(left, top + 64.),
                Vec2::new(panel.width() - 36., 28.),
            );
            let text = if self.page == Page::Places {
                &mut self.place_name
            } else {
                &mut self.search
            };
            let response = ui.put(
                rect,
                egui::TextEdit::singleline(text)
                    .interactive(!modal_open)
                    .hint_text(if self.page == Page::Places {
                        "Location name"
                    } else {
                        "Search catalog"
                    }),
            );
            if response.changed() {
                self.selected = 0;
                self.vehicle_index = 0;
                self.weapon_index = 0;
            }
        }
        let rows = self.rows(state);
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        if nav.controller && navigating {
            ui.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
        }
        let editing = ui.ctx().egui_wants_keyboard_input();
        if !editing && !modal_open {
            if nav.back {
                self.back(&mut commands);
                return commands;
            }
            if !rows.is_empty() && nav.vertical != 0 {
                self.selected =
                    (self.selected as i32 + nav.vertical).rem_euclid(rows.len() as i32) as usize;
            }
            if let Some(shortcut) = rows
                .get(self.selected)
                .and_then(|row| self.shortcut_for_row(row))
            {
                if nav.add_quick {
                    self.add_shortcut(shortcut.clone());
                }
                if nav.remove_quick {
                    self.request_remove_shortcut(shortcut);
                }
            }
            if let Some(row) = rows.get(self.selected) {
                if let Effect::Adjust(setting) = row.effect
                    && nav.horizontal != 0
                    && row.enabled
                {
                    self.change_setting(setting, nav.horizontal);
                }
                if nav.select && row.enabled && self.confirmation.is_none() {
                    self.activate(row.effect.clone(), state, &mut commands);
                }
            }
        }
        let start_y = top + if input_page { 102. } else { 70. };
        let capacity = ((panel.bottom() - 184. - start_y) / 36.).floor().max(1.) as usize;
        let start = self.selected.saturating_sub(capacity - 1);
        for (index, row) in rows.iter().enumerate().skip(start).take(capacity) {
            let rect = Rect::from_min_size(
                Pos2::new(left, start_y + (index - start) as f32 * 36.),
                Vec2::new(panel.width() - 36., 35.),
            );
            let selected = index == self.selected;
            if selected {
                ui.painter()
                    .rect_filled(rect, 0, Color32::from_rgb(226, 225, 231));
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, Vec2::new(3., rect.height())),
                    0,
                    PINK,
                );
            }
            let color = if !row.enabled {
                MUTED
            } else if selected {
                Color32::from_rgb(31, 32, 44)
            } else {
                TEXT
            };
            let slider = match row.effect {
                Effect::Adjust(setting) => self
                    .slider_setting(setting)
                    .map(|(range, value)| (setting, range, value)),
                _ => None,
            };
            let label_right = if slider.is_some() {
                crate::slider::track(rect).left() - 10.
            } else if row.value == "ON" || row.value == "OFF" {
                rect.right() - 88.
            } else {
                rect.right() - 10.
            };
            ui.painter()
                .with_clip_rect(Rect::from_min_max(
                    rect.min,
                    Pos2::new(label_right, rect.bottom()),
                ))
                .text(
                    rect.left_center() + Vec2::new(10., 0.),
                    egui::Align2::LEFT_CENTER,
                    &row.label,
                    FontId::proportional(16.),
                    color,
                );
            if let Some((_, range, value)) = slider {
                crate::slider::draw(
                    ui.painter(),
                    crate::slider::track(rect),
                    range.fraction(value),
                    selected,
                    row.enabled,
                );
                ui.painter().text(
                    rect.right_center() - Vec2::new(10., 0.),
                    egui::Align2::RIGHT_CENTER,
                    row.value
                        .trim_matches(|c: char| c == '‹' || c == '›' || c.is_whitespace()),
                    FontId::proportional(14.),
                    color,
                );
            } else if row.value == "ON" || row.value == "OFF" {
                ui.painter().text(
                    rect.right_center() - Vec2::new(52., 0.),
                    egui::Align2::RIGHT_CENTER,
                    if row.value == "ON" { "On" } else { "Off" },
                    FontId::proportional(14.),
                    color,
                );
                crate::prompts::toggle(
                    ui.painter(),
                    Rect::from_center_size(
                        rect.right_center() - Vec2::new(26., 0.),
                        Vec2::new(36., 20.),
                    ),
                    row.value == "ON",
                    row.enabled,
                    selected,
                );
            } else {
                ui.painter()
                    .with_clip_rect(Rect::from_min_max(
                        Pos2::new(rect.left() + 115., rect.top()),
                        rect.right_bottom(),
                    ))
                    .text(
                        rect.right_center() - Vec2::new(10., 0.),
                        egui::Align2::RIGHT_CENTER,
                        if matches!(row.effect, Effect::Picker(_)) {
                            format!("{}  v", row.value)
                        } else {
                            row.value.clone()
                        },
                        FontId::proportional(14.),
                        color,
                    );
            }
            let response = ui.interact(rect, ui.id().with((self.page as u8, index)), interaction);
            if let Some((setting, _, _)) = slider {
                let track = crate::slider::track(rect);
                let drag = ui.interact(
                    track.expand2(Vec2::new(6., 11.)),
                    ui.id().with(("slider", self.page as u8, index)),
                    if row.enabled && !modal_open {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                );
                if (drag.clicked() || drag.dragged())
                    && let Some(pointer) = drag.interact_pointer_pos()
                {
                    self.selected = index;
                    self.drag_setting(setting, (pointer.x - track.left()) / track.width());
                }
            }
            if !modal_open && response.hovered() && hover_can_select {
                self.selected = index;
            }
            if response.clicked() && row.enabled && self.confirmation.is_none() {
                self.selected = index;
                if let Effect::Adjust(setting) = row.effect {
                    let pointer = response.interact_pointer_pos().unwrap_or(rect.center());
                    if slider.is_some() {
                        if pointer.x < crate::slider::track(rect).left() - 6. {
                            self.activate(row.effect.clone(), state, &mut commands);
                        }
                    } else if pointer.x > rect.right() - 32. {
                        self.change_setting(setting, 1);
                    } else if pointer.x > rect.right() - 120. {
                        self.change_setting(setting, -1);
                    } else {
                        self.activate(row.effect.clone(), state, &mut commands);
                    }
                } else {
                    self.activate(row.effect.clone(), state, &mut commands);
                    if let Some(picker) = &mut self.picker {
                        picker.anchor = Some(rect);
                    }
                }
            }
            if response.secondary_clicked()
                && row.enabled
                && !modal_open
                && let Effect::Adjust(setting) = row.effect
            {
                self.change_setting(setting, 1);
            }
        }
        let footer = panel.bottom() - 170.;
        ui.painter().line_segment(
            [
                Pos2::new(left, footer),
                Pos2::new(panel.right() - 18., footer),
            ],
            Stroke::new(1., Color32::from_white_alpha(30)),
        );
        if let Some(row) = rows.get(self.selected) {
            let galley = ui.painter().layout(
                row.help.clone(),
                FontId::proportional(13.),
                MUTED,
                panel.width() - 36.,
            );
            ui.painter()
                .galley(Pos2::new(left, footer + 10.), galley, MUTED);
        }
        let status = ui.painter().layout(
            if self.notice.is_empty() {
                state.status.clone()
            } else {
                self.notice.clone()
            },
            FontId::proportional(12.),
            PINK,
            panel.width() - 36.,
        );
        ui.painter()
            .galley(Pos2::new(left, panel.bottom() - 88.), status, PINK);
        if self.page == Page::Quick && rows.is_empty() {
            ui.painter().text(
                Pos2::new(left, start_y),
                egui::Align2::LEFT_TOP,
                "Highlight an action and press X to add a shortcut.",
                FontId::proportional(14.),
                MUTED,
            );
        }
        if let Some(shortcut) = rows
            .get(self.selected)
            .and_then(|row| self.shortcut_for_row(row))
        {
            let saved = self.quick.contains(&shortcut.target);
            let hint = if saved {
                "Remove from Quick Actions"
            } else {
                "Add to Quick Actions"
            };
            let rect = Rect::from_min_size(
                Pos2::new(left, panel.bottom() - 116.),
                Vec2::new(panel.width() - 36., 24.),
            );
            crate::prompts::labeled_button(
                ui.painter(),
                rect.left_center(),
                if saved { "Y" } else { "X" },
                hint,
                PINK,
            );
            if ui
                .interact(rect, ui.id().with("quick_action"), interaction)
                .clicked()
            {
                if saved {
                    self.request_remove_shortcut(shortcut);
                } else {
                    self.add_shortcut(shortcut);
                }
            }
        }
        let back_rect =
            Rect::from_min_size(Pos2::new(panel.right() - 70., top), Vec2::new(50., 24.));
        ui.painter().text(
            back_rect.center(),
            egui::Align2::CENTER_CENTER,
            "‹ Back",
            FontId::proportional(13.),
            TEXT,
        );
        if ui
            .interact(back_rect, ui.id().with("back"), interaction)
            .clicked()
        {
            self.back(&mut commands);
        }
        crate::prompts::navigation(ui.painter(), Pos2::new(left, panel.bottom() - 47.), TEXT);
        ui.painter().text(
            Pos2::new(left, panel.bottom() - 32.),
            egui::Align2::LEFT_TOP,
            format!(
                "{} / {}     INS · LB + RB + D-pad Down",
                self.selected + usize::from(!rows.is_empty()),
                rows.len()
            ),
            FontId::proportional(12.),
            MUTED,
        );
        if let Some(picker) = self.picker.as_mut() {
            let kind = picker.kind;
            let mut popup = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("vehicle_dropdown")
                    .max_rect(panel)
                    .layer_id(egui::LayerId::new(
                        egui::Order::Foreground,
                        ui.id().with("picker_layer"),
                    )),
            );
            let outcome = picker.draw(
                &mut popup,
                if modal_open {
                    nav
                } else {
                    Navigation::default()
                },
            );
            match outcome {
                crate::picker::Outcome::Select(index) => {
                    self.choose_catalog_option(kind, index);
                    self.picker = None;
                }
                crate::picker::Outcome::Cancel => self.picker = None,
                crate::picker::Outcome::Open => {}
            }
        }
        if let Some(prompt) = self.confirmation.as_mut() {
            let mut modal = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("confirmation")
                    .max_rect(panel)
                    .layer_id(egui::LayerId::new(
                        egui::Order::Foreground,
                        ui.id().with("confirmation_layer"),
                    )),
            );
            let decision = prompt.draw(
                &mut modal,
                if modal_open {
                    nav
                } else {
                    Navigation::default()
                },
            );
            self.finish_confirmation(decision, &mut commands);
        }

        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_restores_parent_selection_and_closes_at_root() {
        let mut menu = Menu {
            selected: 2,
            ..Default::default()
        };
        let mut commands = Vec::new();
        menu.activate(
            Effect::Page(Page::Vehicle),
            &ViewState::default(),
            &mut commands,
        );
        assert_eq!(menu.page, Page::Vehicle);
        assert_eq!(menu.selected, 0);
        menu.back(&mut commands);
        assert_eq!(menu.page, Page::Home);
        assert_eq!(menu.selected, 2);
        menu.back(&mut commands);
        assert!(matches!(commands.as_slice(), [Command::Close]));
    }

    #[test]
    fn unsupported_runtime_disables_game_actions_and_resources() {
        let menu = Menu {
            page: Page::Resources,
            ..Default::default()
        };
        let rows = menu.rows(&ViewState::default());
        for row in rows {
            if matches!(row.effect, Effect::Command(Command::Game(_))) {
                assert!(!row.enabled);
            }
            if matches!(row.effect, Effect::Command(Command::Resource(1..=3))) {
                assert!(!row.enabled);
            }
        }
    }

    #[test]
    fn catalog_filter_does_not_drop_matching_models() {
        let menu = Menu {
            page: Page::Spawn,
            search: "buffalo".into(),
            ..Default::default()
        };
        let actual = menu.vehicle_choices().len();
        assert!(menu.rows(&ViewState::default()).len() <= 6);
        let expected = VEHICLES
            .iter()
            .filter(|(_, model, name, _)| {
                format!("{model} {name}").to_lowercase().contains("buffalo")
            })
            .count();
        assert!(expected > 0);
        assert_eq!(actual, expected);
    }
    #[test]
    fn category_change_resets_model_and_filters_the_next_dropdown() {
        let mut menu = Menu {
            vehicle_index: 200,
            ..Default::default()
        };
        menu.choose_catalog_option(crate::picker::Kind::VehicleCategory, 2);
        assert_eq!(menu.vehicle_index, 0);
        let choices = menu.vehicle_choices();
        assert!(!choices.is_empty());
        assert!(choices.iter().all(|entry| entry.3 == 1));
        menu.open_picker(crate::picker::Kind::VehicleModel);
        assert_eq!(menu.picker.as_ref().unwrap().choices.len(), choices.len());
        menu.cancel_confirmation();
        assert!(menu.picker.is_none());
    }

    #[test]
    fn saved_location_quick_action_requires_confirmation_before_dispatch() {
        let place = gtavi_core::model::SavedPlace {
            name: "Beach".into(),
            position: gtavi_core::model::Position {
                x: 12.,
                y: 24.,
                z: 3.,
                reserved: 0.,
            },
            heading: 90.,
        };
        let state = ViewState {
            ready: true,
            places: vec![place.clone()],
            ..Default::default()
        };
        let mut menu = Menu::default();
        let mut commands = Vec::new();
        let effect = Effect::Quick(Target::SavedLocation("Beach".into()));
        menu.activate(effect.clone(), &state, &mut commands);
        assert!(commands.is_empty());
        assert!(menu.confirmation.is_some());
        menu.finish_confirmation(Decision::Cancel, &mut commands);
        assert!(commands.is_empty());
        menu.activate(effect, &state, &mut commands);
        menu.finish_confirmation(Decision::Accept, &mut commands);
        assert!(
            matches!(commands.as_slice(), [Command::Game(Action::Teleport(actual))] if actual == &place)
        );
        menu.finish_confirmation(Decision::Accept, &mut commands);
        assert_eq!(commands.len(), 1);
    }

    #[test]
    fn cancelling_removal_keeps_the_shortcut_and_closing_cancels_pending_teleport() {
        let mut menu = Menu::default();
        let before = menu.quick.entries.clone();
        menu.request_remove_shortcut(before[0].clone());
        assert_eq!(menu.quick.entries, before);
        menu.finish_confirmation(Decision::Cancel, &mut Vec::new());
        assert_eq!(menu.quick.entries, before);
        menu.request_command(Command::Game(Action::Waypoint), &mut Vec::new());
        menu.cancel_confirmation();
        assert!(menu.confirmation.is_none());
    }
    #[test]
    fn weapon_picker_filters_and_pins_the_selected_weapon() {
        let mut menu = Menu {
            weapon_index: 20,
            ..Default::default()
        };
        menu.choose_catalog_option(crate::picker::Kind::WeaponCategory, 2);
        assert_eq!(menu.weapon_category, 1);
        assert_eq!(menu.weapon_index, 0);
        let choices = menu.weapon_choices();
        assert!(!choices.is_empty());
        assert!(choices.iter().all(|entry| entry.2 == 1));
        menu.choose_catalog_option(crate::picker::Kind::WeaponModel, 1);
        let rows = menu.weapons_rows(&ViewState::default());
        let shortcut = menu.shortcut_for_row(&rows[2]).unwrap();
        assert_eq!(
            shortcut.target,
            Target::Action(Action::GiveWeapon(choices[1].0))
        );
        assert_eq!(shortcut.label, format!("Add {}", choices[1].1));
        menu.search = "no weapon matches this search".into();
        let rows = menu.weapons_rows(&ViewState::default());
        assert!(!rows[1].enabled);
        assert!(!rows.iter().any(|row| matches!(
            row.effect,
            Effect::Command(Command::Game(Action::GiveWeapon(_)))
        )));
    }
}
