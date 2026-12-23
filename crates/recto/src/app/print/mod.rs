mod card;
mod lists;
mod preview;
mod rows;
mod strip;
mod view;

use super::edit::messages::MessageAction;
use super::{Recto, Tab, TabId};
use crate::edits::WorkInProgress;
use crate::printing::PrintControl;
use crate::printing::choices::Wishes;
use crate::printing::habits::Habits;
use crate::printing::office::Office;
use crate::printing::pictures::Preview;
use crate::session::title_of;
use crate::storage::Shelf;
use card::Card;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use gpui::{AnyWindowHandle, Context, SharedString, Task, Window};
use recto_document::Document;
use recto_edit::EditSession;
use recto_i18n::Texts;
use recto_print::{Control, Failure, Hint, Job, Outcome, OwnerWindow, Printer, Progress};
use recto_render::Verdict;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use strip::Strip;

const HINTS_AFTER: Duration = Duration::from_millis(160);
const PATIENCE: Duration = Duration::from_millis(500);
const PRINTERS_ARE_LISTED_WITHIN: Duration = Duration::from_millis(80);
const BETWEEN_REPORTS: Duration = Duration::from_millis(60);

enum News {
    Hints(Vec<Hint>),
    Progress(Progress),
    NoDialog(Box<Job>),
    Installed(Result<Vec<Printer>, Failure>, Habits),
    Nearby(Vec<Printer>),
    Connected(String, Result<Option<Printer>, Failure>),
    Picture(usize, Option<Preview>),
    Finished(Result<Outcome, Failure>),
    GivenUp(Failure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Asking,
    Sending(Instant),
    Over,
}

struct Run {
    number: u64,
    tab: TabId,
    control: Control,
    news: UnboundedSender<News>,
    stage: Stage,
    hints: Vec<Hint>,
    progress: Option<Progress>,
    began: Instant,
    is_protected: bool,
}

impl Drop for Run {
    fn drop(&mut self) {
        if self.stage == Stage::Asking {
            self.control.cancel();
        }
    }
}

#[derive(Default)]
pub(super) struct Printing {
    office: Option<Arc<dyn Office>>,
    shelf: Option<Shelf>,
    attempts: u64,
    run: Option<Run>,
    waiting: Option<Task<()>>,
    strip: Strip,
    card: Option<Box<Card>>,
    last: Option<Attempt>,
    withdrawn: HashSet<u64>,
    postponed: Option<Postponed>,
}

struct Postponed {
    tab: TabId,
    wishes: Option<Wishes>,
    window: AnyWindowHandle,
}

struct Attempt {
    number: u64,
    tab: TabId,
    wishes: Option<Wishes>,
}

struct Paperwork {
    work: Option<WorkInProgress>,
    document: Document,
    has_changes: bool,
    may_be_printed: Option<bool>,
    title: String,
    current_page: usize,
    quarter_turns: u8,
}

impl Paperwork {
    fn into_job(self) -> Result<Job, Failure> {
        let shown = match self.work.map(WorkInProgress::document) {
            Some(Ok(document)) => document,
            Some(Err(error)) if self.has_changes => return Err(Failure::Other(error.to_string())),
            Some(Err(_)) | None => self.document.clone(),
        };
        let opened_with_password = self.document.password().is_some();
        let may_be_printed = self.may_be_printed.unwrap_or_else(|| {
            EditSession::new(self.document)
                .permissions()
                .map_or(true, |allowed| allowed.opened_as_owner || allowed.print)
        });
        Ok(Job {
            current_page: self.current_page,
            quarter_turns: self.quarter_turns,
            opened_with_password,
            author_allows_printing: may_be_printed,
            ..Job::new(shown, self.title)
        })
    }
}

fn reporting_to(news: &UnboundedSender<News>) -> Control {
    let news = news.clone();
    let reported: Mutex<Option<Instant>> = Mutex::new(None);
    Control::new(move |progress| {
        let now = Instant::now();
        let mut reported = match reported.lock() {
            Ok(reported) => reported,
            Err(poisoned) => poisoned.into_inner(),
        };
        if reported.is_none_or(|before| now.duration_since(before) >= BETWEEN_REPORTS) {
            *reported = Some(now);
            let _ = news.unbounded_send(News::Progress(progress));
        }
    })
}

fn finish(office: &dyn Office, result: Result<Outcome, Failure>, news: &UnboundedSender<News>) {
    let sent = match &result {
        Ok(Outcome::Sent(sent)) => Some(sent.clone()),
        _ => None,
    };
    let _ = news.unbounded_send(News::Finished(result));
    if let Some(Err(failure)) = sent.map(|sent| office.follow(&sent)) {
        let _ = news.unbounded_send(News::GivenUp(failure));
    }
}

fn list_printers(
    office: &dyn Office,
    shelf: Option<&Shelf>,
    control: &Control,
    news: &UnboundedSender<News>,
) {
    let habits = shelf.map(|shelf| Habits::read(&shelf.read()));
    let installed = office.installed(control);
    let has_service = installed.is_ok();
    let _ = news.unbounded_send(News::Installed(installed, habits.unwrap_or_default()));
    let nearby = if has_service {
        office.nearby(control).unwrap_or_default()
    } else {
        Vec::new()
    };
    let _ = news.unbounded_send(News::Nearby(nearby));
}

fn reason_of(failure: &Failure, texts: Texts) -> SharedString {
    match failure {
        Failure::NoPrintService | Failure::NoSystemDialog => {
            texts.print_problem_no_service().into()
        }
        Failure::PrinterGone => texts.print_problem_gone().into(),
        Failure::PrinterRefusesJobs => texts.print_problem_refuses().into(),
        Failure::SignInRequired => texts.print_problem_sign_in().into(),
        Failure::FormatRefused => texts.print_problem_format().into(),
        Failure::NoAnswer | Failure::ConnectionLost(_) => texts.print_problem_connection().into(),
        Failure::PageUnreadable { page } => texts.print_problem_page(page + 1).into(),
        Failure::NoPages => texts.print_range_invalid().into(),
        Failure::Stopped(reason) | Failure::Other(reason) => reason.clone().into(),
        Failure::Storage(error) => error.to_string().into(),
    }
}

fn text_of(hint: Hint, texts: Texts) -> &'static str {
    match hint {
        Hint::AuthorRestrictsPrinting => texts.print_restricted_hint(),
        Hint::PrintedWithoutPassword => texts.print_unprotected_hint(),
    }
}

impl Recto {
    pub fn print_with(&mut self, office: Arc<dyn Office>) {
        self.printing.office = Some(office);
    }

    pub fn remember_printing_in(&mut self, folder: &Path) {
        self.printing.shelf = Some(Shelf::new(folder, "printing").without_copies());
    }

    pub fn is_printing(&self) -> bool {
        self.printing.run.is_some()
    }

    fn paperwork(&mut self, id: TabId, cx: &mut Context<Self>) -> Option<Paperwork> {
        self.tab_of(id)?.reader()?;
        self.prepare_edits(id, cx);
        let draft = self.draft_in_progress(cx);
        let tab = self.tabs.iter_mut().find(|tab| tab.id == id)?;
        let title = tab.title.to_string();
        let reader = tab.reader_mut()?;
        let has_changes = draft.is_some() || reader.is_changed();
        let allowed = reader.facts.as_ref().map(|facts| facts.permissions);
        Some(Paperwork {
            work: reader
                .edits
                .as_mut()
                .map(|edits| edits.work_in_progress(draft)),
            document: reader.document.clone(),
            has_changes,
            may_be_printed: allowed.map(|allowed| allowed.opened_as_owner || allowed.print),
            title,
            current_page: reader.page(),
            quarter_turns: reader.pages.turns().quarters() as u8,
        })
    }

    pub(super) fn print_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.current {
            self.begin_printing(id, None, window, cx);
        }
    }

    pub(super) fn print_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Attempt { tab, wishes, .. }) = self.printing.last.take() else {
            return;
        };
        if self.tab_of(tab).is_some() {
            self.activate(tab, window, cx);
            self.begin_printing(tab, wishes, window, cx);
        }
    }

    fn begin_printing(
        &mut self,
        id: TabId,
        wishes: Option<Wishes>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_running = |run: &Run| !run.control.is_cancelled();
        let is_occupied = self.printing.run.as_ref().is_some_and(is_running);
        if is_occupied || self.is_presenting() || self.waits_for_an_answer() {
            return;
        }
        if self
            .printing
            .card
            .as_ref()
            .is_some_and(|card| card.is_leaving)
        {
            self.remove_card();
        }
        if self.printing.card.is_some() {
            return;
        }
        let Some(office) = self.printing.office.clone() else {
            return;
        };
        let reader = self.tab_of(id).and_then(Tab::reader);
        match reader.map(|reader| reader.renderer.verdict()) {
            Some(Verdict::Harmless) => {}
            Some(Verdict::Hostile) => {
                let reason = self.texts.open_failed_damaged();
                self.tell(self.texts.print_failed(reason), None, cx);
                return;
            }
            Some(Verdict::Pending) => {
                self.printing.postponed = Some(Postponed {
                    tab: id,
                    wishes,
                    window: window.window_handle(),
                });
                return;
            }
            None => return,
        }
        let Some(paperwork) = self.paperwork(id, cx) else {
            return;
        };
        self.close_menu(cx);
        self.close_link(cx);
        let owner = office.owner(window);
        let is_protected = paperwork.document.password().is_some();
        let (news, control) = self.begin_run(id, Stage::Asking, is_protected, window, cx);
        self.printing.last = Some(Attempt {
            number: self.printing.attempts,
            tab: id,
            wishes,
        });
        let shelf = self.printing.shelf.clone();
        self.work_apart(cx, move || {
            ask_and_print(paperwork, &*office, &owner, shelf.as_ref(), &control, &news);
        });
    }

    pub(super) fn begin_postponed_printing(&mut self, examined: TabId, cx: &mut Context<Self>) {
        let is_meant = |postponed: &mut Postponed| postponed.tab == examined;
        let Some(postponed) = self.printing.postponed.take_if(is_meant) else {
            return;
        };
        if self.current != Some(examined) {
            return;
        }
        let app = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = postponed.window.update(cx, |_, window, cx| {
                app.update(cx, |app, cx| {
                    app.begin_printing(postponed.tab, postponed.wishes, window, cx);
                })
            });
        });
    }

    fn begin_run(
        &mut self,
        tab: TabId,
        stage: Stage,
        is_protected: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (UnboundedSender<News>, Control) {
        if let Some(former) = self.printing.run.take()
            && matches!(former.stage, Stage::Sending(_))
        {
            self.printing.withdrawn.insert(former.number);
        }
        self.printing.attempts += 1;
        let number = self.printing.attempts;
        let (news, inbox) = unbounded();
        self.listen_to_news(number, inbox, window, cx);
        let control = reporting_to(&news);
        self.printing.run = Some(Run {
            number,
            tab,
            control: control.clone(),
            news: news.clone(),
            stage,
            hints: Vec::new(),
            progress: None,
            began: cx.background_executor().now(),
            is_protected,
        });
        self.printing.waiting = Some(cx.spawn(async move |app, cx| {
            for wait in [HINTS_AFTER, PATIENCE - HINTS_AFTER] {
                cx.background_executor().timer(wait).await;
                let _ = app.update(cx, |_, cx| cx.notify());
            }
        }));
        cx.notify();
        (news, control)
    }

    fn work_apart(&mut self, cx: &mut Context<Self>, work: impl FnOnce() + Send + 'static) {
        let started = thread::Builder::new()
            .name("recto-print".into())
            .spawn(work);
        if let Err(error) = started {
            self.finish_run(self.printing.attempts, Err(Failure::Storage(error)), cx);
        }
    }

    fn listen_to_news(
        &self,
        number: u64,
        mut inbox: UnboundedReceiver<News>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |app, cx| {
            while let Some(news) = inbox.next().await {
                let heard = app.update_in(cx, |app, window, cx| {
                    app.hear_printing(number, news, window, cx);
                });
                if heard.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn run_of(&mut self, number: u64) -> Option<&mut Run> {
        self.printing
            .run
            .as_mut()
            .filter(|run| run.number == number)
    }

    fn card_of(&mut self, number: u64) -> Option<&mut Card> {
        self.printing
            .card
            .as_deref_mut()
            .filter(|card| card.number == number)
    }

    fn hear_printing(
        &mut self,
        number: u64,
        news: News,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match news {
            News::Hints(hints) => {
                if let Some(run) = self.run_of(number) {
                    run.hints = hints;
                }
            }
            News::Progress(progress) => {
                let now = cx.background_executor().now();
                if let Some(run) = self.run_of(number) {
                    run.progress = Some(progress);
                    if run.stage == Stage::Asking {
                        run.stage = Stage::Sending(now);
                    }
                }
            }
            News::NoDialog(job) => {
                let is_wanted = self
                    .run_of(number)
                    .is_some_and(|run| !run.control.is_cancelled());
                if is_wanted {
                    self.prepare_card(number, *job, window, cx);
                }
            }
            News::Installed(result, habits) => {
                self.receive_installed(number, result, habits, window, cx);
            }
            News::Nearby(printers) => self.receive_nearby(number, printers, cx),
            News::Connected(id, result) => self.receive_connected(number, &id, result, cx),
            News::Picture(page, preview) => self.receive_preview(number, page, preview),
            News::Finished(result) => self.finish_run(number, result, cx),
            News::GivenUp(failure) => self.explain_print_failure(number, &failure, cx),
        }
        cx.notify();
    }

    fn finish_run(
        &mut self,
        number: u64,
        result: Result<Outcome, Failure>,
        cx: &mut Context<Self>,
    ) {
        let run = self.printing.run.take_if(|run| run.number == number);
        self.printing.withdrawn.remove(&number);
        let texts = self.texts;
        let is_protected = run.as_ref().is_some_and(|run| run.is_protected);
        match result {
            Ok(Outcome::Sent(_)) => self.say(texts.print_done(), cx),
            Ok(Outcome::Saved(path)) => {
                let saved = texts.file_saved_as(&title_of(&path));
                if is_protected {
                    let text = format!("{saved}. {}", texts.print_saved_unprotected());
                    self.tell(text, None, cx);
                } else {
                    self.say(saved, cx);
                }
            }
            Ok(Outcome::Cancelled) => {}
            Err(failure) => self.explain_print_failure(number, &failure, cx),
        }
        drop(run);
        self.leave_once_written(cx);
        cx.notify();
    }

    fn explain_print_failure(&mut self, number: u64, failure: &Failure, cx: &mut Context<Self>) {
        let texts = self.texts;
        let text = texts.print_failed(&reason_of(failure, texts));
        let can_repeat = self
            .printing
            .last
            .as_ref()
            .is_some_and(|last| last.number == number && self.tab_of(last.tab).is_some());
        let action = can_repeat.then(|| (texts.common_retry().into(), MessageAction::PrintAgain));
        self.tell(text, action, cx);
    }

    pub(super) fn is_sending_pages(&self) -> bool {
        let run = self.printing.run.as_ref();
        !self.printing.withdrawn.is_empty()
            || run.is_some_and(|run| matches!(run.stage, Stage::Sending(_)))
    }

    pub(super) fn leave_print_dialog(&mut self, tab: Option<TabId>, cx: &mut Context<Self>) {
        let concerns = |own: TabId| tab.is_none_or(|tab| tab == own);
        let asks = self
            .printing
            .run
            .as_ref()
            .is_some_and(|run| run.stage == Stage::Asking && concerns(run.tab));
        if asks {
            self.cancel_printing(cx);
        }
        if self
            .printing
            .card
            .as_ref()
            .is_some_and(|card| concerns(card.tab))
        {
            self.dismiss_card(cx);
        }
    }

    fn cancel_printing(&mut self, cx: &mut Context<Self>) {
        if let Some(run) = &self.printing.run {
            run.control.cancel();
            cx.notify();
        }
        if self
            .printing
            .run
            .as_ref()
            .is_some_and(|run| run.stage == Stage::Asking)
        {
            self.printing.run = None;
        }
        self.leave_once_written(cx);
    }

    pub fn press_print(
        &mut self,
        control: PrintControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if control == PrintControl::Stop {
            self.cancel_printing(cx);
            self.focus.focus(window, cx);
        } else {
            self.press_on_card(control, window, cx);
        }
    }
}

fn ask_and_print(
    paperwork: Paperwork,
    office: &dyn Office,
    owner: &OwnerWindow,
    shelf: Option<&Shelf>,
    control: &Control,
    news: &UnboundedSender<News>,
) {
    let job = match paperwork.into_job() {
        Ok(job) => job,
        Err(failure) => {
            let _ = news.unbounded_send(News::Finished(Err(failure)));
            return;
        }
    };
    if control.is_cancelled() {
        let _ = news.unbounded_send(News::Finished(Ok(Outcome::Cancelled)));
        return;
    }
    let _ = news.unbounded_send(News::Hints(job.hints()));
    match office.ask_the_desktop(&job, owner, control) {
        Err(Failure::NoSystemDialog) => {
            let _ = news.unbounded_send(News::NoDialog(Box::new(job)));
            list_printers(office, shelf, control, news);
        }
        result => finish(office, result, news),
    }
}
