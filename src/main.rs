#![cfg_attr(not(test), windows_subsystem = "windows")]
mod archive;
mod codec;
mod deflate;
mod ng;
mod pixels;
mod runtime;

fn main() {
    match runtime::start() {
        Ok(status) => std::process::exit(status),
        Err(message) => {
            eprintln!("Shrinker V by akiooo: {message}");
            std::process::exit(1);
        }
    }
}
