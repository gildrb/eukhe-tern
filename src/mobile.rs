//! Mobile, touch and transport policy over one Tern feature reply.
//!
//! The session layer decodes the `hello` reply — and every later
//! `features` event, which replaces the reply's list wholesale — into
//! a [`FeatureSet`] once, then asks here how the dock lays out
//! ([`layout_policy`]), which props the focused composer carries
//! ([`editor_props`]), and how image bytes travel ([`blob_transport`]).
//! Everything is a pure decision over that one record: no IO, no
//! input parsing, no drawing, and each question answered in exactly
//! one place.
//!
//! The reasons sit with the policies they settle: a phone attached
//! as the pane's window changes what the composer, pickers and
//! overlays should be; a terminal without `tray` needs running work
//! described another way; and on a slow link — ssh, mosh, a phone
//! over the network — input prediction belongs to the terminal, not
//! the program.

/// The largest message body sent in one piece unless the reply says
/// otherwise: v1's assumed `apc`.
pub const APC_LIMIT: usize = 65_536;

/// Frames a surface may leave unacknowledged unless the reply says
/// otherwise: v1's assumed `credits`.
pub const CREDITS: u32 = 2;

/// The longest APC string Tern's parser reads at all, everything
/// after `ESC _` included. A reply claiming an `apc` past it can
/// never see a piece that large arrive whole.
const MAX_APC: usize = 262_144;

/// Feature names of the terminal's `features` list — the `hello`
/// reply's and every `features` event's. Terminal-side only: the
/// names a program advertises about itself (`edit`, `undo`, `send`)
/// go out in its own hello and are not something it tracks.
pub mod feature {
    /// The `b` verb and the `blobs` query: image bytes can travel.
    pub const BLOBS: &str = "blobs";
    /// An `image`'s `annotate` action opens the user's annotator; the
    /// drawn-on picture comes back as a `change`.
    pub const ANNOTATE: &str = "annotate";
    /// A `col` with `role:"omp.tray"` in the dock is a tray of live
    /// cards the terminal lays out and drives itself.
    pub const TRAY: &str = "tray";
    /// A phone's `picker` honors `tap:"select"`.
    pub const PICKER_TAP: &str = "picker-tap";
    /// An `editor` or `input` hears of a key it lists in `hold` being
    /// held, and of the hold ending, as `hold` events.
    pub const HOLD: &str = "hold";
    /// `o` takes `inline:true` on a `screen` surface, drawing it in
    /// place of the live inline one.
    pub const INLINE: &str = "inline";
}

/// What the terminal has said about one feature. The three states
/// never collapse into a boolean: an optimistic start with no reply
/// yet is [`Feature::Unknown`], not a false "off", and a `features`
/// event replaces the whole list, so [`Feature::Off`] always means
/// "the terminal's current word is no".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feature {
    /// No reply or `features` event has arrived yet.
    #[default]
    Unknown,
    /// The terminal's current list leaves the feature out.
    Off,
    /// The terminal's current list has the feature.
    On,
}

/// What the terminal stated for a numeric reply field: nothing yet,
/// a value too broken to use, or the value itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stated<T> {
    /// No reply has arrived yet.
    #[default]
    Unknown,
    /// The reply arrived, but its value is unusable as stated: an
    /// `apc` of zero or past what Tern's parser reads at all, or
    /// `credits` of zero.
    Invalid,
    /// The value the terminal gave.
    Known(T),
}

/// What the terminal has said it is and draws, as of the last `hello`
/// reply or `features` event.
///
/// [`Default`] is nothing stated: the session builds one with
/// [`FeatureSet::from_reply`] when the reply lands and folds every
/// later `features` event in with [`FeatureSet::restate`] — a phone
/// attaching or detaching changes the list mid-session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureSet {
    /// `blobs`: the terminal takes the `b` verb and answers the
    /// `blobs` query.
    pub blobs: Feature,
    /// The reply's `apc`: the largest message body to send unchunked.
    pub apc: Stated<usize>,
    /// The reply's `credits`: frames that may be unacknowledged.
    pub credits: Stated<u32>,
    /// `annotate`: an `image`'s `annotate` action opens the user's
    /// annotator over the picture; without it, clicks stay on Tern's
    /// own `zoom`.
    pub annotate: Feature,
    /// The reply's `kinds`: every node kind it draws, `None` until
    /// the reply. A kind the list leaves out can be described another
    /// way — the handshake's fallback rule.
    pub kinds: Option<Vec<String>>,
    /// `tray`: the dock's composer tray, laid out and driven by the
    /// terminal itself.
    pub tray: Feature,
    /// `picker-tap`: a phone's pickers take `tap:"select"`; a daemon
    /// leaves this out while a window that can't is attached.
    pub picker_tap: Feature,
    /// `hold`: fields hear of held keys as `hold` events; left out
    /// while a Tern too old to report them shows the pane.
    pub hold: Feature,
    /// `inline`: a `screen` surface can draw in place of the live
    /// inline one; left out while an old Tern shows the pane.
    pub inline: Feature,
    /// A phone is likely the attached window. Never stated by name:
    /// derived once, in the one place the list is read, from
    /// `picker-tap || hold`. `Unknown` only before any list arrives.
    pub phone: Feature,
    /// The terminal writes its own messages in the ConPTY framing
    /// `OSC 877 ; tsp ; …` — Windows hosts only, since ConPTY's input
    /// parser discards APC strings. No `features` list names it: the
    /// framing the reply itself arrived in is the only signal,
    /// recorded with [`FeatureSet::saw_osc877`]. The input parser
    /// accepts both framings either way, so only `Unknown` (nothing
    /// seen) and `On` (ConPTY framing seen) ever occur.
    pub windows_osc877: Feature,
}

impl FeatureSet {
    /// Reads the terminal's `hello` reply: its `features` list, and
    /// its `apc`, `credits` and `kinds`.
    ///
    /// An `apc` of zero or past what Tern's own parser reads at all,
    /// and `credits` of zero, are unusable as stated: they land as
    /// [`Stated::Invalid`] rather than silently as the v1 defaults,
    /// so a caller can tell a broken reply from none.
    pub fn from_reply(features: &[String], apc: usize, credits: u32, kinds: &[String]) -> Self {
        let mut set = Self {
            apc: stated_apc(apc),
            credits: stated_credits(credits),
            kinds: Some(kinds.to_vec()),
            ..Self::default()
        };
        set.scan(features);
        set
    }

    /// Reads a `features` event: its list replaces the reply's
    /// wholesale. The event carries only the list, so `apc`,
    /// `credits` and `kinds` keep their reply values, and the framing
    /// observation stands.
    pub fn restate(&mut self, features: &[String]) {
        self.scan(features);
    }

    /// Records that the terminal's own messages arrived in the
    /// ConPTY framing `OSC 877 ; tsp ; …`. The reply's framing is the
    /// only signal, since no `features` list ever names it.
    pub fn saw_osc877(&mut self) {
        self.windows_osc877 = Feature::On;
    }

    /// The chunk size for message bodies: the reply's `apc` when
    /// usable, else the v1 default — what an optimistic start paints
    /// with before the reply lands.
    pub fn apc_limit(&self) -> usize {
        match self.apc {
            Stated::Known(apc) => apc,
            Stated::Unknown | Stated::Invalid => APC_LIMIT,
        }
    }

    /// The frames a surface may leave unacknowledged: the reply's
    /// `credits` when usable, else the v1 default.
    pub fn credits_limit(&self) -> u32 {
        match self.credits {
            Stated::Known(credits) => credits,
            Stated::Unknown | Stated::Invalid => CREDITS,
        }
    }

    /// Reads one `features` list — a reply's or an event's — into the
    /// flag fields, and re-derives `phone`. The one place the names
    /// are matched.
    fn scan(&mut self, features: &[String]) {
        self.blobs = listed(features, feature::BLOBS);
        self.annotate = listed(features, feature::ANNOTATE);
        self.tray = listed(features, feature::TRAY);
        self.picker_tap = listed(features, feature::PICKER_TAP);
        self.hold = listed(features, feature::HOLD);
        self.inline = listed(features, feature::INLINE);
        self.phone = if self.picker_tap == Feature::On || self.hold == Feature::On {
            Feature::On
        } else {
            Feature::Off
        };
    }
}

/// The feature's state in one `features` list.
fn listed(features: &[String], name: &str) -> Feature {
    if features.iter().any(|stated| stated == name) {
        Feature::On
    } else {
        Feature::Off
    }
}

/// The reply's `apc`, as stated.
fn stated_apc(apc: usize) -> Stated<usize> {
    // Zero (no body fits a message) or past the longest APC string
    // Tern's parser reads at all: unusable as stated.
    if apc == 0 || apc > MAX_APC {
        Stated::Invalid
    } else {
        Stated::Known(apc)
    }
}

/// The reply's `credits`, as stated.
fn stated_credits(credits: u32) -> Stated<u32> {
    // Zero unacknowledged frames allowed would stall every frame.
    if credits == 0 {
        Stated::Invalid
    } else {
        Stated::Known(credits)
    }
}

/// Where the session stands, for the policies that change while it
/// comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The session is still starting: its first frames may not be
    /// drawn yet and it cannot read input, so the terminal holds what
    /// is typed and nothing echoes locally.
    Starting,
    /// Steady state: keystrokes reach the program, and the reply — or
    /// a later `features` event — governs the layout.
    Running,
}

/// How the dock describes running work around the composer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerLayout {
    /// A `col` with `role:"omp.tray"` in the dock: Tern lays the cards
    /// out, scrolls, selects and moves through them by keyboard
    /// itself, and says what the user asked for with `tray.*`
    /// actions.
    Tray,
    /// A plain working row in the program's own dock column. Every
    /// Tern draws it, so it is also the answer while the terminal's
    /// word is still unknown.
    InlineWorkingRow,
}

/// How an overlay — an ask, a settings or hook form — is presented.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayPresentation {
    /// A sheet with detents and finger-follow dismissal: the phone's
    /// grammar for modal asks.
    Sheet,
    /// A centered card over a dimmed transcript.
    CenteredCard,
}

/// Who echoes a keystroke into the composer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Echo {
    /// The program paints nothing ahead of its own model: input
    /// prediction is the terminal's. Tern predicts typed characters
    /// for far panes itself, and while the session starts its
    /// `typeahead` holds the display, so a program-side echo would
    /// only double it.
    NoLocalEcho,
    /// A window on the machine the session runs on: the program's own
    /// editor text is the echo, and the round trip is fast.
    Program,
}

/// The dock and input layout, every field decided once from the
/// terminal's word and the session's phase. Each field's doc states
/// its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutPolicy {
    /// How running work is described in the dock. Only a terminal
    /// that lists `tray` draws the tray col and drives it — anything
    /// else (no reply yet, the tray setting off, or a phone not yet
    /// updated, all of which leave the feature out) must describe
    /// running work another way, and a plain row draws on every Tern.
    pub composer: ComposerLayout,
    /// Whether a `picker` may set `tap:"select"`: only where
    /// `picker-tap` is advertised — a daemon omits it while a window
    /// that can't is attached, and an unadvertised tap is dead
    /// weight.
    pub picker_tap: bool,
    /// Whether every `kbd` that acts also carries a titled, tappable
    /// button: a phone has no keyboard, so a keycap alone is
    /// unreachable there; a window with keys keeps it.
    pub kbd_as_button: bool,
    /// How overlays are presented: a phone answers from a sheet with
    /// detents and finger-follow dismissal; a window takes the
    /// centered card.
    pub overlay: OverlayPresentation,
    /// What echoes a keystroke. Local echo survives only on a stated
    /// non-phone window in steady state: while starting, the
    /// terminal's `typeahead` owns the display; and a phone's window
    /// rides the network, where Tern's own prediction already covers
    /// typed characters — a program-side echo would double it. The
    /// program cannot measure its link, so anything not stated
    /// otherwise is treated as remote-likely.
    pub echo: Echo,
}

/// The dock and input layout for the session's terminal and phase.
pub fn layout_policy(features: &FeatureSet, phase: Phase) -> LayoutPolicy {
    LayoutPolicy {
        composer: if features.tray == Feature::On {
            ComposerLayout::Tray
        } else {
            ComposerLayout::InlineWorkingRow
        },
        picker_tap: features.picker_tap == Feature::On,
        kbd_as_button: features.phone == Feature::On,
        overlay: if features.phone == Feature::On {
            OverlayPresentation::Sheet
        } else {
            OverlayPresentation::CenteredCard
        },
        echo: if features.phone == Feature::Off && phase == Phase::Running {
            Echo::Program
        } else {
            Echo::NoLocalEcho
        },
    }
}

/// The focused composer editor's props, as the terminal reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorProps {
    /// `typeahead` (latency): while the session starts, the program
    /// cannot read input yet — the terminal keeps what is typed,
    /// draws it at the caret and sends it once this clears, so no
    /// keystroke waits on the program's first round trips. Once
    /// running, the program's own editor text is the echo, and
    /// `typeahead` would double it.
    pub typeahead: bool,
    /// `sendable`: a `send` is an atomic submission, and an empty
    /// draft has nothing to submit — the terminal keeps Enter to
    /// itself until there is one.
    pub sendable: bool,
}

/// The focused editor's props while the session is in `phase`, its
/// draft `draft_len` characters long.
///
/// Nothing here reads the terminal's features: `send` is a capability
/// the program advertises in its own hello (eukhe-tern always does),
/// and typeahead is the program's own readiness, so both are decided
/// by the phase and the draft alone.
pub fn editor_props(phase: Phase, draft_len: usize) -> EditorProps {
    EditorProps {
        typeahead: matches!(phase, Phase::Starting),
        sendable: draft_len > 0,
    }
}

/// How image bytes reach the terminal, chosen once from the
/// environment and the terminal's word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlobTransport {
    /// Write bytes into Tern's blob cache folder — `<sha256>`, via a
    /// `.tmp<pid>` and a rename so Tern never reads a partial file —
    /// and let the `blobs` query pick them up: no pty bytes at all.
    /// `$TERN_BLOB_DIR` names the folder on the machine the program
    /// runs on, and ssh never passes it on, so a known path is itself
    /// the same-machine signal.
    TernBlobDir {
        /// The cache folder, from `$TERN_BLOB_DIR`.
        path: String,
    },
    /// Send base64 through the pty with the `b` verb — about a third
    /// again the bytes — each piece within the terminal's `apc`, paced
    /// by its `credits`: the slower the link, the more the pacing
    /// shows.
    TspBlobs {
        /// The largest body per `b` message: the reply's `apc`, or
        /// the v1 default before the reply.
        chunk_size: usize,
        /// Frames that may be unacknowledged while blobs stream.
        credits: u32,
    },
}

/// How image bytes travel for this session, or `None` when they
/// cannot: the `Option` is the guard, a caller with no transport
/// cannot reach a write path and must show the attachment another
/// way.
///
/// The blob cache folder wins when the environment names one — the
/// same-machine handover, costing no pty bytes. Otherwise only a
/// terminal that lists `blobs` takes the `b` verb; anything else — no
/// reply yet, or a terminal without the feature — carries no
/// transport at all.
pub fn blob_transport(features: &FeatureSet, blob_dir: Option<&str>) -> Option<BlobTransport> {
    if let Some(path) = blob_dir {
        return Some(BlobTransport::TernBlobDir {
            path: path.to_string(),
        });
    }
    (features.blobs == Feature::On).then(|| BlobTransport::TspBlobs {
        chunk_size: features.apc_limit(),
        credits: features.credits_limit(),
    })
}
