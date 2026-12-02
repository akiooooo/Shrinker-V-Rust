#![cfg_attr(not(test), windows_subsystem = "windows")]
mod assets;
mod codec;
mod ng;
mod options;
mod pixels;
mod resource;
mod rpf;
mod window;
use std::{
    env,
    ffi::OsString,
    fs,
    io::{self, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};
static CANCEL: AtomicBool = AtomicBool::new(false);
fn bad(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s.to_owned())
}
fn u16at(b: &[u8], i: usize) -> io::Result<u16> {
    Ok(u16::from_le_bytes(
        b.get(i..i + 2)
            .ok_or_else(|| bad("truncated u16"))?
            .try_into()
            .unwrap(),
    ))
}
fn u32at(b: &[u8], i: usize) -> io::Result<u32> {
    Ok(u32::from_le_bytes(
        b.get(i..i + 4)
            .ok_or_else(|| bad("truncated u32"))?
            .try_into()
            .unwrap(),
    ))
}
fn u64at(b: &[u8], i: usize) -> io::Result<u64> {
    Ok(u64::from_le_bytes(
        b.get(i..i + 8)
            .ok_or_else(|| bad("truncated u64"))?
            .try_into()
            .unwrap(),
    ))
}
fn spawn(args: &[OsString]) -> io::Result<Child> {
    Command::new(env::current_exe()?)
        .arg("--run")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x08000000)
        .spawn()
}
fn list(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let e = entry?;
        let kind = e.file_type()?;
        if kind.is_dir() {
            list(&e.path(), out)?
        } else if kind.is_file()
            && e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("rpf"))
        {
            out.push(e.path())
        }
    }
    Ok(())
}
fn run(args: &[OsString]) -> io::Result<()> {
    let o = options::Options::parse(args)?;
    let src = o.input.canonicalize()?;
    // Resolve existing ancestors before creating a new directory. This also catches junctions.
    fn projected(path: &Path) -> io::Result<PathBuf> {
        if path.exists() {
            return path.canonicalize();
        }
        let parent = path
            .parent()
            .ok_or_else(|| bad("invalid output directory"))?;
        Ok(projected(parent)?.join(
            path.file_name()
                .ok_or_else(|| bad("invalid directory component"))?,
        ))
    }
    let dst = projected(&std::path::absolute(&o.output)?)?;
    let folded = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (a, b) = (folded(&src), folded(&dst));
    if (!o.inplace && (a.starts_with(&b) || b.starts_with(&a))) || (o.inplace && a != b) {
        return Err(bad(
            "use separate input/output directories or explicitly select in-place mode",
        ));
    }
    let mut files = vec![];
    list(&src, &mut files)?;
    files.sort();
    if files.is_empty() {
        return Err(bad("no RPF archives in input"));
    }
    fs::create_dir_all(&dst)?;
    println!("World={} NPC={} protect_player=true gray={} audio_replacements={} video_replacements={} effect_replacements={} remove_map={}",o.factors[0],o.factors[1],o.gray,o.audio,o.video,o.effects,o.map);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(o.threads.min(64))
        .build()
        .map_err(io::Error::other)?;
    let assets = assets::Assets::load()?;
    std::thread::spawn(|| {
        let mut s = String::new();
        if io::stdin().read_line(&mut s).is_ok() && s.trim() == "cancel" {
            CANCEL.store(true, Ordering::Relaxed);
        }
    });
    for source in files {
        if CANCEL.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        let rel = source.strip_prefix(&src).map_err(io::Error::other)?;
        let dest = dst.join(rel);
        let name = source.file_name().unwrap().to_string_lossy();
        let path = source
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let nested = format!(
            "/{}",
            rel.to_string_lossy()
                .replace('\\', "/")
                .to_ascii_lowercase()
        );
        let unchanged = options::skip_archive(&path) || options::skip(&nested, &o);
        println!("{}", rel.display());
        let modified = if unchanged {
            None
        } else {
            let original = fs::read(&source)?;
            let result = pool
                .install(|| rpf::visit(&original, &name, &nested, &o, &assets, 0, false))
                .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", rel.display())))?;
            if o.verbose {
                println!(
                    "{}: {} -> {} bytes",
                    rel.display(),
                    original.len(),
                    result.as_ref().map_or(original.len(), Vec::len)
                );
            }
            result
        };
        if modified.is_none() && o.inplace {
            continue;
        }
        let parent = dest.parent().unwrap();
        fs::create_dir_all(parent)?;
        let mut stage = tempfile::NamedTempFile::new_in(parent)?;
        if let Some(data) = modified {
            pool.install(|| rpf::visit(&data, &name, &nested, &o, &assets, 0, true))?;
            stage.write_all(&data)?;
        } else {
            io::copy(&mut fs::File::open(&source)?, stage.as_file_mut())?;
        }
        stage.as_file_mut().sync_all()?;
        if CANCEL.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        stage.persist(&dest).map_err(|e| e.error)?;
    }
    println!("Completed");
    Ok(())
}
fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.is_empty() {
        window::run();
        return;
    }
    if args[0] == "--help" {
        println!("Shrinker V by akiooo | --run INPUT OUTPUT [--factor 256] [--npc-factor 256] [--gray] [--threads N]");
        return;
    }
    if args[0] != "--run" {
        eprintln!("Expected --run or --help");
        std::process::exit(2)
    }
    if let Err(e) = run(&args[1..]) {
        eprintln!("{e}");
        std::process::exit(if e.kind() == io::ErrorKind::Interrupted {
            3
        } else {
            1
        })
    }
}
