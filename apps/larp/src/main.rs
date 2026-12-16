//! `larp`: the command-line front end.
//!
//! Every command reads the user's own files and writes only to stdout or to
//! the user's cache directory (outside the repository).

mod advisor;
mod agility;
mod census;
mod copyback;
mod dpi;
mod heap_events;
mod hooks;
mod inspect;
mod mips;
mod mods;
#[cfg(windows)]
mod nvprofile;
mod pieces;
mod play;
mod run;
mod shader;
mod subrender;
mod translate;
mod ziplogs;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};

/// The process's allocator: mimalloc, whose per-thread heaps keep the
/// translation workers and the recording threads from queueing on the
/// system heap's locks (one 19,077-shader translation on 20 threads, median
/// of five: 233.0 s on the system heap, 136.4 s on mimalloc, for some 650 MB
/// more peak commit while it runs). It replaces no `malloc`: what
/// goes through Rust's allocator (ours, and `XMemAllocDefault`'s blocks)
/// comes from mimalloc, while the title's CRT `malloc`, `XMemVirtualAlloc`,
/// the graphics runtime and the driver keep the system's heaps and
/// `VirtualAlloc`, and no block is freed by an allocator other than its
/// own. Its memory comes from `VirtualAlloc` with no fixed address (at most
/// a hint from 2 TiB up), so it takes nothing the loader or XMem asks for by
/// address, and its blocks stay above 2^40 as the system heap's do; freed
/// pages are decommitted after `MIMALLOC_PURGE_DELAY` (1000 ms by default).
#[cfg(not(feature = "diagnostics"))]
#[global_allocator]
static HEAP: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// In diagnostics builds every block of ours is counted on its way to
/// mimalloc (`larp_gpu` `copystat`'s memory lines).
#[cfg(feature = "diagnostics")]
#[global_allocator]
static HEAP: larp_gpu::Counting<mimalloc::MiMalloc> = larp_gpu::Counting(mimalloc::MiMalloc);

#[derive(Parser)]
#[command(
    name = "larp",
    version,
    about = "Run an Xbox Series title natively on Windows"
)]
struct Cli {
    /// Display language (e.g. en, de, fr, pl, tr, zh-CN, zh-TW, auto).
    #[arg(long, global = true, value_name = "TAG")]
    lang: Option<String>,
    /// Settings file to use. Defaults to settings.ini in the runtime folder.
    #[arg(long, global = true, value_name = "FILE")]
    settings: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Configure and start the game using settings.ini.
    Play {
        /// Save the launch choices without running the game.
        #[arg(long)]
        setup_only: bool,
    },
    /// Summarise one PE image: headers, sections, imports, TLS, build id.
    Inspect {
        file: PathBuf,
        /// List every imported function.
        #[arg(long)]
        imports: bool,
        /// List every exported function.
        #[arg(long)]
        exports: bool,
    },
    /// Aggregate the imports of every PE image under the given paths and
    /// show which ones our runtime covers. Defaults to the game directory
    /// (`game_dir`).
    Census {
        paths: Vec<PathBuf>,
        /// Do not count host pass-through as covered.
        #[arg(long)]
        strict: bool,
        /// List every missing `dll!function`, most used first.
        #[arg(long)]
        missing: bool,
    },
    /// List the `dll!export` pairs an import library describes.
    LibExports {
        lib: PathBuf,
        /// List every export, not just per-DLL counts.
        #[arg(long)]
        list: bool,
    },
    /// Find shader containers in files or directories (also inside engine
    /// archives, if uncompressed) and report their layout.
    ShaderInfo {
        paths: Vec<PathBuf>,
        /// Print one line per container found.
        #[arg(long)]
        verbose: bool,
        /// Also list the decoded native instructions (implies --verbose).
        #[arg(long)]
        disasm: bool,
    },
    /// Run every shader found (containers, SGD5 files) through the
    /// translator and report what it cannot handle yet.
    Translate {
        paths: Vec<PathBuf>,
        /// Check emitted DXIL with dxil.dll's validator (`LARP_DXIL`,
        /// else the newest Windows SDK's).
        #[arg(long)]
        validate: bool,
        /// Also create a host D3D12 pipeline for each emitted shader.
        #[arg(long)]
        pipelines: bool,
        /// Print one line per program and outcome.
        #[arg(long)]
        list: bool,
        /// Worker threads (default: every logical core).
        #[arg(long)]
        jobs: Option<std::num::NonZeroUsize>,
    },
    /// Prepare, map and bind a title executable; with --execute, run it.
    Run {
        exe: PathBuf,
        /// What unimplemented imports do when called.
        #[arg(long, value_enum, default_value_t = Unimplemented::Trap)]
        unimplemented: Unimplemented,
        /// Disable host pass-through (everything must be implemented by us).
        #[arg(long)]
        strict: bool,
        /// Actually start the title. Without it, stop after binding.
        #[arg(long)]
        execute: bool,
        /// Ask for HDR10 output for this run (equivalent to `hdr=1`).
        #[arg(long)]
        hdr: bool,
        /// The console model the title sees (device type, memory).
        #[arg(long, value_enum)]
        console: Option<Console>,
        /// The title's budget for streamed memory (texture levels and
        /// geometry) in MB, in place of the one it sets for the console it
        /// sees: for a card with less memory than that console. Lower
        /// only; the title drops levels to fit.
        #[arg(long, value_name = "MB")]
        stream_budget: Option<u64>,
        /// The budget of the card's memory the layer goes by, in MB, in
        /// place of the system's where it is lower: for a card other
        /// programs share, or to run as a smaller card.
        #[arg(long, value_name = "MB")]
        card_budget: Option<u64>,
        /// Arguments for the title, after `--` (it reads the whole command
        /// line; a title that relaunches itself passes some).
        #[arg(last = true)]
        title_args: Vec<String>,
    },
    /// Show the paths the environment gives (`game_dir`,
    /// `cache_dir`, `data_dir`) and check them.
    Config,
    /// Bundle the latest logs and settings into a `.zip` with the Windows
    /// username stripped out for safe bug reports.
    ZipLogs,
    /// Inspect or set NVIDIA's shader heap (driver setting `0x001ABC0F`) to
    /// 1024 or 2048 MiB to prevent `0x887A0005` Device Lost crashes.
    #[cfg(windows)]
    NvProfile {
        /// Set the shader heap to 1024 or 2048 MiB (requires Administrator).
        #[arg(long, value_name = "MB")]
        mb: Option<u32>,
        /// Remove the "Larp (shader heap)" profile (requires Administrator).
        #[arg(long)]
        remove: bool,
        /// Extra executable names to include alongside `larp.exe`.
        #[arg(long = "exe", value_name = "EXE")]
        exes: Vec<String>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Unimplemented {
    Trap,
    Zero,
}

#[derive(Clone, Copy, ValueEnum)]
enum Console {
    SeriesX,
    SeriesS,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let settings = match cli.settings {
        Some(path) => std::path::absolute(path)?,
        None => larp_core::config::default_settings_path()?,
    };
    larp_core::startup::initialize(settings)?;
    if let Command::Play { setup_only } = cli.command {
        return play::run(setup_only);
    }
    larp_core::logging::init();
    dpi::declare();
    larp_tracy::thread_name("larp-main");
    larp_tracy::wait_for_profiler();
    larp_core::i18n::initialize(cli.lang.as_deref());
    match cli.command {
        Command::Play { .. } => unreachable!("play uses the launcher above"),
        Command::Inspect {
            file,
            imports,
            exports,
        } => inspect::run(&file, imports, exports),
        Command::Census {
            paths,
            strict,
            missing,
        } => census::run(paths, strict, missing),
        Command::LibExports { lib, list } => inspect::lib_exports(&lib, list),
        Command::ShaderInfo {
            paths,
            verbose,
            disasm,
        } => shader::run(paths, verbose || disasm, disasm),
        Command::Translate {
            paths,
            validate,
            pipelines,
            list,
            jobs,
        } => {
            // `view_limit=<null slot>`: translate as on a host whose view heap is capped
            // there, with the end of the title's slots that follows from it.
            if let Some(n) = larp_core::startup::read("view_limit").ok().and_then(|v| v.parse().ok()) {
                larp_hle::translate_as_host(n);
            }
            translate::run(paths, validate, pipelines, list, jobs.map(std::num::NonZeroUsize::get))
        }
        Command::Run {
            exe,
            unimplemented,
            strict,
            execute,
            hdr,
            console,
            stream_budget,
            card_budget,
            title_args,
        } => {
            if hdr {
                larp_gpu::hdr::enable();
            }
            if execute {
                apply_process_priority();
                advisor::check();
                mods::load_mfg();
                mods::load_mods();
            }
            run::run(
                &exe,
                unimplemented,
                strict,
                execute,
                console.or_else(play::saved_console).unwrap_or(Console::SeriesX),
                stream_budget.or_else(|| larp_core::startup::value("stream_budget").and_then(|value| value.parse().ok())),
                card_budget,
                &title_args,
            )
        }
        Command::Config => show_config(),
        Command::ZipLogs => ziplogs::run(),
        #[cfg(windows)]
        Command::NvProfile { mb, remove, exes } => {
            let own = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
            let names = nvprofile::exe_names(own.as_deref(), &exes);
            if remove {
                nvprofile::remove()
            } else if let Some(mb) = mb {
                nvprofile::install(mb, &names)
            } else {
                nvprofile::status(&names)
            }
        }
    }
}

fn show_config() -> Result<()> {
    let cfg = larp_core::Config::load()?;
    let game = match &cfg.game_dir {
        Some(p) if p.exists() => format!("{}", p.display()),
        Some(p) => format!("{}  (does not exist)", p.display()),
        None => "(not set)".to_owned(),
    };
    let tag = larp_core::i18n::language();
    let lang_name = larp_core::i18n::language_name(tag).unwrap_or(tag);
    println!("language    : {tag} ({lang_name})");
    println!("game_dir    : {game}");
    println!("cache_dir   : {}", cfg.cache_dir.display());
    println!("data_dir    : {}", cfg.data_dir.display());
    for p in cfg.game_dir.iter().chain([&cfg.cache_dir, &cfg.data_dir]) {
        if let Err(e) = larp_core::ensure_outside_repo(p) {
            println!("POLICY VIOLATION: {e}");
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn translate_requires_a_positive_worker_count() {
    let zero = Cli::try_parse_from(["larp", "translate", "--jobs", "0"]);
    assert_eq!(zero.err().unwrap().kind(), clap::error::ErrorKind::ValueValidation);
    assert!(Cli::try_parse_from(["larp", "translate", "--jobs", "1"]).is_ok());
    assert!(Cli::try_parse_from(["larp", "translate"]).is_ok());
}

/// Paths given on the command line, or the game directory (`game_dir`).
pub(crate) fn default_paths(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    use anyhow::Context;

    let paths = if paths.is_empty() {
        vec![larp_core::Config::load()?.game_dir.context("no paths given and game_dir is not set")?]
    } else {
        paths
    };
    for root in &paths {
        std::fs::metadata(root).with_context(|| format!("opening scan root {}", root.display()))?;
    }
    Ok(paths)
}

#[cfg(test)]
#[test]
fn scans_report_a_missing_root_even_when_another_exists() {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let missing = file.join("missing");
    assert!(default_paths(vec![file.clone()]).is_ok());
    let err = default_paths(vec![file, missing.clone()]).unwrap_err();
    assert!(err.to_string().contains(&*missing.to_string_lossy()));
}

#[cfg(test)]
#[test]
fn run_hdr_flag_is_opt_in() {
    let enabled = Cli::try_parse_from(["larp", "run", "game_scarlett_master.exe", "--hdr"])
        .expect("--hdr should parse");
    assert!(matches!(enabled.command, Command::Run { hdr: true, .. }));

    let default = Cli::try_parse_from(["larp", "run", "game_scarlett_master.exe"])
        .expect("run without --hdr should parse");
    assert!(matches!(default.command, Command::Run { hdr: false, .. }));
}

/// Process priority class for gameplay runs (`process_priority` / `LARP_PROCESS_PRIORITY`, ported from Kelvaroq
/// `modules/system/priority.rs`). Defaults to `above_normal` so background apps do not preempt render/submission
/// threads; set `normal` or `0` to keep Windows' default priority.
fn parse_process_priority(value: Option<&str>) -> bool {
    !matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("0" | "normal" | "off" | "false" | "no")
    )
}

fn apply_process_priority() {
    let raw = larp_core::startup::read("process_priority")
        .ok()
        .or_else(|| std::env::var("LARP_PROCESS_PRIORITY").ok());
    let above_normal = parse_process_priority(raw.as_deref());
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass,
        };
        let class = if above_normal { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
        let ok = unsafe { SetPriorityClass(GetCurrentProcess(), class) != 0 };
        tracing::info!(
            above_normal,
            ok,
            "process priority: {} (process_priority=normal|above_normal)",
            if above_normal { "above_normal" } else { "normal" }
        );
    }
    #[cfg(not(windows))]
    {
        let _ = above_normal;
    }
}

#[cfg(test)]
#[test]
fn process_priority_defaults_to_above_normal() {
    assert!(parse_process_priority(None));
    assert!(parse_process_priority(Some("above_normal")));
    assert!(parse_process_priority(Some("1")));
    assert!(!parse_process_priority(Some("normal")));
    assert!(!parse_process_priority(Some("0")));
}
