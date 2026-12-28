//! Group 29: slide mode + the aituber-kit emotion-tag crosswalk
//! (VTuber grill item 10, ardor leg — clean-room).
//!
//! Licence line: aituber-kit ships a CUSTOM licence (dual
//! Non-Commercial / paid Commercial) that bars commercial use of
//! its code. This module is a mechanism-only clean-room take:
//! the mode shapes, contracts and tag crosswalk are re-derived
//! from the repo's documented behaviour (README, census group-a,
//! user-facing settings documentation). NO aituber-kit code,
//! assets, or sample content crosses into this tree.
//!
//! Ardor's leg of item 10 is the authoring leg, in the group-27
//! pattern — pure, deterministic, bounded, no store state, no
//! decide() gate:
//!
//! - [`SlideMode`] — a deck of slides traversed strictly in
//!   order. `Deck = Vec<Slide { title, body, notes }>` loads
//!   whole; malformed decks are refused by name at load (empty
//!   deck; a slide with title, body and notes all empty). The
//!   current slide's narration (notes if non-empty, else
//!   title + body) is enqueued at Normal priority on the
//!   [`SpeakQueue`]; `advance()` moves on; after the last slide
//!   the mode is Finished and emits one completion event.
//! - [`SpeakQueue`] — the design's bounded prioritised queue:
//!   High (chat replies), then Normal (commentary / slide
//!   narration), then Low (idle continuation); pop is highest
//!   priority first, FIFO inside a priority. Overflow drops the oldest
//!   lowest-priority item and counts the drop (an incoming item
//!   that is itself among the lowest priority is the drop);
//!   never a panic, never unbounded growth.
//! - The emotion-tag crosswalk — the aituber dialect's inline
//!   tags (`[neutral]` `[happy]` `[sad]` `[angry]` `[relaxed]`
//!   `[surprised]`) against item 5's `[EMOTION:…]` closed set
//!   (17 emoji tags + the protocol neutral state), exactly the
//!   pairs the shared design fixes. Text level: both dialects
//!   parse to (clean text, markers at clean-text *character*
//!   offsets) under item 5's extraction semantics, and
//!   translation preserves offsets. A bracketed tag-shaped token
//!   outside the dialect's set is a named refusal
//!   (`UnknownTag`), never silently passed through; an unpaired
//!   EMOTION tag refuses `NoCounterpart`.
//!
//! Comment mode and game-commentary mode are NOT built here:
//! the census of record for this tree shows no live chat-event
//! ingestion surface and no screen-capture surface in ardor —
//! it is an authoring/project-state server (its one capture
//! surface, group 28, decodes *recorded* OpenSeeFace take files,
//! which is not a live commentary host). Both modes are named
//! not-applicable for ardor in the lane account.
//!
//! Seam: item 9's turn pipeline has not landed in this tree.
//! The slide mode and queue sit over ardor's existing pure-tool
//! surface; a host turn pipeline consumes [`SlideMode`] /
//! [`SpeakQueue`] directly when it lands. Nothing here blocks
//! on it.

use serde_json::{Map, Value, json};

use crate::tools::ToolFailure;

type R<T> = Result<T, ToolFailure>;

// ---------------------------------------------------------------------
// Speak queue
// ---------------------------------------------------------------------

/// Queue priority: High (chat replies) > Normal (commentary,
/// slide narration) > Low (idle continuation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    High,
    Normal,
    Low,
}

impl Priority {
    fn importance(self) -> u8 {
        match self {
            Priority::High => 2,
            Priority::Normal => 1,
            Priority::Low => 0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Priority::High => "high",
            Priority::Normal => "normal",
            Priority::Low => "low",
        }
    }
}

/// One queued line of speech, with the emotion tag parsed from
/// it (aituber dialect) when it carries one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Utterance {
    pub text: String,
    pub emotion: Option<AituberTag>,
    pub priority: Priority,
}

/// The bounded prioritised speak queue. Capacity is clamped to
/// at least 1 at construction — a zero-capacity queue would
/// silently drop everything, which is a defect, not a policy.
pub struct SpeakQueue {
    capacity: usize,
    items: Vec<Utterance>,
    dropped: u64,
}

impl SpeakQueue {
    pub fn new(capacity: usize) -> SpeakQueue {
        SpeakQueue {
            capacity: capacity.max(1),
            items: Vec::new(),
            dropped: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Drops counted since construction (evicted queued items
    /// plus incoming items refused at a full queue).
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Enqueue. At capacity, the oldest lowest-priority item is
    /// dropped and counted; an incoming item whose priority is
    /// not above the queue's lowest is itself the drop.
    pub fn push(&mut self, item: Utterance) {
        if self.items.len() >= self.capacity {
            let lowest = self
                .items
                .iter()
                .map(|i| i.priority.importance())
                .min()
                .unwrap_or(0);
            if item.priority.importance() <= lowest {
                self.dropped += 1;
                return;
            }
            if let Some(pos) = self
                .items
                .iter()
                .position(|i| i.priority.importance() == lowest)
            {
                self.items.remove(pos);
                self.dropped += 1;
            }
        }
        self.items.push(item);
    }

    /// Pop the highest-priority item, FIFO inside a priority.
    pub fn pop(&mut self) -> Option<Utterance> {
        if self.items.is_empty() {
            return None;
        }
        let mut best = 0usize;
        for (i, item) in self.items.iter().enumerate() {
            if item.priority.importance() > self.items[best].priority.importance() {
                best = i;
            }
        }
        Some(self.items.remove(best))
    }
}

// ---------------------------------------------------------------------
// Slide mode
// ---------------------------------------------------------------------

/// One slide of a deck. Fields are plain text; `notes` is the
/// speaker-notes narration line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slide {
    pub title: String,
    pub body: String,
    pub notes: String,
}

/// Why a deck was refused at load. Named, never a panic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeckError {
    /// The deck has no slides at all.
    EmptyDeck,
    /// Slide `index` (0-based) has title, body and notes all
    /// empty (whitespace-only counts as empty).
    EmptySlide { index: usize },
}

impl DeckError {
    pub fn code(&self) -> &'static str {
        match self {
            DeckError::EmptyDeck => "empty_deck",
            DeckError::EmptySlide { .. } => "empty_slide",
        }
    }

    pub fn message(&self) -> String {
        match self {
            DeckError::EmptyDeck => "slide deck is empty".to_string(),
            DeckError::EmptySlide { index } => {
                format!("slide {index} has empty title, body and notes")
            }
        }
    }
}

/// Events a slide mode emits over its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeEvent {
    /// The last slide was advanced past; the mode is Finished.
    Completed,
}

/// Default speak-queue capacity for a slide run. A deck's
/// narration is enqueued one slide at a time and drained by the
/// host, so this bounds a host that reads late, not deck size.
pub const DEFAULT_QUEUE_CAPACITY: usize = 64;

/// A loaded deck being presented. Traversal is strictly in
/// order; there is no skipping semantics beyond `advance()`.
pub struct SlideMode {
    slides: Vec<Slide>,
    index: usize,
    queue: SpeakQueue,
    finished: bool,
    events: Vec<ModeEvent>,
}

impl SlideMode {
    /// Load a deck whole, refusing malformed decks by name, and
    /// enqueue the first slide's narration.
    pub fn load(slides: Vec<Slide>, queue_capacity: usize) -> Result<SlideMode, DeckError> {
        if slides.is_empty() {
            return Err(DeckError::EmptyDeck);
        }
        for (index, slide) in slides.iter().enumerate() {
            if slide.title.trim().is_empty()
                && slide.body.trim().is_empty()
                && slide.notes.trim().is_empty()
            {
                return Err(DeckError::EmptySlide { index });
            }
        }
        let mut mode = SlideMode {
            slides,
            index: 0,
            queue: SpeakQueue::new(queue_capacity),
            finished: false,
            events: Vec::new(),
        };
        mode.enqueue_current();
        Ok(mode)
    }

    /// The narration line for one slide: notes when non-empty,
    /// else title and body (either may stand alone).
    pub fn narration(slide: &Slide) -> String {
        if !slide.notes.trim().is_empty() {
            return slide.notes.clone();
        }
        match (slide.title.is_empty(), slide.body.is_empty()) {
            (false, false) => format!("{}\n{}", slide.title, slide.body),
            (false, true) => slide.title.clone(),
            (true, false) => slide.body.clone(),
            (true, true) => String::new(),
        }
    }

    fn enqueue_current(&mut self) {
        if let Some(slide) = self.slides.get(self.index) {
            let text = Self::narration(slide);
            self.queue.push(Utterance {
                text,
                emotion: None,
                priority: Priority::Normal,
            });
        }
    }

    /// The slide currently being presented, if not finished.
    pub fn current(&self) -> Option<&Slide> {
        if self.finished {
            None
        } else {
            self.slides.get(self.index)
        }
    }

    /// 0-based position of the current slide.
    pub fn index(&self) -> usize {
        self.index
    }

    pub fn slide_count(&self) -> usize {
        self.slides.len()
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Move to the next slide, enqueueing its narration.
    /// Advancing past the last slide finishes the mode and
    /// emits exactly one completion event. Advancing a finished
    /// mode is a no-op that returns false (never a panic,
    /// never a second completion).
    pub fn advance(&mut self) -> bool {
        if self.finished {
            return false;
        }
        self.index += 1;
        if self.index >= self.slides.len() {
            self.finished = true;
            self.events.push(ModeEvent::Completed);
        } else {
            self.enqueue_current();
        }
        true
    }

    /// Pop the next narration utterance from the speak queue.
    pub fn pop_utterance(&mut self) -> Option<Utterance> {
        self.queue.pop()
    }

    pub fn queue_dropped(&self) -> u64 {
        self.queue.dropped()
    }

    /// Drain the events emitted so far.
    pub fn take_events(&mut self) -> Vec<ModeEvent> {
        std::mem::take(&mut self.events)
    }
}

// ---------------------------------------------------------------------
// Emotion-tag crosswalk
// ---------------------------------------------------------------------

/// The aituber dialect's closed inline-tag set. Each tag names
/// a model expression and a motion group of the matching name;
/// after a conversation completes, the `neutral` expression
/// shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AituberTag {
    Neutral,
    Happy,
    Sad,
    Angry,
    Relaxed,
    Surprised,
}

impl AituberTag {
    pub const ALL: [AituberTag; 6] = [
        AituberTag::Neutral,
        AituberTag::Happy,
        AituberTag::Sad,
        AituberTag::Angry,
        AituberTag::Relaxed,
        AituberTag::Surprised,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AituberTag::Neutral => "neutral",
            AituberTag::Happy => "happy",
            AituberTag::Sad => "sad",
            AituberTag::Angry => "angry",
            AituberTag::Relaxed => "relaxed",
            AituberTag::Surprised => "surprised",
        }
    }

    pub fn from_name(name: &str) -> Option<AituberTag> {
        AituberTag::ALL.iter().copied().find(|t| t.name() == name)
    }

    /// The model expression this tag selects.
    pub fn expression(self) -> &'static str {
        self.name()
    }

    /// The motion group this tag selects.
    pub fn motion_group(self) -> &'static str {
        match self {
            AituberTag::Neutral => "Neutral",
            AituberTag::Happy => "Happy",
            AituberTag::Sad => "Sad",
            AituberTag::Angry => "Angry",
            AituberTag::Relaxed => "Relaxed",
            AituberTag::Surprised => "Surprised",
        }
    }
}

/// One entry of item 5's closed `[EMOTION:…]` set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmotionTag {
    pub emoji: &'static str,
    pub expression: &'static str,
    pub motion_group: &'static str,
}

/// Item 5's closed set (ITEM5-SPEC.json `emotion_map`), in spec
/// order: 17 emoji tags → (expression, motion_group).
pub const EMOTION_TAGS: [EmotionTag; 17] = [
    EmotionTag {
        emoji: "😊",
        expression: "happy",
        motion_group: "Happy",
    },
    EmotionTag {
        emoji: "🤩",
        expression: "excited_star",
        motion_group: "Excited",
    },
    EmotionTag {
        emoji: "😎",
        expression: "cool",
        motion_group: "Confident",
    },
    EmotionTag {
        emoji: "😏",
        expression: "smug",
        motion_group: "Confident",
    },
    EmotionTag {
        emoji: "💪",
        expression: "determined",
        motion_group: "Confident",
    },
    EmotionTag {
        emoji: "😳",
        expression: "embarrassed",
        motion_group: "Nervous",
    },
    EmotionTag {
        emoji: "😲",
        expression: "shocked",
        motion_group: "Surprised",
    },
    EmotionTag {
        emoji: "🤔",
        expression: "thinking",
        motion_group: "Thinking",
    },
    EmotionTag {
        emoji: "👀",
        expression: "suspicious",
        motion_group: "Thinking",
    },
    EmotionTag {
        emoji: "😤",
        expression: "frustrated",
        motion_group: "Angry",
    },
    EmotionTag {
        emoji: "😢",
        expression: "sad",
        motion_group: "Sad",
    },
    EmotionTag {
        emoji: "😅",
        expression: "awkward",
        motion_group: "Nervous",
    },
    EmotionTag {
        emoji: "🙄",
        expression: "dismissive",
        motion_group: "Annoyed",
    },
    EmotionTag {
        emoji: "💕",
        expression: "adoring",
        motion_group: "Happy",
    },
    EmotionTag {
        emoji: "😂",
        expression: "laughing",
        motion_group: "Happy",
    },
    EmotionTag {
        emoji: "🔥",
        expression: "passionate",
        motion_group: "Excited",
    },
    EmotionTag {
        emoji: "✨",
        expression: "sparkle",
        motion_group: "Happy",
    },
];

pub fn emotion_by_emoji(emoji: &str) -> Option<&'static EmotionTag> {
    EMOTION_TAGS.iter().find(|t| t.emoji == emoji)
}

/// The EMOTION-dialect side of an aituber tag: the paired emoji
/// tag, or the protocol neutral state (expression `neutral`,
/// motion group `Talking`) which carries no emoji.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmotionSide {
    NeutralState,
    Tag(&'static EmotionTag),
}

/// The pairs the shared design fixes. `relaxed ↔ 😎` is the one
/// affinity pair: `cool` is the only low-arousal composed
/// expression item 5 carries.
pub fn aituber_to_emotion(tag: AituberTag) -> EmotionSide {
    match tag {
        AituberTag::Neutral => EmotionSide::NeutralState,
        AituberTag::Happy => EmotionSide::Tag(emotion_by_emoji("😊").expect("paired tag in set")),
        AituberTag::Sad => EmotionSide::Tag(emotion_by_emoji("😢").expect("paired tag in set")),
        AituberTag::Angry => EmotionSide::Tag(emotion_by_emoji("😤").expect("paired tag in set")),
        AituberTag::Surprised => {
            EmotionSide::Tag(emotion_by_emoji("😲").expect("paired tag in set"))
        }
        AituberTag::Relaxed => EmotionSide::Tag(emotion_by_emoji("😎").expect("paired tag in set")),
    }
}

/// Why a crosswalk step was refused. Named, never a panic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CrosswalkError {
    /// A tag-shaped token (or EMOTION value) outside the
    /// dialect's closed set.
    UnknownTag(String),
    /// A known EMOTION tag with no aituber counterpart (the 12
    /// unpaired tags of the closed set).
    NoCounterpart(String),
}

impl CrosswalkError {
    pub fn code(&self) -> &'static str {
        match self {
            CrosswalkError::UnknownTag(_) => "unknown_tag",
            CrosswalkError::NoCounterpart(_) => "no_counterpart",
        }
    }

    pub fn message(&self) -> String {
        match self {
            CrosswalkError::UnknownTag(tag) => format!("unknown emotion tag: {tag}"),
            CrosswalkError::NoCounterpart(tag) => {
                format!("EMOTION tag {tag} has no aituber counterpart")
            }
        }
    }
}

/// Reverse pair lookup: a paired emoji maps back to its aituber
/// tag; one of the 12 unpaired EMOTION tags refuses
/// `NoCounterpart`; anything outside the closed set refuses
/// `UnknownTag`.
pub fn emotion_to_aituber(emoji: &str) -> Result<AituberTag, CrosswalkError> {
    let Some(tag) = emotion_by_emoji(emoji) else {
        return Err(CrosswalkError::UnknownTag(emoji.to_string()));
    };
    match tag.emoji {
        "😊" => Ok(AituberTag::Happy),
        "😢" => Ok(AituberTag::Sad),
        "😤" => Ok(AituberTag::Angry),
        "😲" => Ok(AituberTag::Surprised),
        "😎" => Ok(AituberTag::Relaxed),
        other => Err(CrosswalkError::NoCounterpart(other.to_string())),
    }
}

// ---------------------------------------------------------------------
// Text level: parse to (clean text, markers at clean-text offsets)
// ---------------------------------------------------------------------

/// Which dialect a parsed marker came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Aituber,
    Emotion,
}

/// A tag found in text: its character offset in the clean text
/// and the tag itself, in the dialect it was written in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkerTag {
    Aituber(AituberTag),
    Emotion(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marker {
    /// Character offset in the clean text (item 5 semantics).
    pub offset: usize,
    pub tag: MarkerTag,
}

/// Text with its tags stripped and recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedText {
    pub clean: String,
    pub markers: Vec<Marker>,
}

/// Is `content` shaped like an aituber tag token — a single
/// short word of `[A-Za-z0-9_-]`? Bracketed text that is not
/// tag-shaped (spaces, punctuation, overlong) is ordinary text
/// and passes through literally.
fn aituber_tag_shaped(content: &str) -> bool {
    !content.is_empty()
        && content.chars().count() <= 32
        && content
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Parse aituber-dialect text. A tag-shaped bracketed token
/// outside the closed set refuses `UnknownTag`; bracketed text
/// that is not tag-shaped is literal.
pub fn parse_aituber(text: &str) -> Result<ParsedText, CrosswalkError> {
    let chars: Vec<char> = text.chars().collect();
    let mut clean: Vec<char> = Vec::new();
    let mut markers = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '[' {
            // Find the closing bracket within a bounded window.
            let close =
                (i + 1..=(i + 40).min(chars.len().saturating_sub(1))).find(|&j| chars[j] == ']');
            if let Some(j) = close {
                let content: String = chars[i + 1..j].iter().collect();
                if aituber_tag_shaped(&content) {
                    let Some(tag) = AituberTag::from_name(&content) else {
                        return Err(CrosswalkError::UnknownTag(content));
                    };
                    markers.push(Marker {
                        offset: clean.len(),
                        tag: MarkerTag::Aituber(tag),
                    });
                    i = j + 1;
                    continue;
                }
            }
        }
        clean.push(chars[i]);
        i += 1;
    }
    Ok(ParsedText {
        clean: clean.into_iter().collect(),
        markers,
    })
}

/// Parse `[EMOTION:…]`-dialect text. Only `[EMOTION:` tokens
/// are tags in this dialect; any other bracketed text is
/// literal. A value outside the closed set (including empty)
/// refuses `UnknownTag`.
pub fn parse_emotion(text: &str) -> Result<ParsedText, CrosswalkError> {
    let chars: Vec<char> = text.chars().collect();
    let prefix: Vec<char> = "[EMOTION:".chars().collect();
    let mut clean: Vec<char> = Vec::new();
    let mut markers = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '[' && chars[i..].starts_with(&prefix) {
            let start = i + prefix.len();
            let close = (start..=(start + 16).min(chars.len().saturating_sub(1)))
                .find(|&j| chars[j] == ']');
            if let Some(j) = close {
                let content: String = chars[start..j].iter().collect();
                let Some(tag) = emotion_by_emoji(&content) else {
                    return Err(CrosswalkError::UnknownTag(content));
                };
                markers.push(Marker {
                    offset: clean.len(),
                    tag: MarkerTag::Emotion(tag.emoji),
                });
                i = j + 1;
                continue;
            }
        }
        clean.push(chars[i]);
        i += 1;
    }
    Ok(ParsedText {
        clean: clean.into_iter().collect(),
        markers,
    })
}

/// Render clean text with markers re-inserted at their offsets
/// in the target dialect. Neutral markers render as nothing in
/// the EMOTION dialect (the protocol neutral state is the
/// absence of a tag); every marker renders in the aituber
/// dialect.
fn render(clean: &str, markers: &[Marker], target: Dialect) -> String {
    let chars: Vec<char> = clean.chars().collect();
    let mut out = String::new();
    for pos in 0..=chars.len() {
        for marker in markers.iter().filter(|m| m.offset == pos) {
            match (target, &marker.tag) {
                (Dialect::Aituber, MarkerTag::Aituber(tag)) => {
                    out.push_str(&format!("[{}]", tag.name()));
                }
                (Dialect::Aituber, MarkerTag::Emotion(emoji)) => {
                    // Callers translate markers before rendering;
                    // an untranslated EMOTION marker here is a
                    // programming error — render it in its own
                    // dialect rather than dropping it silently.
                    out.push_str(&format!("[EMOTION:{emoji}]"));
                }
                (Dialect::Emotion, MarkerTag::Emotion(emoji)) => {
                    out.push_str(&format!("[EMOTION:{emoji}]"));
                }
                (Dialect::Emotion, MarkerTag::Aituber(AituberTag::Neutral)) => {}
                (Dialect::Emotion, MarkerTag::Aituber(tag)) => {
                    if let EmotionSide::Tag(emotion) = aituber_to_emotion(*tag) {
                        out.push_str(&format!("[EMOTION:{}]", emotion.emoji));
                    }
                }
            }
        }
        if pos < chars.len() {
            out.push(chars[pos]);
        }
    }
    out
}

/// A marker after translation: both dialect faces, plus the
/// (expression, motion_group) the target side selects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedMarker {
    pub offset: usize,
    pub aituber: Option<AituberTag>,
    /// The paired EMOTION emoji; `None` is the protocol neutral
    /// state (aituber `neutral`).
    pub emotion: Option<&'static str>,
    pub expression: &'static str,
    pub motion_group: &'static str,
}

/// A whole text translated between dialects: the clean text
/// (identical in both), the markers with both faces, and the
/// text re-rendered in the target dialect. Offsets are
/// preserved exactly — translation never touches clean text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedText {
    pub clean: String,
    pub markers: Vec<TranslatedMarker>,
    pub text: String,
}

/// Translate text from one dialect to the other. Unknown tags
/// refuse `UnknownTag` at parse; unpaired EMOTION tags refuse
/// `NoCounterpart` on the EMOTION → aituber leg.
pub fn translate(text: &str, from: Dialect) -> Result<TranslatedText, CrosswalkError> {
    match from {
        Dialect::Aituber => {
            let parsed = parse_aituber(text)?;
            let mut markers = Vec::new();
            for marker in &parsed.markers {
                let MarkerTag::Aituber(tag) = marker.tag else {
                    unreachable!("aituber parse yields aituber markers");
                };
                let (emotion, expression, motion_group) = match aituber_to_emotion(tag) {
                    EmotionSide::NeutralState => (None, "neutral", "Talking"),
                    EmotionSide::Tag(e) => (Some(e.emoji), e.expression, e.motion_group),
                };
                markers.push(TranslatedMarker {
                    offset: marker.offset,
                    aituber: Some(tag),
                    emotion,
                    expression,
                    motion_group,
                });
            }
            let rendered = render(&parsed.clean, &parsed.markers, Dialect::Emotion);
            Ok(TranslatedText {
                clean: parsed.clean,
                markers,
                text: rendered,
            })
        }
        Dialect::Emotion => {
            let parsed = parse_emotion(text)?;
            let mut markers = Vec::new();
            let mut aituber_markers = Vec::new();
            for marker in &parsed.markers {
                let MarkerTag::Emotion(emoji) = marker.tag else {
                    unreachable!("emotion parse yields emotion markers");
                };
                let aituber = emotion_to_aituber(emoji)?;
                let emotion = emotion_by_emoji(emoji).expect("parsed tag is in the set");
                markers.push(TranslatedMarker {
                    offset: marker.offset,
                    aituber: Some(aituber),
                    emotion: Some(emoji),
                    expression: emotion.expression,
                    motion_group: emotion.motion_group,
                });
                aituber_markers.push(Marker {
                    offset: marker.offset,
                    tag: MarkerTag::Aituber(aituber),
                });
            }
            let rendered = render(&parsed.clean, &aituber_markers, Dialect::Aituber);
            Ok(TranslatedText {
                clean: parsed.clean,
                markers,
                text: rendered,
            })
        }
    }
}

// ---------------------------------------------------------------------
// Tool adapters (group 29): pure, no store state, no gate.
// ---------------------------------------------------------------------

fn domain(code: impl Into<String>, message: impl Into<String>) -> ToolFailure {
    ToolFailure::domain(code, message)
}

fn obj(args: &Value) -> R<Map<String, Value>> {
    args.as_object()
        .cloned()
        .ok_or_else(|| ToolFailure::params("arguments must be a JSON object"))
}

/// Read the `slides` argument into a deck. Shape failures are
/// params errors; content refusals (empty deck / empty slide)
/// happen at load, by name.
fn read_deck(args: &Value) -> R<Vec<Slide>> {
    let map = obj(args)?;
    let Some(raw) = map.get("slides") else {
        return Err(ToolFailure::params("missing field 'slides'"));
    };
    let Some(list) = raw.as_array() else {
        return Err(ToolFailure::params("field 'slides' must be an array"));
    };
    let mut slides = Vec::with_capacity(list.len());
    for (index, item) in list.iter().enumerate() {
        let Some(fields) = item.as_object() else {
            return Err(ToolFailure::params(format!(
                "slide {index} must be an object"
            )));
        };
        for key in fields.keys() {
            if !["title", "body", "notes"].contains(&key.as_str()) {
                return Err(domain(
                    "slide_deck_invalid",
                    format!("slide {index}: unknown field '{key}'"),
                ));
            }
        }
        let field = |key: &str| -> R<String> {
            match fields.get(key) {
                None => Ok(String::new()),
                Some(Value::String(s)) => Ok(s.clone()),
                Some(_) => Err(ToolFailure::params(format!(
                    "slide {index}: field '{key}' must be a string"
                ))),
            }
        };
        slides.push(Slide {
            title: field("title")?,
            body: field("body")?,
            notes: field("notes")?,
        });
    }
    Ok(slides)
}

fn load_deck(args: &Value) -> R<SlideMode> {
    let slides = read_deck(args)?;
    SlideMode::load(slides, DEFAULT_QUEUE_CAPACITY).map_err(|e| domain(e.code(), e.message()))
}

/// Validate a slide deck (group 29): load it under the slide
/// mode's named refusals and report each slide's narration
/// line, without presenting it. Pure; writes nothing.
pub fn slide_deck_validate(args: &Value) -> R<Value> {
    let slides = read_deck(args)?;
    let mode = SlideMode::load(slides.clone(), DEFAULT_QUEUE_CAPACITY)
        .map_err(|e| domain(e.code(), e.message()))?;
    let narrations: Vec<Value> = slides
        .iter()
        .map(|s| json!(SlideMode::narration(s)))
        .collect();
    Ok(json!({
        "valid": true,
        "slides": mode.slide_count(),
        "narrations": narrations,
    }))
}

/// Run a slide deck end to end (group 29): load it, then
/// traverse strictly in order — each slide's narration is
/// enqueued at Normal on the bounded speak queue and popped in
/// order — finishing with the mode's completion event. Returns
/// the utterances in exact slide order. Pure; writes nothing.
pub fn slide_deck_run(args: &Value) -> R<Value> {
    let mut mode = load_deck(args)?;
    let mut utterances = Vec::new();
    loop {
        while let Some(u) = mode.pop_utterance() {
            utterances.push(json!({
                "text": u.text,
                "priority": u.priority.as_str(),
                "emotion": u.emotion.map(|t| t.name()),
            }));
        }
        if mode.is_finished() {
            break;
        }
        mode.advance();
    }
    let events: Vec<Value> = mode
        .take_events()
        .iter()
        .map(|e| match e {
            ModeEvent::Completed => json!("completed"),
        })
        .collect();
    Ok(json!({
        "format": "slide-run/1",
        "slides": mode.slide_count(),
        "utterances": utterances,
        "events": events,
        "finished": mode.is_finished(),
        "dropped": mode.queue_dropped(),
    }))
}

/// Translate spoken text between the aituber emotion-tag
/// dialect and item 5's `[EMOTION:…]` dialect (group 29):
/// returns the clean text, the markers at clean-text character
/// offsets with both dialect faces, and the text re-rendered
/// in the target dialect. Unknown tags refuse unknown_tag;
/// unpaired EMOTION tags refuse no_counterpart. Pure; writes
/// nothing.
pub fn emotion_translate(args: &Value) -> R<Value> {
    let map = obj(args)?;
    let Some(text) = map.get("text").and_then(Value::as_str) else {
        return Err(ToolFailure::params("missing or non-string field 'text'"));
    };
    let from = match map.get("from").and_then(Value::as_str) {
        Some("aituber") => Dialect::Aituber,
        Some("emotion") => Dialect::Emotion,
        _ => {
            return Err(ToolFailure::params(
                "field 'from' must be \"aituber\" or \"emotion\"",
            ));
        }
    };
    let out = translate(text, from).map_err(|e| domain(e.code(), e.message()))?;
    let markers: Vec<Value> = out
        .markers
        .iter()
        .map(|m| {
            json!({
                "offset": m.offset,
                "aituber": m.aituber.map(|t| t.name()),
                "emotion": m.emotion,
                "expression": m.expression,
                "motion_group": m.motion_group,
            })
        })
        .collect();
    Ok(json!({
        "from": match from {
            Dialect::Aituber => "aituber",
            Dialect::Emotion => "emotion",
        },
        "clean_text": out.clean,
        "markers": markers,
        "translated_text": out.text,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slide(title: &str, body: &str, notes: &str) -> Slide {
        Slide {
            title: title.to_string(),
            body: body.to_string(),
            notes: notes.to_string(),
        }
    }

    fn utt(text: &str, priority: Priority) -> Utterance {
        Utterance {
            text: text.to_string(),
            emotion: None,
            priority,
        }
    }

    // --- validation half -------------------------------------

    #[test]
    fn queue_pops_highest_priority_fifo_within() {
        let mut q = SpeakQueue::new(8);
        q.push(utt("low-1", Priority::Low));
        q.push(utt("normal-1", Priority::Normal));
        q.push(utt("high-1", Priority::High));
        q.push(utt("normal-2", Priority::Normal));
        q.push(utt("high-2", Priority::High));
        let order: Vec<String> = std::iter::from_fn(|| q.pop()).map(|u| u.text).collect();
        assert_eq!(order, ["high-1", "high-2", "normal-1", "normal-2", "low-1"]);
        assert_eq!(q.dropped(), 0);
    }

    #[test]
    fn deck_traverses_in_order_and_completes() {
        let mut mode = SlideMode::load(
            vec![
                slide("Intro", "Welcome body", ""),
                slide("Middle", "Middle body", "Say the notes instead"),
                slide("", "Body only", ""),
            ],
            8,
        )
        .unwrap();
        let mut spoken = Vec::new();
        loop {
            while let Some(u) = mode.pop_utterance() {
                assert_eq!(u.priority, Priority::Normal);
                spoken.push(u.text);
            }
            if mode.is_finished() {
                break;
            }
            mode.advance();
        }
        assert_eq!(
            spoken,
            ["Intro\nWelcome body", "Say the notes instead", "Body only"]
        );
        assert_eq!(mode.take_events(), [ModeEvent::Completed]);
        assert!(mode.current().is_none());
    }

    #[test]
    fn crosswalk_tag_round_trips_are_identity() {
        for tag in AituberTag::ALL {
            match aituber_to_emotion(tag) {
                EmotionSide::NeutralState => {
                    assert_eq!(tag, AituberTag::Neutral);
                }
                EmotionSide::Tag(e) => {
                    assert_eq!(emotion_to_aituber(e.emoji).unwrap(), tag);
                }
            }
        }
        for emoji in ["😊", "😢", "😤", "😲", "😎"] {
            let tag = emotion_to_aituber(emoji).unwrap();
            match aituber_to_emotion(tag) {
                EmotionSide::Tag(e) => assert_eq!(e.emoji, emoji),
                EmotionSide::NeutralState => panic!("paired emoji mapped to neutral"),
            }
        }
    }

    #[test]
    fn aituber_text_parses_to_clean_text_and_offsets() {
        let parsed =
            parse_aituber("[neutral]Good morning![happy]Thank you for your hard work today!")
                .unwrap();
        assert_eq!(
            parsed.clean,
            "Good morning!Thank you for your hard work today!"
        );
        assert_eq!(parsed.markers.len(), 2);
        assert_eq!(parsed.markers[0].offset, 0);
        assert_eq!(
            parsed.markers[0].tag,
            MarkerTag::Aituber(AituberTag::Neutral)
        );
        assert_eq!(parsed.markers[1].offset, 13);
        assert_eq!(parsed.markers[1].tag, MarkerTag::Aituber(AituberTag::Happy));
    }

    #[test]
    fn text_translation_preserves_offsets_both_directions() {
        let out = translate("[happy]Hello [sad]world", Dialect::Aituber).unwrap();
        assert_eq!(out.clean, "Hello world");
        assert_eq!(out.text, "[EMOTION:😊]Hello [EMOTION:😢]world");
        assert_eq!(out.markers[0].offset, 0);
        assert_eq!(out.markers[1].offset, 6);
        let back = translate(&out.text, Dialect::Emotion).unwrap();
        assert_eq!(back.clean, "Hello world");
        assert_eq!(back.text, "[happy]Hello [sad]world");
        assert_eq!(back.markers[1].aituber, Some(AituberTag::Sad));
    }

    #[test]
    fn neutral_is_a_state_not_an_emoji() {
        let out = translate("[neutral]Calm now", Dialect::Aituber).unwrap();
        assert_eq!(out.text, "Calm now");
        assert_eq!(out.markers.len(), 1);
        assert_eq!(out.markers[0].emotion, None);
        assert_eq!(out.markers[0].expression, "neutral");
        assert_eq!(out.markers[0].motion_group, "Talking");
    }

    // --- adversarial half ------------------------------------

    #[test]
    fn malformed_decks_refused_by_name() {
        assert_eq!(SlideMode::load(vec![], 8).err(), Some(DeckError::EmptyDeck));
        assert_eq!(
            SlideMode::load(vec![slide("Ok", "", ""), slide("", "", "")], 8).err(),
            Some(DeckError::EmptySlide { index: 1 })
        );
        // Whitespace-only is empty.
        assert_eq!(
            SlideMode::load(vec![slide("  ", "\n", " ")], 8).err(),
            Some(DeckError::EmptySlide { index: 0 })
        );
    }

    #[test]
    fn queue_overflow_drops_oldest_lowest_and_counts() {
        let mut q = SpeakQueue::new(2);
        q.push(utt("low-old", Priority::Low));
        q.push(utt("normal", Priority::Normal));
        q.push(utt("high", Priority::High));
        assert_eq!(q.dropped(), 1);
        assert_eq!(q.len(), 2);
        assert_eq!(q.pop().unwrap().text, "high");
        assert_eq!(q.pop().unwrap().text, "normal");
        // An incoming Low at a full queue of higher priorities
        // is itself the drop.
        let mut q = SpeakQueue::new(1);
        q.push(utt("high", Priority::High));
        q.push(utt("low", Priority::Low));
        assert_eq!(q.dropped(), 1);
        assert_eq!(q.pop().unwrap().text, "high");
        assert!(q.pop().is_none());
    }

    #[test]
    fn advance_past_finish_is_a_no_op_not_a_second_completion() {
        let mut mode = SlideMode::load(vec![slide("Only", "", "")], 4).unwrap();
        assert!(mode.pop_utterance().is_some());
        assert!(mode.advance());
        assert!(mode.is_finished());
        assert!(!mode.advance());
        assert!(!mode.advance());
        assert_eq!(mode.take_events(), [ModeEvent::Completed]);
        assert!(mode.take_events().is_empty());
    }

    #[test]
    fn unpaired_emotion_tags_refuse_no_counterpart() {
        for emoji in [
            "🤩", "😏", "💪", "😳", "🤔", "👀", "😅", "🙄", "💕", "😂", "🔥", "✨",
        ] {
            assert_eq!(
                emotion_to_aituber(emoji),
                Err(CrosswalkError::NoCounterpart(emoji.to_string())),
                "{emoji}"
            );
        }
        let err = translate("Wow [EMOTION:🤩] amazing", Dialect::Emotion).unwrap_err();
        assert_eq!(err, CrosswalkError::NoCounterpart("🤩".to_string()));
    }

    #[test]
    fn unknown_tags_refuse_by_name_in_both_dialects() {
        assert_eq!(
            parse_aituber("[bored]Hello").unwrap_err(),
            CrosswalkError::UnknownTag("bored".to_string())
        );
        assert_eq!(
            parse_emotion("[EMOTION:🫠]Hello").unwrap_err(),
            CrosswalkError::UnknownTag("🫠".to_string())
        );
        assert_eq!(
            parse_emotion("[EMOTION:]Hello").unwrap_err(),
            CrosswalkError::UnknownTag(String::new())
        );
        assert_eq!(
            emotion_to_aituber("bogus"),
            Err(CrosswalkError::UnknownTag("bogus".to_string()))
        );
    }

    #[test]
    fn non_tag_brackets_and_unterminated_tags_are_literal() {
        let parsed = parse_aituber("See [the appendix] and [happy").unwrap();
        assert_eq!(parsed.clean, "See [the appendix] and [happy");
        assert!(parsed.markers.is_empty());
        let parsed = parse_emotion("Use [EMOTION:😊 without closing").unwrap();
        assert_eq!(parsed.clean, "Use [EMOTION:😊 without closing");
        assert!(parsed.markers.is_empty());
    }

    #[test]
    fn adjacent_tags_and_tag_at_end_keep_offsets() {
        let out = translate("[happy][sad]Both ends[relaxed]", Dialect::Aituber).unwrap();
        assert_eq!(out.clean, "Both ends");
        assert_eq!(out.markers.len(), 3);
        assert_eq!(out.markers[0].offset, 0);
        assert_eq!(out.markers[1].offset, 0);
        assert_eq!(out.markers[2].offset, 9);
        assert_eq!(out.text, "[EMOTION:😊][EMOTION:😢]Both ends[EMOTION:😎]");
    }
}
