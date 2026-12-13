use std::{env, path::PathBuf};
pub fn root() -> PathBuf {
    env::var_os("SHUN_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| env::home_dir().expect("Home directory").join(".shun"))
}
pub fn home() -> PathBuf {
    root().join("native")
}
pub fn data() -> PathBuf {
    if let Some(p) = env::var_os("SHUN_USER_DATA") {
        p.into()
    } else if env::var_os("SHUN_HOME").is_some() {
        root().join("desktop")
    } else {
        let user = env::home_dir().expect("Home directory");
        if cfg!(windows) {
            env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| user.join("AppData/Roaming"))
                .join("shun")
        } else if cfg!(target_os = "macos") {
            user.join("Library/Application Support/shun")
        } else {
            env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| user.join(".config"))
                .join("shun")
        }
    }
}
pub fn socket() -> PathBuf {
    home().join("rpc")
}
