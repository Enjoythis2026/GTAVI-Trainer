use crate::layout::globals;
use crate::{invoke, profile::*, runtime::GameApi};
use gtavi_core::{Result, model::ViewState, win};
#[derive(Default)]
pub struct WorldOverrides {
    time_scale: Option<f32>,
    weather: Option<(u32, u32, f32, u8)>,
}

impl WorldOverrides {
    pub fn refresh(api: &GameApi, view: &mut ViewState) -> Result<()> {
        view.hour = invoke!(api, GET_HOURS, i32)?;
        view.minute = invoke!(api, GET_MINUTES, i32)?;
        let count = win::read::<u32>(api.base + globals::WEATHER_COUNT)?;
        let table = win::read::<usize>(api.base + globals::WEATHER_TABLE)?;
        if count > 512 || table == 0 {
            return Err("Weather table unavailable".into());
        }
        let mut types = vec![];
        for i in 0..count {
            let hash = win::read::<u32>(table + i as usize * 0x38)?;
            if hash != 0 && !types.contains(&hash) {
                types.push(hash)
            }
        }
        view.weather = types;
        Ok(())
    }

    pub fn clock(&self, api: &GameApi, hour: i32, minute: i32) -> Result<()> {
        if !(0..24).contains(&hour) || !(0..60).contains(&minute) {
            return Err("Invalid clock time".into());
        }
        invoke!(api, SET_CLOCK, (), hour, minute, 0i32, true)
    }

    pub fn time_scale(&mut self, api: &GameApi, value: f32) -> Result<()> {
        if !value.is_finite() || !(0.1..=1.).contains(&value) {
            return Err("Time scale must be between 0.1 and 1".into());
        }
        if self.time_scale.is_none() {
            let previous = win::read::<f32>(api.base + globals::TIME_SCALE)?;
            if !previous.is_finite() {
                return Err("Original time scale unavailable".into());
            }
            self.time_scale = Some(previous)
        }
        invoke!(api, SET_TIME_SCALE, (), value)
    }

    pub fn weather(&mut self, api: &GameApi, hash: u32) -> Result<()> {
        if self.weather.is_none() {
            let (mut previous, mut next, mut blend) = (0u32, 0u32, 0f32);
            invoke!(
                api,
                GET_WEATHER,
                (),
                &mut previous as *mut _,
                &mut next as *mut _,
                &mut blend as *mut _
            )?;
            self.weather = Some((
                previous,
                next,
                blend,
                win::read(api.base + globals::WEATHER_FROZEN)?,
            ));
        }
        invoke!(api, SET_WEATHER, (), hash, hash, 0f32, true)
    }

    pub fn restore_weather(&mut self, api: &GameApi) -> Result<()> {
        if let Some((previous, next, blend, frozen)) = self.weather {
            invoke!(api, SET_WEATHER, (), previous, next, blend, frozen != 0)?;
            self.weather = None;
        }
        Ok(())
    }

    pub fn restore(&mut self, api: &GameApi) -> Result<()> {
        self.restore_weather(api)?;
        if let Some(scale) = self.time_scale {
            invoke!(api, SET_TIME_SCALE, (), scale)?;
            self.time_scale = None;
        }
        Ok(())
    }
}
