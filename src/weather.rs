//! Forecast from Open-Meteo, which needs no account.

use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{NaiveDateTime, Timelike};
use serde::Deserialize;

use crate::config::Place;
use crate::lang::Lang;

/// From this chance on, rain is worth a mention.
const LIKELY_RAIN: u8 = 40;

#[derive(Debug, Clone)]
pub struct Weather {
    pub temperature: f32,
    pub feels_like: f32,
    code: u8,
    pub today: (f32, f32),
    pub tomorrow: (f32, f32),
    pub hours: Vec<Hour>,
}

#[derive(Debug, Clone, Copy)]
pub struct Hour {
    pub hour: u32,
    pub temperature: f32,
    pub rain: u8,
}

impl Weather {
    #[cfg(test)]
    pub fn sample() -> Self {
        Self {
            temperature: 9.4,
            feels_like: 6.0,
            code: 2,
            today: (3.0, 11.0),
            tomorrow: (5.0, 12.0),
            hours: (0..12)
                .map(|index| Hour {
                    hour: (14 + index) % 24,
                    temperature: 9.0 - index as f32 / 3.0,
                    rain: if index == 4 { 70 } else { 5 },
                })
                .collect(),
        }
    }

    pub fn rain(&self, lang: Lang) -> String {
        match self.hours.iter().find(|hour| hour.rain >= LIKELY_RAIN) {
            None => {
                let hours = self.hours.len();
                lang.pick(
                    format!("No rain in the next {hours} h"),
                    format!("Sin lluvia en las próximas {hours} h"),
                )
            }
            Some(Hour { hour, rain, .. }) => lang.pick(
                format!("Rain likely around {hour}:00 ({rain} %)"),
                format!("Lluvia probable hacia las {hour}:00 ({rain} %)"),
            ),
        }
    }

    pub fn sky(&self, lang: Lang) -> &'static str {
        // WMO weather codes.
        match self.code {
            0 => lang.pick("clear", "despejado"),
            1 => lang.pick("mostly clear", "casi despejado"),
            2 => lang.pick("partly cloudy", "nubes y claros"),
            3 => lang.pick("overcast", "nublado"),
            45 | 48 => lang.pick("fog", "niebla"),
            51..=57 => lang.pick("drizzle", "llovizna"),
            61 | 80 => lang.pick("light rain", "lluvia débil"),
            63 | 81 => lang.pick("rain", "lluvia"),
            65 | 82 => lang.pick("heavy rain", "lluvia fuerte"),
            66 | 67 => lang.pick("freezing rain", "lluvia helada"),
            71..=77 | 85 | 86 => lang.pick("snow", "nieve"),
            95..=99 => lang.pick("thunderstorm", "tormenta"),
            _ => "",
        }
    }

    pub fn rain_is_likely(&self) -> bool {
        self.hours.iter().any(|hour| hour.rain >= LIKELY_RAIN)
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into()
}

pub fn find(name: &str, lang: Lang) -> Result<Place> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        results: Vec<Found>,
    }
    #[derive(Deserialize)]
    struct Found {
        name: String,
        latitude: f64,
        longitude: f64,
    }

    let answer: Answer = agent()
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query("name", name)
        .query("count", "1")
        .query("language", lang.code())
        .call()
        .context(lang.pick("cannot look for the city", "no puedo buscar la ciudad"))?
        .body_mut()
        .read_json()?;
    let found = answer.results.into_iter().next().with_context(|| {
        lang.pick(
            format!("cannot find “{name}”"),
            format!("no encuentro «{name}»"),
        )
    })?;
    Ok(Place {
        name: found.name,
        latitude: found.latitude,
        longitude: found.longitude,
    })
}

pub fn fetch(place: &Place) -> Result<Weather> {
    let answer: Forecast = agent()
        .get("https://api.open-meteo.com/v1/forecast")
        .query("latitude", place.latitude.to_string())
        .query("longitude", place.longitude.to_string())
        .query(
            "current",
            "temperature_2m,apparent_temperature,weather_code",
        )
        .query("hourly", "temperature_2m,precipitation_probability")
        .query("daily", "temperature_2m_max,temperature_2m_min")
        .query("forecast_hours", "12")
        .query("forecast_days", "2")
        .query("timezone", "auto")
        .call()
        .context("cannot get the forecast")?
        .body_mut()
        .read_json()
        .context("the forecast is not readable")?;
    answer.into_weather()
}

#[derive(Deserialize)]
struct Forecast {
    current: Current,
    hourly: Hourly,
    daily: Daily,
}

#[derive(Deserialize)]
struct Current {
    temperature_2m: f32,
    apparent_temperature: f32,
    weather_code: u8,
}

#[derive(Deserialize)]
struct Hourly {
    time: Vec<String>,
    temperature_2m: Vec<Option<f32>>,
    precipitation_probability: Vec<Option<u8>>,
}

#[derive(Deserialize)]
struct Daily {
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
}

impl Forecast {
    fn into_weather(self) -> Result<Weather> {
        let day = |index: usize| {
            let min = self.daily.temperature_2m_min.get(index)?;
            let max = self.daily.temperature_2m_max.get(index)?;
            Some((*min, *max))
        };
        let hours = self
            .hourly
            .time
            .iter()
            .zip(&self.hourly.temperature_2m)
            .zip(&self.hourly.precipitation_probability)
            .filter_map(|((time, temperature), rain)| {
                let time = NaiveDateTime::parse_from_str(time, "%Y-%m-%dT%H:%M").ok()?;
                Some(Hour {
                    hour: time.hour(),
                    temperature: (*temperature)?,
                    rain: (*rain)?,
                })
            })
            .collect();
        Ok(Weather {
            temperature: self.current.temperature_2m,
            feels_like: self.current.apparent_temperature,
            code: self.current.weather_code,
            today: day(0).context("the forecast has no data for today")?,
            tomorrow: day(1).context("the forecast has no data for tomorrow")?,
            hours,
        })
    }
}
