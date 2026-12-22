#[cfg(target_os = "macos")]
macro_rules! main_key {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}

#[cfg(not(target_os = "macos"))]
macro_rules! main_key {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

#[cfg(target_os = "macos")]
macro_rules! word_key {
    ($key:literal) => {
        concat!("alt-", $key)
    };
}

#[cfg(not(target_os = "macos"))]
macro_rules! word_key {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

pub(crate) use {main_key, word_key};
