use crate::crew::STACK_BYTES;
use crate::director::{Message, Post};
use crate::job::Edition;
use crate::station::{End, Equipment, Station, StationEvent, StationId};
use crate::wire::Reply;
use recto_document::hayro_syntax::PdfData;
use recto_document::{Document, OpenError};
use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

const OPENING_STACK_BYTES: usize = STACK_BYTES + STACK_BYTES / 4;
const MOST_ATTEMPTS: u64 = 2;

pub(crate) struct Admitted {
    pub document: Document,
    pub post: Option<Post>,
}

enum Trial {
    Survived(Post),
    Unavailable,
    Killed,
}

pub(crate) fn admit(
    bytes: Vec<u8>,
    equipment: &Equipment,
    inbox: &Receiver<Message>,
    time_limit: Duration,
) -> Result<Admitted, OpenError> {
    let data = PdfData::from(bytes);
    for attempt in 1..=MOST_ATTEMPTS {
        let post = match try_out(StationId(attempt), &data, equipment, inbox, time_limit)? {
            Trial::Survived(post) => Some(post),
            Trial::Unavailable => None,
            Trial::Killed => continue,
        };
        let document = open_here(data, equipment.password.clone())?;
        return Ok(Admitted { document, post });
    }
    Err(OpenError::TooDemanding)
}

fn open_here(data: PdfData, password: Option<String>) -> Result<Document, OpenError> {
    let opening = thread::Builder::new()
        .name("recto-opening".into())
        .stack_size(OPENING_STACK_BYTES)
        .spawn(move || Document::from_data(data, password.as_deref()))?;
    opening.join().unwrap_or(Err(OpenError::Damaged))
}

fn try_out(
    id: StationId,
    data: &PdfData,
    equipment: &Equipment,
    inbox: &Receiver<Message>,
    time_limit: Duration,
) -> Result<Trial, OpenError> {
    let Some(station) = Station::separate(id, equipment) else {
        return Ok(Trial::Unavailable);
    };
    let edition = Edition::default();
    station.open_unknown(edition, data.clone());
    let mut post = Post {
        id,
        station,
        opened_at: Instant::now(),
        ready: false,
        memory_at_start: 0,
        opened: HashSet::from([edition]),
    };
    loop {
        let rest = time_limit.saturating_sub(post.opened_at.elapsed());
        let Ok(message) = inbox.recv_timeout(rest) else {
            return if post.ready {
                Err(OpenError::TooDemanding)
            } else {
                Ok(Trial::Unavailable)
            };
        };
        let Message::Station(from, event) = message else {
            continue;
        };
        if from != id {
            continue;
        }
        match event {
            StationEvent::Said(Reply::Ready { memory }) => {
                post.ready = true;
                post.memory_at_start = memory;
            }
            StationEvent::Said(Reply::Opened { outcome, .. }) => {
                outcome.into_result()?;
                return Ok(Trial::Survived(post));
            }
            StationEvent::Said(_) => {}
            StationEvent::Gone(_) if !post.ready => return Ok(Trial::Unavailable),
            StationEvent::Gone(End::KilledFromOutside) => return Ok(Trial::Killed),
            StationEvent::Gone(End::OutOfMemory) => return Err(OpenError::TooDemanding),
            StationEvent::Gone(End::Crashed) => return Err(OpenError::Damaged),
        }
    }
}
