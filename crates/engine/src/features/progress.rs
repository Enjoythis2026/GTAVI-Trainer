use crate::layout::globals;
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{Result, model::Position, win};
use std::time::{Duration, Instant};
const CHARACTERS: [u32; 2] = [0x2fe5af54, 0x257e5bac];
const SCOPES: [u32; 2] = [0xb3634b85, 0x25350e5c];
const ATTRIBUTES: [u32; 4] = [0x9dcaff51, 0xbce54899, 0x5370ce85, 0x3fcf821a];
#[repr(C)]
struct StatKey {
    kind: u32,
    item: u32,
    scope: u32,
    index: i32,
}

pub fn attributes(api: &GameApi, character: u32, ranks: [i32; 4]) -> Result<()> {
    let index = character as usize;
    let character = *CHARACTERS.get(index).ok_or("Unknown character")?;
    for (attribute, rank) in ranks.into_iter().enumerate() {
        let rank = rank.clamp(0, 100);
        invoke!(api, RANK_SET, (), character, attribute as i32, rank)?;
        invoke!(api, RANK_SET, (), character, attribute as i32 + 30, rank)?;
        for kind in [0xe118b47e, 0x87f41b44] {
            let mut key = StatKey {
                kind,
                item: ATTRIBUTES[attribute],
                scope: SCOPES[index],
                index: -1,
            };
            if invoke!(api, STAT_SET, u8, &mut key as *mut _, rank)? == 0 {
                return Err("Attribute update rejected".into());
            }
        }
    }
    Ok(())
}

pub struct RelationshipChange {
    object: usize,
    points: i32,
    started: Instant,
}

impl RelationshipChange {
    pub fn start(api: &GameApi, points: i32) -> Result<Self> {
        let points = points.clamp(0, 100);
        let object = win::read::<usize>(api.base + globals::RELATIONSHIP_STATE)?;
        if object == 0 {
            return Err("Relationship state unavailable".into());
        }
        let high = win::read::<i32>(object + 0x188)?;
        let low = win::read::<i32>(object + 0x18c)?;
        let blocked = win::read::<u8>(object + 0x191)?;
        let result = (|| {
            win::write(object + 0x188, &high.max(points))?;
            win::write(object + 0x18c, &low.min(points))?;
            win::write(object + 0x191, &0u8)?;
            invoke!(api, RELATION_SET, (), points, 0u32)
        })();
        let restore_high = win::write(object + 0x188, &high);
        let restore_low = win::write(object + 0x18c, &low);
        let restore_block = win::write(object + 0x191, &blocked);
        restore_high?;
        restore_low?;
        restore_block?;
        result?;
        Ok(Self {
            object,
            points,
            started: Instant::now(),
        })
    }

    pub fn tick(&self, api: &GameApi) -> Result<bool> {
        if self.started.elapsed() < Duration::from_millis(250) {
            return Ok(false);
        }
        if win::read::<usize>(api.base + globals::RELATIONSHIP_STATE)? != self.object {
            return Err("Relationship owner changed".into());
        }
        let grade = match self.points {
            0..=20 => 0,
            21..=60 => 1,
            61..=85 => 2,
            _ => 3,
        };
        let blocked = win::read::<u8>(self.object + 0x191)?;
        win::write(self.object + 0x191, &0u8)?;
        let result = invoke!(api, RELATION_GRADE, (), grade);
        win::write(self.object + 0x191, &blocked)?;
        result?;
        let actual = invoke!(api, RELATION_GET, f32)?;
        if !actual.is_finite() || (actual - self.points as f32).abs() > 0.5 {
            return Err("Relationship change not confirmed".into());
        }
        Ok(true)
    }
}

pub struct CriminalRecordChange {
    character: u32,
    target: i32,
    started: Instant,
    due: Instant,
    steps: u32,
    fallback: bool,
}

impl CriminalRecordChange {
    pub fn new(character: u32, target: i32) -> Result<Self> {
        let character = *CHARACTERS
            .get(character as usize)
            .ok_or("Unknown character")?;
        if !(0..=3).contains(&target) {
            return Err("Invalid criminal record level".into());
        }
        Ok(Self {
            character,
            target,
            started: Instant::now(),
            due: Instant::now(),
            steps: 0,
            fallback: false,
        })
    }

    pub fn tick(&mut self, api: &GameApi) -> Result<bool> {
        if Instant::now() < self.due {
            return Ok(false);
        }
        let actual = invoke!(api, CRIMINAL_LEVEL, i32, self.character)?;
        let mapped = match actual {
            2 => 0,
            4 => 1,
            5 => 2,
            7 => 3,
            _ => return Err("Unexpected criminal record state".into()),
        };
        if mapped == self.target {
            return Ok(true);
        }
        if self.fallback || self.started.elapsed() > Duration::from_secs(20) {
            return Err("Criminal record change not confirmed".into());
        }
        if self.steps >= 6 {
            invoke!(
                api,
                CRIMINAL_SCORE,
                (),
                self.character,
                [-85f32, -56., -26., 0.][self.target as usize]
            )?;
            self.fallback = true;
        } else {
            if invoke!(api, CRIMINAL_STATE, i32, self.character)? == 3 {
                invoke!(api, CRIMINAL_RESET, (), self.character, 0i32)?;
            }
            let event = if mapped < self.target {
                0xa03e7082u32
            } else if actual == 4 {
                0x6d9937b9
            } else {
                0x5bf31c91
            };
            invoke!(
                api,
                CRIMINAL_TRANSITION,
                (),
                self.character,
                event,
                Position::default()
            )?;
            self.steps += 1;
        }
        self.due = Instant::now() + Duration::from_millis(1500);
        Ok(false)
    }
}
