//! `qtask connect`: tells a panel in another machine how this one is doing.

mod service;

use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::system::{self, Sampler};
use crate::text::say;

pub fn run(address: Option<String>) -> Result<()> {
    let address = remember(address)?;
    let Address { url, key } = Address::parse(&address)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();

    let mut sampler = Sampler::new()?;
    let mut connected = None;
    say(&format!("Sending to {url}, press Ctrl+C to stop"));
    loop {
        thread::sleep(system::PERIOD);
        let result = agent
            .post(format!("{url}/api/machine"))
            .header("X-Key", &key)
            .send_json(sampler.sample());
        match result {
            Ok(_) if connected != Some(true) => {
                say("Connected");
                connected = Some(true);
            }
            Ok(_) => {}
            Err(ureq::Error::StatusCode(401)) => {
                bail!("wrong key; copy the address again from the panel")
            }
            // The other machine may be asleep or the panel closed: keep trying.
            Err(error) if connected != Some(false) => {
                eprintln!("No answer, trying again until there is one: {error}");
                connected = Some(false);
            }
            Err(_) => {}
        }
    }
}

/// Keeps it running in the background, now and every time the user logs in.
pub fn install(address: Option<String>) -> Result<()> {
    remember(address)?;
    let path = service::install()?;
    println!("Running in the background, also after a restart ({path})");
    println!("To stop it: qtask connect --uninstall");
    Ok(())
}

pub fn uninstall() -> Result<()> {
    if service::uninstall()? {
        println!("It no longer runs in the background");
    } else {
        println!("It was not installed");
    }
    Ok(())
}

/// Saves a new address for the next time, or brings back the last one.
fn remember(address: Option<String>) -> Result<String> {
    let mut config = Config::load()?;
    if let Some(address) = address {
        Address::parse(&address)?;
        if config.connect.address != address {
            config.connect.address = address;
            config.save()?;
        }
    }
    if config.connect.address.is_empty() {
        bail!("which panel? Press r in `qtask panel` to see its address")
    }
    Ok(config.connect.address)
}

#[derive(Debug, PartialEq, Eq)]
struct Address {
    url: String,
    key: String,
}

impl Address {
    fn parse(text: &str) -> Result<Self> {
        let (url, key) = text
            .split_once('#')
            .filter(|(_, key)| !key.is_empty())
            .context("the address has no key: copy all of it, with what follows the #, and put quotes around it")?;
        let url = url.trim_end_matches('/');
        let url = if url.contains("://") {
            url.to_owned()
        } else {
            format!("http://{url}")
        };
        Ok(Self {
            url,
            key: key.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_can_be_copied_or_typed() {
        let expected = Address {
            url: "http://192.168.0.2:7979".into(),
            key: "abc".into(),
        };
        for text in ["http://192.168.0.2:7979/#abc", "192.168.0.2:7979#abc"] {
            assert_eq!(Address::parse(text).unwrap(), expected);
        }
        assert!(Address::parse("http://192.168.0.2:7979/").is_err());
        assert!(Address::parse("http://192.168.0.2:7979/#").is_err());
    }
}
