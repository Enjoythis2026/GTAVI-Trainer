#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bridge;
mod controller;
mod profile;
mod session;
mod stats;

pub type Result<T> = std::result::Result<T, String>;

fn execute() -> Result<()> {
    let mut inspect = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--inspect" => inspect = true,
            "--version" | "-V" => {
                println!("GTAVI Trainer {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--game-exe" => {
                profile::set_host(arguments.next().ok_or("Missing game executable path")?)?
            }
            "--help" | "-h" => {
                println!(
                    "GTAVI Trainer\n  --game-exe PATH  Select a specific VIctory runner\n  --inspect        Read validated player resources without modifying them"
                );
                return Ok(());
            }
            _ => return Err(format!("Unknown argument: {argument}")),
        }
    }
    if inspect {
        let game = session::GameSession::find()?;
        let player = game.snapshot()?;
        println!(
            "pid={} health={}/{} health_cache={} stamina={}/{} stamina_cache={}",
            game.pid,
            player.health.value,
            player.health.cap,
            player.health.cached,
            player.stamina.value,
            player.stamina.cap,
            player.stamina.cached
        );
        Ok(())
    } else {
        controller::run()
    }
}

fn main() {
    if let Err(error) = execute() {
        eprintln!("GTAVI Trainer: {error}");
        std::process::exit(1);
    }
}
