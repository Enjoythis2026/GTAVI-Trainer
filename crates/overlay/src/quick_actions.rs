//! Persisted shortcuts. Toggle state and saved locations resolve at activation time.
use crate::menu::Command;
use gtavi_core::{
    Result,
    model::{Action, Assist, ViewState},
    storage,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    Action(Action),
    Toggle(Assist),
    Resource(u8),
    SavedLocation(String),
}
impl Target {
    pub fn from_command(command: &Command) -> Option<Self> {
        match command {
            Command::Game(Action::Shutdown) => None,
            Command::Game(Action::Teleport(place)) => Some(Self::SavedLocation(place.name.clone())),
            Command::Game(Action::Toggle(assist, _)) => Some(Self::Toggle(*assist)),
            Command::Game(action) => Some(Self::Action(action.clone())),
            Command::Resource(id @ 1..=3) => Some(Self::Resource(*id as u8)),
            _ => None,
        }
    }
    pub fn resolve(&self, state: &ViewState) -> Option<Command> {
        match self {
            Self::Action(Action::Shutdown) => None,
            Self::Action(action) => Some(Command::Game(action.clone())),
            Self::Toggle(assist) => Some(Command::Game(Action::Toggle(
                *assist,
                !state.assists.get(assist).copied().unwrap_or(false),
            ))),
            Self::Resource(id @ 1..=3) => Some(Command::Resource(*id as usize)),
            Self::Resource(_) => None,
            Self::SavedLocation(name) => state
                .places
                .iter()
                .find(|place| place.name == *name)
                .map(|place| Command::Game(Action::Teleport(place.clone()))),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shortcut {
    pub label: String,
    pub target: Target,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QuickActions {
    version: u32,
    pub entries: Vec<Shortcut>,
}
impl Default for QuickActions {
    fn default() -> Self {
        Self {
            version: 1,
            entries: vec![
                Shortcut {
                    label: "Restore health & stamina".into(),
                    target: Target::Resource(3),
                },
                Shortcut {
                    label: "Repair vehicle".into(),
                    target: Target::Action(Action::Repair),
                },
                Shortcut {
                    label: "Clear wanted level".into(),
                    target: Target::Action(Action::SetWanted(0)),
                },
                Shortcut {
                    label: "Go to waypoint".into(),
                    target: Target::Action(Action::Waypoint),
                },
            ],
        }
    }
}
impl QuickActions {
    pub fn load() -> Result<Self> {
        let path = storage::directory().join("quick-actions.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        if std::fs::metadata(&path)
            .map_err(|error| error.to_string())?
            .len()
            > 1024 * 1024
        {
            return Err("Quick Actions file is too large".into());
        }
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        Self::decode(&bytes)
    }
    fn decode(bytes: &[u8]) -> Result<Self> {
        let saved: Self = serde_json::from_slice(bytes)
            .map_err(|error| format!("Cannot read Quick Actions: {error}"))?;
        if saved.version != 1 || saved.entries.len() > 128 {
            return Err("Unsupported Quick Actions file".into());
        }
        for (index, entry) in saved.entries.iter().enumerate() {
            if entry.label.is_empty()
                || entry.label.len() > 256
                || matches!(
                    entry.target,
                    Target::Action(Action::Shutdown) | Target::Resource(0 | 4..=255)
                )
            {
                return Err("Invalid Quick Action".into());
            }
            if saved.entries[..index]
                .iter()
                .any(|old| old.target == entry.target)
            {
                return Err("Duplicate Quick Action".into());
            }
        }
        Ok(saved)
    }
    pub fn contains(&self, target: &Target) -> bool {
        self.entries.iter().any(|entry| entry.target == *target)
    }
    pub fn add(&mut self, shortcut: Shortcut) -> bool {
        if self.contains(&shortcut.target) || self.entries.len() >= 128 {
            return false;
        }
        self.entries.push(shortcut);
        true
    }
    pub fn remove(&mut self, target: &Target) {
        self.entries.retain(|entry| entry.target != *target);
    }
    pub fn save(&self) -> Result<()> {
        storage::write_json("quick-actions.json", self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtavi_core::model::{Position, SavedPlace};

    #[test]
    fn toggle_shortcut_uses_current_state() {
        let target =
            Target::from_command(&Command::Game(Action::Toggle(Assist::Fuel, true))).unwrap();
        let mut state = ViewState::default();
        assert!(matches!(
            target.resolve(&state),
            Some(Command::Game(Action::Toggle(Assist::Fuel, true)))
        ));
        state.assists.insert(Assist::Fuel, true);
        assert!(matches!(
            target.resolve(&state),
            Some(Command::Game(Action::Toggle(Assist::Fuel, false)))
        ));
    }

    #[test]
    fn saved_location_is_resolved_by_name_and_missing_locations_do_not_teleport() {
        let target = Target::SavedLocation("Beach".into());
        let mut state = ViewState::default();
        assert!(target.resolve(&state).is_none());
        state.places.push(SavedPlace {
            name: "Beach".into(),
            position: Position {
                x: 10.,
                y: 20.,
                z: 2.,
                reserved: 0.,
            },
            heading: 90.,
        });
        assert!(matches!(
            target.resolve(&state),
            Some(Command::Game(Action::Teleport(place))) if place.position.x == 10.
        ));
        state.places[0].position.x = 40.;
        assert!(matches!(
            target.resolve(&state),
            Some(Command::Game(Action::Teleport(place))) if place.position.x == 40.
        ));
    }

    #[test]
    fn persistence_keeps_empty_lists_and_rejects_duplicates() {
        let mut quick = QuickActions::default();
        let shortcut = quick.entries[0].clone();
        assert!(!quick.add(shortcut.clone()));
        quick.entries.clear();
        let encoded = serde_json::to_vec(&quick).unwrap();
        assert!(QuickActions::decode(&encoded).unwrap().entries.is_empty());
        quick.entries = vec![shortcut.clone(), shortcut];
        assert!(QuickActions::decode(&serde_json::to_vec(&quick).unwrap()).is_err());
    }
}
