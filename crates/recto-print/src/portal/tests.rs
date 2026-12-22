use super::*;
use crate::sample::{annotated, shapes_and_turns};
use recto_document::Document;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use zbus::message::Header;
use zbus::zvariant::OwnedFd;

const BUS_SETTINGS: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
  SERVICES
</busconfig>"#;

const SERVICE_THAT_NEVER_STARTS: &str = "[D-BUS Service]
Name=org.freedesktop.portal.Desktop
Exec=/bin/sleep 60
";

struct PrivateBus {
    daemon: Child,
    address: String,
}

impl PrivateBus {
    fn start() -> Option<Self> {
        Self::with_services("")
    }

    fn with_services(services: &str) -> Option<Self> {
        let mut settings = tempfile::NamedTempFile::new().ok()?;
        let content = BUS_SETTINGS.replace("SERVICES", services);
        settings.write_all(content.as_bytes()).ok()?;
        let mut daemon = Command::new("dbus-daemon")
            .arg("--config-file")
            .arg(settings.path())
            .args(["--nofork", "--print-address"])
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        BufReader::new(daemon.stdout.take()?)
            .read_line(&mut address)
            .ok()?;
        Some(Self {
            daemon,
            address: address.trim().to_owned(),
        })
    }

    fn as_bus(&self) -> Bus {
        Bus {
            address: Some(self.address.clone()),
            start: Duration::from_millis(900),
            answer: Duration::from_millis(500),
            handover: Duration::from_secs(5),
        }
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Behaviour {
    Silent,
    OpensNoDialog,
    ClosedByEscape,
    Cancelled,
    LeavesWhileOpen,
    KeepsDialogOpen,
    Prints(u32),
}

struct FakePortal {
    behaviour: Behaviour,
    settings: &'static [(&'static str, &'static str)],
    paper: (f64, f64),
    received: Arc<Mutex<Vec<u8>>>,
}

struct FakeRequest {
    closed: Arc<Mutex<Vec<u8>>>,
}

#[zbus::interface(name = "org.freedesktop.portal.Request")]
impl FakeRequest {
    fn close(&self) {
        *self.closed.lock().unwrap() = b"closed".to_vec();
    }
}

#[zbus::interface(name = "org.freedesktop.portal.Print")]
impl FakePortal {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        4
    }

    #[expect(clippy::too_many_arguments, reason = "the portal defines them")]
    async fn prepare_print(
        &self,
        _owner: String,
        _title: String,
        _settings: Entries,
        _paper: Entries,
        options: Entries,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        if self.behaviour == Behaviour::Silent {
            Timer::after(Duration::from_secs(60)).await;
        }
        let path = request_path(&header, &options);
        let request = FakeRequest {
            closed: self.received.clone(),
        };
        connection.object_server().at(&path, request).await.unwrap();
        let mut results = Entries::new();
        let mut paper: HashMap<&str, Value<'_>> = HashMap::new();
        paper.insert("Width", self.paper.0.into());
        paper.insert("Height", self.paper.1.into());
        let settings: HashMap<&str, Value<'_>> = self
            .settings
            .iter()
            .map(|(name, value)| (*name, Value::from(*value)))
            .collect();
        results.insert("settings".into(), owned(settings.into()));
        results.insert("page-setup".into(), owned(paper.into()));
        results.insert("token".into(), owned(7_u32.into()));
        let (delay, status) = match self.behaviour {
            Behaviour::Prints(_) => (50, 0),
            Behaviour::Cancelled => (50, 1),
            Behaviour::OpensNoDialog => (50, 2),
            Behaviour::ClosedByEscape => (900, 2),
            Behaviour::LeavesWhileOpen => {
                leave_after(connection.clone(), Duration::from_millis(200));
                return path;
            }
            Behaviour::Silent | Behaviour::KeepsDialogOpen => return path,
        };
        respond_after(connection.clone(), path.clone(), delay, status, results);
        path
    }

    async fn print(
        &self,
        _owner: String,
        _title: String,
        document: OwnedFd,
        options: Entries,
        #[zbus(connection)] connection: &Connection,
        #[zbus(header)] header: Header<'_>,
    ) -> OwnedObjectPath {
        assert_eq!(u32::try_from(&options["token"]), Ok(7));
        let mut bytes = Vec::new();
        std::fs::File::from(std::os::fd::OwnedFd::from(document))
            .read_to_end(&mut bytes)
            .unwrap();
        *self.received.lock().unwrap() = bytes;
        let path = request_path(&header, &options);
        if let Behaviour::Prints(status) = self.behaviour {
            respond_after(connection.clone(), path.clone(), 50, status, Entries::new());
        }
        path
    }
}

fn owned(value: Value<'_>) -> OwnedValue {
    OwnedValue::try_from(value).unwrap()
}

fn request_path(header: &Header<'_>, options: &Entries) -> OwnedObjectPath {
    let sender = header
        .sender()
        .unwrap()
        .trim_start_matches(':')
        .replace('.', "_");
    let token = <&str>::try_from(&options["handle_token"]).unwrap();
    format!("{PORTAL_PATH}/request/{sender}/{token}")
        .try_into()
        .unwrap()
}

fn respond_after(
    connection: Connection,
    path: OwnedObjectPath,
    delay: u64,
    status: u32,
    results: Entries,
) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(delay));
        block_on(connection.emit_signal(
            None::<&str>,
            path,
            REQUEST_INTERFACE,
            "Response",
            &(status, results),
        ))
        .unwrap();
    });
}

fn leave_after(connection: Connection, delay: Duration) {
    thread::spawn(move || {
        thread::sleep(delay);
        block_on(connection.release_name(PORTAL)).unwrap();
    });
}

fn is_available(bus: &Bus) -> bool {
    block_on(async { Portal::connect(bus).await.is_ok() })
}

struct Scene {
    _connection: Connection,
    bus: PrivateBus,
    received: Arc<Mutex<Vec<u8>>>,
}

impl Scene {
    fn new(
        behaviour: Behaviour,
        settings: &'static [(&'static str, &'static str)],
        paper: (f64, f64),
    ) -> Option<Self> {
        let bus = PrivateBus::start()?;
        let received = Arc::new(Mutex::new(Vec::new()));
        let portal = FakePortal {
            behaviour,
            settings,
            paper,
            received: received.clone(),
        };
        let connection = block_on(
            connection::Builder::address(bus.address.as_str())
                .unwrap()
                .name(PORTAL)
                .unwrap()
                .serve_at(PORTAL_PATH, portal)
                .unwrap()
                .build(),
        )
        .unwrap();
        Some(Self {
            _connection: connection,
            bus,
            received,
        })
    }

    fn behaving(behaviour: Behaviour) -> Option<Self> {
        Self::new(behaviour, &[], (210.0, 297.0))
    }

    fn print(&self, control: &Control) -> Result<Outcome, Interruption> {
        let job = Job::new(shapes_and_turns().document(), "Test");
        print(&job, "", control, &self.bus.as_bus())
    }

    fn printed(&self) -> Document {
        let bytes = self.received.lock().unwrap().clone();
        Document::from_bytes(bytes, None).unwrap()
    }
}

fn sizes_of(document: &Document) -> Vec<(i32, i32)> {
    (0..document.page_count())
        .filter_map(|page| document.page_size(page))
        .map(|size| (size.width.round() as i32, size.height.round() as i32))
        .collect()
}

#[test]
fn a_desktop_without_a_portal_is_recognised() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let mut address = bus.as_bus();
    assert!(!is_available(&address));
    let job = Job::new(shapes_and_turns().document(), "Test");
    let outcome = print(&job, "", &Control::default(), &address);
    assert!(matches!(
        outcome,
        Err(Interruption::Failed(Failure::NoSystemDialog))
    ));
    address.address = Some("unix:path=/nowhere/recto".to_owned());
    assert!(!is_available(&address));
}

#[test]
fn a_portal_without_printing_is_recognised() {
    let Some(bus) = PrivateBus::start() else {
        return;
    };
    let _portal = block_on(
        connection::Builder::address(bus.address.as_str())
            .unwrap()
            .name(PORTAL)
            .unwrap()
            .build(),
    )
    .unwrap();
    assert!(!is_available(&bus.as_bus()));
}

#[test]
fn a_portal_that_does_not_answer_is_given_up() {
    let Some(scene) = Scene::behaving(Behaviour::Silent) else {
        return;
    };
    assert!(is_available(&scene.bus.as_bus()));
    let start = Instant::now();
    let outcome = scene.print(&Control::default());
    assert!(matches!(
        outcome,
        Err(Interruption::Failed(Failure::NoSystemDialog))
    ));
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_portal_that_is_still_starting_gets_more_time() {
    let folder = tempfile::tempdir().unwrap();
    let service = folder.path().join("org.freedesktop.portal.Desktop.service");
    std::fs::write(service, SERVICE_THAT_NEVER_STARTS).unwrap();
    let folders = format!("<servicedir>{}</servicedir>", folder.path().display());
    let Some(bus) = PrivateBus::with_services(&folders) else {
        return;
    };
    let start = Instant::now();
    assert!(!is_available(&bus.as_bus()));
    let waited = start.elapsed();
    assert!(waited > Duration::from_millis(850), "{waited:?}");
    assert!(waited < Duration::from_secs(4), "{waited:?}");
}

#[test]
fn a_missing_dialog_differs_from_a_closed_one() {
    let Some(scene) = Scene::behaving(Behaviour::OpensNoDialog) else {
        return;
    };
    let outcome = scene.print(&Control::default());
    assert!(matches!(
        outcome,
        Err(Interruption::Failed(Failure::NoSystemDialog))
    ));
    for behaviour in [Behaviour::Cancelled, Behaviour::ClosedByEscape] {
        let scene = Scene::behaving(behaviour).unwrap();
        let outcome = scene.print(&Control::default());
        assert!(matches!(outcome, Err(Interruption::Cancelled)));
        assert!(scene.received.lock().unwrap().is_empty());
    }
}

#[test]
fn a_portal_that_ends_while_its_dialog_is_open_is_noticed() {
    let Some(scene) = Scene::behaving(Behaviour::LeavesWhileOpen) else {
        return;
    };
    let outcome = scene.print(&Control::default());
    assert!(matches!(
        outcome,
        Err(Interruption::Failed(Failure::NoSystemDialog))
    ));
}

#[test]
fn cancelling_closes_the_dialog() {
    let Some(scene) = Scene::behaving(Behaviour::KeepsDialogOpen) else {
        return;
    };
    let control = Control::default();
    let other = control.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        other.cancel();
    });
    assert!(matches!(
        scene.print(&control),
        Err(Interruption::Cancelled)
    ));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(*scene.received.lock().unwrap(), b"closed");
}

const FROM_GTK: &[(&str, &str)] = &[
    ("page-set", "all"),
    ("number-up", "2"),
    ("cups-number-up", "2"),
    ("number-up-layout", "lrtb"),
    ("duplex", "simplex"),
    ("print-pages", "ranges"),
    ("page-ranges", "1-2,4,51"),
    ("collate", "false"),
    ("n-copies", "3"),
    ("reverse", "true"),
    ("scale", "100"),
];

const FROM_KDE: &[(&str, &str)] = &[
    ("collate", "yes"),
    ("duplex", "simplex"),
    ("n-copies", "2"),
    ("number-up", "2"),
    ("number-up-layout", "lrtb"),
    ("print-pages", "ranges"),
    ("page-ranges", "0-4"),
    ("resolution", "96"),
    ("reverse", "no"),
    ("use-color", "no"),
];

const TO_A_COMMAND: &[(&str, &str)] = &[
    ("print-pages", "all"),
    ("n-copies", "2"),
    ("collate", "true"),
    ("printer", "Print to LPR"),
];

const TO_A_FILE: &[(&str, &str)] = &[
    ("print-pages", "ranges"),
    ("page-ranges", "3-5"),
    ("n-copies", "2"),
    ("collate", "true"),
    ("reverse", "true"),
    ("scale", "50"),
    ("output-uri", "file:///tmp/B%C3%BCro%20%25.pdf"),
];

#[test]
fn what_gtk_hands_to_the_print_service_is_not_applied_twice() {
    let Some(scene) = Scene::new(Behaviour::Prints(0), FROM_GTK, (210.0, 297.0)) else {
        return;
    };
    let outcome = scene.print(&Control::default()).unwrap();
    assert!(matches!(outcome, Outcome::Sent(_)));
    assert_eq!(sizes_of(&scene.printed()), [(595, 842); 3]);
}

#[test]
fn a_printer_without_abilities_gets_every_copy() {
    let Some(scene) = Scene::new(Behaviour::Prints(0), TO_A_COMMAND, (210.0, 297.0)) else {
        return;
    };
    scene.print(&Control::default()).unwrap();
    assert_eq!(sizes_of(&scene.printed()), [(595, 842); 24]);
}

#[test]
fn what_kde_leaves_to_the_application_is_applied() {
    let Some(scene) = Scene::new(Behaviour::Prints(0), FROM_KDE, (148.0, 210.0)) else {
        return;
    };
    scene.print(&Control::default()).unwrap();
    assert_eq!(sizes_of(&scene.printed()), [(420, 595); 3]);
}

#[test]
fn a_file_gets_upright_pages_and_everything_the_dialog_promised() {
    let Some(scene) = Scene::new(Behaviour::Prints(0), TO_A_FILE, (210.0, 297.0)) else {
        return;
    };
    let outcome = scene.print(&Control::default()).unwrap();
    let Outcome::Saved(path) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(path.to_str(), Some("/tmp/Büro %.pdf"));
    let (upright, sideways) = ((595, 842), (842, 595));
    let once = [upright, sideways, sideways];
    assert_eq!(sizes_of(&scene.printed()), [once, once].concat());
}

#[test]
fn a_refused_document_is_a_failure() {
    let Some(scene) = Scene::behaving(Behaviour::Prints(2)) else {
        return;
    };
    let outcome = scene.print(&Control::default());
    let is_kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|name| name.contains("KDE"));
    assert_eq!(outcome.is_err(), !is_kde, "{outcome:?}");
}

#[test]
fn kde_reports_success_with_the_wrong_number() {
    let Some(scene) = Scene::behaving(Behaviour::Prints(2)) else {
        return;
    };
    let _backend = block_on(
        connection::Builder::address(scene.bus.address.as_str())
            .unwrap()
            .name(KDE_PORTAL)
            .unwrap()
            .build(),
    )
    .unwrap();
    assert!(matches!(
        scene.print(&Control::default()),
        Ok(Outcome::Sent(_))
    ));
}

#[test]
fn a_protected_document_leaves_nothing_readable_behind() {
    let Some(scene) = Scene::behaving(Behaviour::Prints(0)) else {
        return;
    };
    let job = Job {
        opened_with_password: true,
        ..Job::new(annotated().document(), "Test")
    };
    print(&job, "", &Control::default(), &scene.bus.as_bus()).unwrap();
    assert_eq!(scene.printed().page_count(), 2);
}

#[test]
fn file_names_are_harmless() {
    assert_eq!(file_name_for("Invoice 7.pdf"), "Invoice 7");
    assert_eq!(file_name_for("../../etc/passwd"), "-..-etc-passwd");
    assert_eq!(file_name_for(".pdf"), "pdf");
    assert_eq!(file_name_for("\n"), "-");
    assert_eq!(file_name_for(""), "Recto");
}
