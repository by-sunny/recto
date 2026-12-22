use super::standard_papers;
use crate::control::Control;
use crate::job::Interruption;
use crate::printer::{Abilities, Printer, PrinterAddress, PrinterState};
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const SEARCH_TIME: Duration = Duration::from_secs(10);
const PULSE: Duration = Duration::from_millis(50);
const LIST_LIMIT: u64 = 1024 * 1024;

pub(crate) fn nearby_printers(control: &Control) -> Result<Vec<Printer>, Interruption> {
    let mut command = Command::new("lpstat");
    command.args(["-l", "-e"]);
    Ok(read_list(&listed_by(command, SEARCH_TIME, control)?))
}

fn listed_by(
    mut command: Command,
    limit: Duration,
    control: &Control,
) -> Result<String, Interruption> {
    let started = command
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut search) = started else {
        return Ok(String::new());
    };
    let output = search.stdout.take();
    let reader = thread::spawn(move || {
        let mut list = Vec::new();
        if let Some(output) = output {
            let _ = output.take(LIST_LIMIT).read_to_end(&mut list);
        }
        String::from_utf8_lossy(&list).into_owned()
    });
    let deadline = Instant::now() + limit;
    while matches!(search.try_wait(), Ok(None)) {
        if control.is_cancelled() || Instant::now() >= deadline {
            let _ = search.kill();
            let _ = search.wait();
            control.check()?;
            return Ok(String::new());
        }
        thread::sleep(PULSE);
    }
    Ok(reader.join().unwrap_or_default())
}

fn read_list(list: &str) -> Vec<Printer> {
    list.lines()
        .filter_map(|line| {
            let words: Vec<_> = line.split_whitespace().collect();
            let [id, "network", _, device] = words[..] else {
                return None;
            };
            let is_printer = device.starts_with("ipp://")
                || device.starts_with("ipps://")
                || device.starts_with("dnssd://");
            is_printer.then(|| Printer {
                id: id.to_owned(),
                name: id.replace('_', " "),
                location: None,
                is_default: false,
                state: PrinterState::Ready,
                abilities: Abilities {
                    papers: standard_papers(),
                    default_paper: 0,
                    color: false,
                    choose_grayscale: false,
                    usually_grayscale: false,
                    double_sided: false,
                    usually_double_sided: false,
                    most_copies: 1,
                },
                address: PrinterAddress::Nearby {
                    device: device.to_owned(),
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_only_printers_that_are_not_installed_yet() {
        let list = "\
Office permanent ipp://localhost/printers/Office socket://10.0.0.5
Old temporary ipp://localhost/printers/Old ipp://old.local/ipp/print
HP_LaserJet_4 network none ipps://HP%20LaserJet._ipps._tcp.local/
Broken network none (null)
Strange network none file:///etc/passwd
";
        let printers = read_list(list);
        assert_eq!(printers.len(), 1);
        assert_eq!(printers[0].name, "HP LaserJet 4");
        assert_eq!(
            printers[0].address,
            PrinterAddress::Nearby {
                device: "ipps://HP%20LaserJet._ipps._tcp.local/".to_owned()
            }
        );
    }

    #[test]
    fn a_missing_or_endless_search_finds_nothing() {
        let control = Control::default();
        let missing = Command::new("recto-no-such-program");
        let found = listed_by(missing, SEARCH_TIME, &control);
        assert!(found.is_ok_and(|list| list.is_empty()));
        let mut endless = Command::new("sleep");
        endless.arg("60");
        let start = Instant::now();
        let found = listed_by(endless, Duration::from_millis(200), &control);
        assert!(found.is_ok_and(|list| list.is_empty()));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_search_can_be_cancelled() {
        let control = Control::default();
        control.cancel();
        let mut endless = Command::new("sleep");
        endless.arg("60");
        let found = listed_by(endless, SEARCH_TIME, &control);
        assert!(matches!(found, Err(Interruption::Cancelled)));
    }
}
