//! `⌘⇧F`: the word starts of every term across the vault's text, a header per note.

use std::ops::Range;
use std::pin::pin;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, IntoElement, Pixels, SharedString,
    Subscription, actions, div,
};
use inkra_index::live::Status;
use inkra_index::{IndexSnapshot, NoteQuery, Searched, TextFound, TextSearch};
use inkra_text::ByteOffset;
use inkra_vault::{EntryId, Jobs, Vault};

use crate::count::thousands;
use crate::feature::{CommandDecl, FeatureId, Manifest};
use crate::index::{IndexSync, Reader};
use crate::open::Open;
use crate::pane::{HeaderButton, PaneButton, boxed};
use crate::picker::runs::{IndexDelegate, Landed, Ran, Run, Runs, indexing_footer};
use crate::picker::{Arrival, Picker, PickerDelegate, Update};
use crate::shell::{Activation, FILES};
use crate::theme;
use crate::ui::IconName;
use rows::{HitKey, Results, Row};

#[cfg(test)]
mod reads_tests;
mod render;
mod rows;
#[cfg(test)]
mod tests;

actions!(vault_search, [SearchVault]);

const VAULT_SEARCH: FeatureId = FeatureId::new("vault_search");

pub(crate) static MANIFEST: Manifest = Manifest {
    id: VAULT_SEARCH,
    default_on: true,
    after_first_frame: false,
    commands: &[CommandDecl::new::<SearchVault>(&["cmd-shift-f"])],
    panes: &[],
    buttons: &[PaneButton {
        pane: FILES,
        button: HeaderButton {
            id: "sidebar-search",
            icon: IconName::Search,
            tooltip: "Search vault",
            action: boxed::<SearchVault>,
        },
    }],
    layers: &[],
    activate,
};

/// No state of its own: each search builds its delegate on the index and the vault.
fn activate(fcx: &mut Activation) {
    fcx.on_command::<SearchVault>(|_, fcx| {
        let (Some(links), Some(vault)) = (fcx.index(), fcx.vault()) else {
            return;
        };
        fcx.open_picker(
            |cx| VaultSearchDelegate::new(&links, vault, cx),
            |event: &HitActivated, fcx| fcx.open(event.note, Some(event.range.clone()), event.open),
        );
    });
}

/// Search spec D9: past it the footer asks for a narrower query.
const LIMIT: usize = 1_000;

/// A run's answer, the notes its reads found stale, and when it was ready, for the release log line.
pub(crate) struct Found {
    searched: Searched,
    stale: Vec<EntryId>,
    /// The candidates read, from disk or the text cache.
    reads: usize,
    started: Instant,
    /// When the first hit was read; until answers stream, it shows only when the search is done.
    first_hits: Duration,
}

/// The release log line of one answer; `read` counts the candidates read, from disk or the text cache.
pub(crate) fn search_line(first_hits: Duration, landed: Duration, read: usize) -> String {
    format!("search: first hits {first_hits:?}, landed {landed:?}, read {read}")
}

/// A hit was confirmed; vault search opens its note with `range` selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HitActivated {
    pub(crate) note: EntryId,
    pub(crate) range: Range<ByteOffset>,
    pub(crate) open: Open,
}

impl EventEmitter<HitActivated> for Picker<VaultSearchDelegate> {}

pub(crate) struct VaultSearchDelegate {
    links: Entity<IndexSync>,
    /// A header's path, read when the rows land.
    vault: Entity<Vault>,
    results: Results,
    answered: Answered,
    runs: Runs,
    _subscriptions: Vec<Subscription>,
}

/// What the empty text answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answered {
    /// An empty field, or no result yet: nothing to say.
    Blank,
    /// The field holds no term, so no note can match.
    NoTerm,
    Query,
}

impl VaultSearchDelegate {
    pub(crate) fn new(
        links: &Entity<IndexSync>,
        vault: Entity<Vault>,
        cx: &mut Context<Picker<Self>>,
    ) -> Self {
        // No `NotesChanged`: every build and load notifies, and `observe` refreshes on it.
        let subscriptions = vec![Runs::observe(links, cx)];
        Self {
            links: links.clone(),
            vault,
            results: Results::default(),
            answered: Answered::Blank,
            runs: Runs::default(),
            _subscriptions: subscriptions,
        }
    }

    /// No rows and no run behind them: an empty field, a field with no term.
    fn answer(&mut self, answered: Answered) {
        self.results = Results::default();
        self.answered = answered;
    }

    fn footer(&self, cx: &App) -> Option<SharedString> {
        if self.results.rows.is_empty() {
            return None;
        }
        if self.results.limit_reached {
            return Some(format!("{}+ results; refine the query", thousands(LIMIT)).into());
        }
        indexing_footer(self.links.read(cx).status())
    }
}

impl IndexDelegate for VaultSearchDelegate {
    type Found = Found;
    type Key = HitKey;
    type Reads = Reader;

    fn runs(&mut self) -> &mut Runs {
        &mut self.runs
    }

    fn sync(&self) -> &Entity<IndexSync> {
        &self.links
    }

    fn query(&mut self, text: &str, _: Run) -> Option<NoteQuery> {
        if text.is_empty() {
            self.answer(Answered::Blank);
            return None;
        }
        let query = NoteQuery::new(text, None, &[]);
        if query.is_empty() {
            self.answer(Answered::NoTerm);
            return None;
        }
        Some(query)
    }

    fn reads(&self, cx: &App) -> Reader {
        self.links.read(cx).reader(cx)
    }

    async fn search(
        reader: Reader,
        snapshot: &IndexSnapshot,
        query: &NoteQuery,
        _: &dyn Jobs,
        cancel: &AtomicBool,
    ) -> Option<Found> {
        let started = Instant::now();
        let candidates = snapshot.candidates(query, cancel)?;
        let mut search = TextSearch::new(query, LIMIT);
        let mut first_hits = None;
        let mut reads = pin!(reader.stream(candidates));
        while let Some((candidate, read)) = reads.next().await {
            let more = search.read(&candidate, read, cancel);
            if first_hits.is_none() && search.hits() > 0 {
                first_hits = Some(started.elapsed());
            }
            if !more {
                break;
            }
        }
        let TextFound {
            searched,
            stale,
            reads,
        } = search.finish(cancel)?;
        Some(Found {
            searched,
            stale,
            reads,
            started,
            first_hits: first_hits.unwrap_or_else(|| started.elapsed()),
        })
    }

    fn show(&mut self, landed: Landed<Found>, cx: &mut Context<Picker<Self>>) {
        let found = landed.found;
        let elapsed = found.started.elapsed();
        if cfg!(not(debug_assertions)) {
            crate::logger::stderr(search_line(found.first_hits, elapsed, found.reads));
        }
        if !found.stale.is_empty() {
            self.links
                .update(cx, |links, cx| links.stale(&found.stale, cx));
        }
        let vault = self.vault.read(cx);
        self.results = Results::new(found.searched, |note| {
            vault.entry(note).map(|entry| &entry.path)
        });
        self.answered = Answered::Query;
    }

    fn key(&self, ix: usize) -> Option<HitKey> {
        self.results.key(ix)
    }
}

impl PickerDelegate for VaultSearchDelegate {
    type Matches = Ran<<Self as IndexDelegate>::Found>;

    fn key_context(&self) -> &'static str {
        "VaultSearch"
    }

    fn label(&self) -> &'static str {
        "Search notes"
    }

    fn placeholder(&self) -> &'static str {
        "Search notes…"
    }

    fn empty_text(&self, cx: &App) -> Option<SharedString> {
        if let Some(text) = self.runs.scanning_text() {
            return Some(text);
        }
        match self.answered {
            Answered::Blank => None,
            // While loads land, a query no note matches yet may still match.
            Answered::Query => match self.links.read(cx).status() {
                Status::Indexing { loaded, total } => Some(
                    format!(
                        "No matches in {} of {} notes indexed so far",
                        thousands(loaded),
                        thousands(total)
                    )
                    .into(),
                ),
                Status::Scanning | Status::Ready => Some("No matches".into()),
            },
            Answered::NoTerm => Some("No matches".into()),
        }
    }

    fn match_count(&self) -> usize {
        self.results.rows.len()
    }

    fn is_selectable(&self, ix: usize) -> bool {
        matches!(self.results.rows.get(ix), Some(Row::Hit(_)))
    }

    fn update_matches(
        &mut self,
        query: &str,
        cx: &mut Context<Picker<Self>>,
    ) -> Update<Self::Matches> {
        Runs::update_matches(self, query, cx)
    }

    fn apply_matches(
        &mut self,
        matches: Self::Matches,
        selected: Option<usize>,
        cx: &mut Context<Picker<Self>>,
    ) -> Arrival {
        Runs::apply_matches(self, matches, selected, cx)
    }

    fn confirm(&mut self, ix: usize, open: Open, cx: &mut Context<Picker<Self>>) {
        if let Some(Row::Hit(hit)) = self.results.rows.get(ix) {
            cx.emit(HitActivated {
                note: hit.note,
                range: hit.range.clone(),
                open,
            });
        }
    }

    fn render_row(&self, ix: usize, _: bool, cx: &mut Context<Picker<Self>>) -> AnyElement {
        match self.results.rows.get(ix) {
            Some(Row::Header(header)) => render::header(header, ix > 0, cx),
            Some(Row::Hit(hit)) => render::hit(hit, self.results.digits, theme::current(cx)),
            None => div().into_any_element(),
        }
    }

    fn row_label(&self, ix: usize) -> SharedString {
        match self.results.rows.get(ix) {
            Some(Row::Header(header)) => header.label.clone(),
            Some(Row::Hit(hit)) => hit.label.clone(),
            None => SharedString::default(),
        }
    }

    fn render_footer(&self, cx: &mut Context<Picker<Self>>) -> Option<AnyElement> {
        self.footer(cx).map(IntoElement::into_any_element)
    }

    fn row_height(&self) -> Pixels {
        theme::UI_LINE_HEIGHT
    }
}
