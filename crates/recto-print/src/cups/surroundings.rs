use super::transport::Server;
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const STANDARD_PORT: u16 = 631;
const SOCKETS: &[&str] = &[
    "/run/cups/cups.sock",
    "/var/run/cups/cups.sock",
    "/private/var/run/cupsd",
];

pub(super) fn servers() -> Vec<Server> {
    let named = env::var("CUPS_SERVER")
        .ok()
        .or_else(|| setting_in("client.conf", server_named_in));
    if let Some(server) = named.as_deref().and_then(read_server) {
        return vec![server];
    }
    SOCKETS
        .iter()
        .map(|path| Server::Socket(PathBuf::from(path)))
        .chain([Server::Network {
            host: "localhost".to_owned(),
            port: STANDARD_PORT,
        }])
        .collect()
}

pub(super) fn preferred_printer() -> Option<String> {
    ["LPDEST", "PRINTER"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|name| !name.is_empty() && name != "lp")
        .or_else(|| setting_in("lpoptions", default_named_in))
}

pub(super) fn user_name() -> String {
    ["USER", "LOGNAME"]
        .into_iter()
        .filter_map(|name| env::var(name).ok())
        .find(|name| !name.is_empty())
        .or_else(|| {
            let owner = fs::metadata("/proc/self").ok()?.uid();
            let accounts = fs::read_to_string("/etc/passwd").ok()?;
            name_of_user(&accounts, owner)
        })
        .unwrap_or_else(|| "anonymous".to_owned())
}

fn setting_in(file: &str, read: fn(&str) -> Option<String>) -> Option<String> {
    let own = env::var_os("HOME").map(|home| Path::new(&home).join(".cups"));
    own.into_iter()
        .chain([PathBuf::from("/etc/cups")])
        .filter_map(|folder| fs::read_to_string(folder.join(file)).ok())
        .find_map(|text| read(&text))
}

fn server_named_in(settings: &str) -> Option<String> {
    settings.lines().find_map(|line| {
        let (key, value) = line.trim().split_once(char::is_whitespace)?;
        key.eq_ignore_ascii_case("ServerName")
            .then(|| value.trim().to_owned())
    })
}

fn default_named_in(options: &str) -> Option<String> {
    options.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let is_default = words.next()?.eq_ignore_ascii_case("default");
        let name = words.next()?.split('/').next()?;
        is_default.then(|| name.to_owned())
    })
}

fn name_of_user(accounts: &str, user: u32) -> Option<String> {
    accounts.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        (fields.nth(1)?.parse() == Ok(user)).then(|| name.to_owned())
    })
}

fn read_server(text: &str) -> Option<Server> {
    if text.starts_with('/') {
        return Some(Server::Socket(PathBuf::from(text)));
    }
    let address = text.split('/').next()?;
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, rest) = rest.split_once(']')?;
        (host, rest.strip_prefix(':'))
    } else {
        match address.split_once(':') {
            Some((host, port)) if !port.contains(':') => (host, Some(port)),
            _ => (address, None),
        }
    };
    let port = port.map_or(Some(STANDARD_PORT), |port| port.parse().ok())?;
    (!host.is_empty()).then(|| Server::Network {
        host: host.to_owned(),
        port,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(host: &str, port: u16) -> Option<Server> {
        Some(Server::Network {
            host: host.to_owned(),
            port,
        })
    }

    #[test]
    fn reads_every_way_to_name_a_server() {
        let socket = Some(Server::Socket(PathBuf::from("/tmp/cups.sock")));
        assert_eq!(read_server("/tmp/cups.sock"), socket);
        assert_eq!(read_server("print.example"), network("print.example", 631));
        assert_eq!(
            read_server("print.example:8631"),
            network("print.example", 8631)
        );
        assert_eq!(
            read_server("old.example/version=1.1"),
            network("old.example", 631)
        );
        assert_eq!(read_server("[::1]:8631"), network("::1", 8631));
        assert_eq!(read_server("::1"), network("::1", 631));
        assert_eq!(read_server("host:port"), None);
        assert_eq!(read_server(""), None);
    }

    #[test]
    fn reads_the_files_of_the_print_service() {
        let settings = "# ServerName wrong\nservername   print.example \n";
        assert_eq!(server_named_in(settings).as_deref(), Some("print.example"));
        assert_eq!(server_named_in("Encryption Required\n"), None);
        let options = "Dest Office sides=one-sided\nDefault Home/draft media=a4\n";
        assert_eq!(default_named_in(options).as_deref(), Some("Home"));
        assert_eq!(default_named_in(""), None);
        let accounts = "root:x:0:0::/root:/bin/sh\nsomeone:x:1000:1000::/home:/bin/sh\n";
        assert_eq!(name_of_user(accounts, 1000).as_deref(), Some("someone"));
        assert_eq!(name_of_user(accounts, 1), None);
    }
}
