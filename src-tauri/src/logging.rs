//! File logging into the edition's own log directory.

use std::fs::OpenOptions;
use std::path::Path;

pub fn init(log_dir: &Path) {
    let mut builder =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir.join("logagent-community.log"))
    {
        builder.target(env_logger::Target::Pipe(Box::new(file)));
    }
    let _ = builder.try_init();
}
