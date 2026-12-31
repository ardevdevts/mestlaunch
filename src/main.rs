mod app;
mod core;
mod features;
mod palette;
mod platform;
mod runtime;
mod storage;
mod ui;

fn main() {
    if let Err(error) = runtime::init_from_env_and_args() {
        eprintln!("mestlauch: {error}");
        std::process::exit(2);
    }
    platform::init_process();
    let _instance_lock = match platform::acquire_instance_lock() {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("mestlauch: {error}");
            std::process::exit(1);
        }
    };
    palette::open_palette();
}
