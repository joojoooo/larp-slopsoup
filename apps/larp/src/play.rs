use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};
use larp_core::{Config, startup};

use crate::Console;

const GAME: &str = "game_scarlett_master.exe";

pub(crate) fn saved_console() -> Option<Console> {
    match startup::value("console")? {
        "series-x" => Some(Console::SeriesX),
        "series-s" => Some(Console::SeriesS),
        _ => None,
    }
}

fn ask(prompt: &str) -> io::Result<Option<String>> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer)? == 0 {
        return Ok(None);
    }
    Ok(Some(answer.trim().trim_matches('"').to_owned()))
}

fn choose_game(root: &Path) -> Result<Option<PathBuf>> {
    if let Some(folder) = Config::load()?.game_dir {
        if folder.join(GAME).is_file() {
            return Ok(Some(folder));
        }
        println!("Game executable missing from {}.", folder.display());
    }
    while let Some(answer) = ask("Folder containing game_scarlett_master.exe (Enter to cancel): ")?
    {
        if answer.is_empty() {
            break;
        }
        let folder = root.join(answer);
        if folder.join(GAME).is_file() {
            return Ok(Some(folder));
        }
        println!("No {GAME} in {}.", folder.display());
    }
    Ok(None)
}

fn choose_console() -> io::Result<Option<Console>> {
    while let Some(answer) = ask("Console mode [S] Series S or [X] Series X (Enter for X): ")? {
        match answer.to_ascii_lowercase().as_str() {
            "s" | "series-s" => return Ok(Some(Console::SeriesS)),
            "" | "x" | "series-x" => return Ok(Some(Console::SeriesX)),
            _ => println!("Enter S or X."),
        }
    }
    Ok(None)
}

pub(crate) fn run(setup_only: bool) -> Result<()> {
    let path = startup::file().expect("settings initialized");
    let root = path.parent().context("locating the runtime directory")?;
    let Some(game) = choose_game(root)? else {
        return Ok(());
    };
    let console = match saved_console() {
        Some(mode) => mode,
        None => match choose_console()? {
            Some(mode) => mode,
            None => return Ok(()),
        },
    };
    let mode = match console {
        Console::SeriesS => "series-s",
        Console::SeriesX => "series-x",
    };
    if saved_console().is_none() || Config::load()?.game_dir.as_deref() != Some(&game) {
        let game_dir = game
            .to_str()
            .context("the game folder is not valid Unicode")?;
        larp_hle::settings::save_launch(game_dir, mode)?;
    }
    if setup_only {
        println!("Settings saved in {}", path.display());
        return Ok(());
    }

    let logs = root.join("logs");
    larp_core::ensure_outside_repo(&logs)?;
    std::fs::create_dir_all(&logs)?;
    let log_file = logs.join("play.log");
    larp_core::ensure_outside_repo(&log_file)?;
    let log = std::fs::File::create(&log_file)?;
    println!("Game: {} ({mode})", game.display());
    println!("Log: {}", log_file.display());
    let mut command = Command::new(std::env::current_exe()?);
    command
        .arg("--settings")
        .arg(path)
        .arg("run")
        .arg(game.join(GAME))
        .arg("--execute");
    if startup::value("show_intro") == Some("0") {
        command.args(["--", "-skipToIIS"]);
    }
    let status = command
        .current_dir(root)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .status()
        .context("starting the game process")?;
    if !status.success() {
        println!("Exit {status}. See {}", log_file.display());
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}
