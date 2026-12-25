
pub const APC_LIMIT: usize = 65_536;

pub const CREDITS: u32 = 2;

const MAX_APC: usize = 262_144;

pub mod feature {
    pub const BLOBS: &str = "blobs";
    pub const ANNOTATE: &str = "annotate";
    pub const TRAY: &str = "tray";
    pub const PICKER_TAP: &str = "picker-tap";
    pub const HOLD: &str = "hold";
    pub const INLINE: &str = "inline";
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feature {
    #[default]
    Unknown,
    Off,
    On,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stated<T> {
    #[default]
    Unknown,
    Invalid,
    Known(T),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FeatureSet {
    pub blobs: Feature,
    pub apc: Stated<usize>,
    pub credits: Stated<u32>,
    pub annotate: Feature,
    pub kinds: Option<Vec<String>>,
    pub tray: Feature,
    pub picker_tap: Feature,
    pub hold: Feature,
    pub inline: Feature,
    pub phone: Feature,
    pub windows_osc877: Feature,
}

impl FeatureSet {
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

    pub fn restate(&mut self, features: &[String]) {
        self.scan(features);
    }

    pub fn saw_osc877(&mut self) {
        self.windows_osc877 = Feature::On;
    }

    pub fn apc_limit(&self) -> usize {
        match self.apc {
            Stated::Known(apc) => apc,
            Stated::Unknown | Stated::Invalid => APC_LIMIT,
        }
    }

    pub fn credits_limit(&self) -> u32 {
        match self.credits {
            Stated::Known(credits) => credits,
            Stated::Unknown | Stated::Invalid => CREDITS,
        }
    }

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

fn listed(features: &[String], name: &str) -> Feature {
    if features.iter().any(|stated| stated == name) {
        Feature::On
    } else {
        Feature::Off
    }
}

fn stated_apc(apc: usize) -> Stated<usize> {
    if apc == 0 || apc > MAX_APC {
        Stated::Invalid
    } else {
        Stated::Known(apc)
    }
}

fn stated_credits(credits: u32) -> Stated<u32> {
    if credits == 0 {
        Stated::Invalid
    } else {
        Stated::Known(credits)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposerLayout {
    Tray,
    InlineWorkingRow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Echo {
    NoLocalEcho,
    Program,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutPolicy {
    pub composer: ComposerLayout,
    pub picker_tap: bool,
    pub kbd_as_button: bool,
    pub echo: Echo,
}

pub fn layout_policy(features: &FeatureSet, phase: Phase) -> LayoutPolicy {
    LayoutPolicy {
        composer: if features.tray == Feature::On {
            ComposerLayout::Tray
        } else {
            ComposerLayout::InlineWorkingRow
        },
        picker_tap: features.picker_tap == Feature::On,
        kbd_as_button: features.phone == Feature::On,
        echo: if features.phone == Feature::Off && phase == Phase::Running {
            Echo::Program
        } else {
            Echo::NoLocalEcho
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorProps {
    pub typeahead: bool,
    pub sendable: bool,
}

pub fn editor_props(phase: Phase, draft_len: usize) -> EditorProps {
    EditorProps {
        typeahead: matches!(phase, Phase::Starting),
        sendable: draft_len > 0,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlobTransport {
    TernBlobDir {
        path: String,
    },
    TspBlobs {
        chunk_size: usize,
        credits: u32,
    },
}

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
