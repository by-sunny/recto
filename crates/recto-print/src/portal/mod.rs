mod order;
#[cfg(test)]
mod tests;

use crate::compose::Composition;
use crate::control::Control;
use crate::job::{Failure, Interruption, Job, Outcome};
use crate::layout::Size;
use crate::spool::PrivateFile;
use async_io::{Timer, block_on};
use futures_lite::{FutureExt, StreamExt};
use order::Order;
use std::collections::HashMap;
use std::io::{self, BufWriter};
use std::time::{Duration, Instant};
use zbus::proxy::{self, CacheProperties, OwnerChangedStream, SignalStream};
use zbus::zvariant::{Fd, ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Proxy, connection};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const PRINT_INTERFACE: &str = "org.freedesktop.portal.Print";
const REQUEST_INTERFACE: &str = "org.freedesktop.portal.Request";
const KDE_PORTAL: &str = "org.freedesktop.impl.portal.desktop.kde";

const PULSE: Duration = Duration::from_millis(50);
const BUS_ANSWER: Duration = Duration::from_secs(2);
const TOO_SHORT_FOR_A_PERSON: Duration = Duration::from_millis(700);
const WRITE_BUFFER: usize = 256 * 1024;

const ACCEPTED: u32 = 0;
const CANCELLED: u32 = 1;

type Entries = HashMap<String, OwnedValue>;

#[derive(Debug, Clone)]
pub(crate) struct Bus {
    pub address: Option<String>,
    pub start: Duration,
    pub answer: Duration,
    pub handover: Duration,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            address: None,
            start: Duration::from_secs(20),
            answer: Duration::from_secs(5),
            handover: Duration::from_secs(120),
        }
    }
}

pub(crate) fn print(
    job: &Job,
    owner: &str,
    control: &Control,
    bus: &Bus,
) -> Result<Outcome, Interruption> {
    block_on(async {
        let portal = Portal::connect(bus).await?;
        let first_page = Composition::whole(job).first_page_size(&job.document);
        let choice = portal.ask_user(job, owner, first_page, control).await?;
        let order = Order::read(&choice, job, first_page)?;
        let size = job.document.pdf().data().as_ref().len();
        let mut file =
            PrivateFile::create(size, job.opened_with_password).map_err(Failure::Storage)?;
        order
            .composition
            .write(
                &job.document,
                BufWriter::with_capacity(WRITE_BUFFER, file.as_file()),
                control,
            )
            .map_err(|error| error.into_interruption(Failure::Storage))?;
        file.rewind().map_err(Failure::Storage)?;
        portal
            .hand_over(job, owner, &file, choice.token, control)
            .await?;
        Ok(order.outcome)
    })
}

struct Portal {
    connection: Connection,
    version: u32,
    bus: Bus,
}

struct Choice {
    settings: Entries,
    paper: Entries,
    token: u32,
}

struct Waiting<'a> {
    request: Proxy<'a>,
    answers: SignalStream<'a>,
    owner: OwnerChangedStream<'a>,
    path: String,
}

impl Portal {
    async fn connect(bus: &Bus) -> Result<Self, Failure> {
        let connecting = async {
            match &bus.address {
                Some(address) => connection::Builder::address(address.as_str())?,
                None => connection::Builder::session()?,
            }
            .build()
            .await
        };
        let connection = within(bus.answer, connecting).await?;
        let patience = if has_owner(&connection, PORTAL).await {
            bus.answer
        } else {
            bus.start
        };
        let version = {
            let print = plain_proxy(&connection, PORTAL_PATH, PRINT_INTERFACE).await?;
            within(patience, print.get_property::<u32>("version")).await?
        };
        Ok(Self {
            connection,
            version,
            bus: bus.clone(),
        })
    }

    async fn ask_user(
        &self,
        job: &Job,
        owner: &str,
        first_page: Size,
        control: &Control,
    ) -> Result<Choice, Interruption> {
        let (token, mut waiting) = self.expect_answer().await?;
        let mut options = HashMap::from([
            ("handle_token", Value::from(token.as_str())),
            ("modal", Value::from(true)),
        ]);
        if self.version >= 3 {
            options.insert("supported_output_file_formats", Value::from(vec!["pdf"]));
        }
        if self.version >= 4 {
            options.insert("has_current_page", Value::from(true));
            options.insert("has_selected_pages", Value::from(false));
        }
        let orientation = orientation_name(first_page);
        let name = file_name_for(&job.title);
        let settings = HashMap::from([
            ("orientation", Value::from(orientation)),
            ("output-basename", Value::from(name.as_str())),
            ("output-file-format", Value::from("pdf")),
        ]);
        let paper = HashMap::from([("Orientation", Value::from(orientation))]);
        let print = plain_proxy(&self.connection, PORTAL_PATH, PRINT_INTERFACE).await?;
        let handle: OwnedObjectPath = within(
            self.bus.answer,
            print.call(
                "PreparePrint",
                &(owner, job.title.as_str(), settings, paper, options),
            ),
        )
        .await?;
        if handle.as_str() != waiting.path {
            waiting = self.wait_at(handle.as_str().to_owned()).await?;
        }
        let asked = Instant::now();
        let (status, mut results) = waiting.answer(None, control).await?;
        match status {
            ACCEPTED => Ok(Choice {
                settings: entries_in(&mut results, "settings"),
                paper: entries_in(&mut results, "page-setup"),
                token: results
                    .get("token")
                    .and_then(|token| u32::try_from(token).ok())
                    .ok_or(Failure::NoSystemDialog)?,
            }),
            CANCELLED => Err(Interruption::Cancelled),
            _ if asked.elapsed() > TOO_SHORT_FOR_A_PERSON => Err(Interruption::Cancelled),
            _ => Err(Failure::NoSystemDialog.into()),
        }
    }

    async fn hand_over(
        &self,
        job: &Job,
        owner: &str,
        file: &PrivateFile,
        token: u32,
        control: &Control,
    ) -> Result<(), Interruption> {
        let (handle_token, mut waiting) = self.expect_answer().await?;
        let options = HashMap::from([
            ("handle_token", Value::from(handle_token.as_str())),
            ("token", Value::from(token)),
        ]);
        let print = plain_proxy(&self.connection, PORTAL_PATH, PRINT_INTERFACE).await?;
        let too_long = async {
            Timer::after(self.bus.handover).await;
            Err(zbus::Error::InputOutput(
                io::Error::from(io::ErrorKind::TimedOut).into(),
            ))
        };
        let document = Fd::from(file.as_file());
        let handle: OwnedObjectPath = print
            .call("Print", &(owner, job.title.as_str(), document, options))
            .or(too_long)
            .await
            .map_err(describe_handover)?;
        if handle.as_str() != waiting.path {
            waiting = self.wait_at(handle.as_str().to_owned()).await?;
        }
        let (status, _) = waiting
            .answer(Some(self.bus.handover), control)
            .await
            .map_err(|interruption| match interruption {
                Interruption::Failed(Failure::NoSystemDialog) => Failure::NoAnswer.into(),
                other => other,
            })?;
        match status {
            ACCEPTED => Ok(()),
            CANCELLED => Err(Interruption::Cancelled),
            _ if self.reports_success_as_failure().await => Ok(()),
            _ => {
                Err(Failure::Other("the print dialog could not pass on the document".into()).into())
            }
        }
    }

    async fn reports_success_as_failure(&self) -> bool {
        let named_kde = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|desktop| desktop.split(':').any(|name| name == "KDE"));
        named_kde || has_owner(&self.connection, KDE_PORTAL).await
    }

    async fn expect_answer(&self) -> Result<(String, Waiting<'_>), Failure> {
        let token = format!("recto_{:016x}", random_number());
        let sender = self
            .connection
            .unique_name()
            .map(|name| name.trim_start_matches(':').replace('.', "_"))
            .ok_or(Failure::NoSystemDialog)?;
        let path = format!("{PORTAL_PATH}/request/{sender}/{token}");
        Ok((token, self.wait_at(path).await?))
    }

    async fn wait_at(&self, path: String) -> Result<Waiting<'_>, Failure> {
        let request = plain_proxy(&self.connection, path.clone(), REQUEST_INTERFACE).await?;
        let listening = async {
            let answers = request.receive_signal("Response").await?;
            let owner = request.receive_owner_changed().await?;
            Ok((answers, owner))
        };
        let (answers, owner) = within(self.bus.answer, listening).await?;
        Ok(Waiting {
            request,
            answers,
            owner,
            path,
        })
    }
}

enum Event {
    Answered(u32, Entries),
    PortalLeft,
    Pulse,
}

impl Waiting<'_> {
    async fn answer(
        &mut self,
        limit: Option<Duration>,
        control: &Control,
    ) -> Result<(u32, Entries), Interruption> {
        let deadline = limit.map(|limit| Instant::now() + limit);
        loop {
            match self.next_event().await {
                Event::Answered(status, results) => return Ok((status, results)),
                Event::PortalLeft => return Err(Failure::NoSystemDialog.into()),
                Event::Pulse => {}
            }
            if control.is_cancelled() {
                let _ = self.request.call_noreply("Close", &()).await;
                return Err(Interruption::Cancelled);
            }
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Err(Failure::NoAnswer.into());
            }
        }
    }

    async fn next_event(&mut self) -> Event {
        let answered = async {
            match self.answers.next().await {
                Some(message) => message
                    .body()
                    .deserialize::<(u32, Entries)>()
                    .map_or(Event::PortalLeft, |(status, results)| {
                        Event::Answered(status, results)
                    }),
                None => Event::PortalLeft,
            }
        };
        let left = async {
            loop {
                match self.owner.next().await {
                    Some(Some(_)) => {}
                    Some(None) | None => return Event::PortalLeft,
                }
            }
        };
        let pulse = async {
            Timer::after(PULSE).await;
            Event::Pulse
        };
        answered.or(left).or(pulse).await
    }
}

async fn has_owner(connection: &Connection, name: &'static str) -> bool {
    let asking = async {
        let bus = zbus::fdo::DBusProxy::new(connection).await?;
        Ok(bus.name_has_owner(name.try_into()?).await?)
    };
    within(BUS_ANSWER, asking).await.unwrap_or(false)
}

async fn within<T>(
    limit: Duration,
    work: impl Future<Output = zbus::Result<T>>,
) -> Result<T, Failure> {
    let too_long = async {
        Timer::after(limit).await;
        Err(zbus::Error::Failure("no answer".to_owned()))
    };
    work.or(too_long).await.map_err(|_| Failure::NoSystemDialog)
}

async fn plain_proxy<'a>(
    connection: &Connection,
    path: impl TryInto<ObjectPath<'a>, Error = impl Into<zbus::Error>>,
    interface: &'static str,
) -> Result<Proxy<'a>, Failure> {
    let build = async {
        proxy::Builder::<'_, Proxy<'_>>::new(connection)
            .destination(PORTAL)?
            .path(path)?
            .interface(interface)?
            .cache_properties(CacheProperties::No)
            .build()
            .await
    };
    build.await.map_err(|_| Failure::NoSystemDialog)
}

fn describe_handover(error: zbus::Error) -> Failure {
    match error {
        zbus::Error::InputOutput(error) if error.kind() == io::ErrorKind::TimedOut => {
            Failure::NoAnswer
        }
        zbus::Error::InputOutput(error) => {
            Failure::ConnectionLost(io::Error::new(error.kind(), error.to_string()))
        }
        zbus::Error::MethodError(_, Some(message), _) => Failure::Other(message),
        error => Failure::Other(error.to_string()),
    }
}

fn random_number() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(std::process::id())
}

fn entries_in(results: &mut Entries, name: &str) -> Entries {
    results
        .remove(name)
        .and_then(|value| Entries::try_from(value).ok())
        .unwrap_or_default()
}

fn orientation_name(page: Size) -> &'static str {
    if page.is_landscape() {
        "landscape"
    } else {
        "portrait"
    }
}

fn file_name_for(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|character| {
            if character == '/' || character.is_control() {
                '-'
            } else {
                character
            }
        })
        .collect();
    let name = name.trim().trim_start_matches('.');
    let name = name.strip_suffix(".pdf").unwrap_or(name);
    if name.is_empty() {
        "Recto".to_owned()
    } else {
        name.to_owned()
    }
}
