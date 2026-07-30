//! Attribution transport: carrying recorded claims across a byte diff, or
//! refusing to.
//!
//! A recorded attribution claim names a line range. When the content under that
//! range changes, the claim has to move with it or stop being a claim. Transport
//! is that move, and it is the same computation blame already performs: replay
//! the line ancestry the diff proves, and say nothing where the diff proves
//! nothing. Blame answers "which transition wrote this line"; transport answers
//! "where did this range go", and both are reads of the identical `Keep`,
//! `Insert`, `Delete` script, so the two share this one line-ancestry map.
//!
//! The bias is refusal over inference. A range every line of which survives as
//! one contiguous run transports to that run: an insertion or deletion above it
//! shifts it by the delta, and an untouched file leaves it exactly where it was.
//! Anything else — a line that did not survive, a run broken apart by content
//! inserted inside it, a region rewritten, a move that reads as a delete plus an
//! add — does not transport. The refusal carries the observed bound next to the
//! claim, so a reader never has to count lines by hand to find out what the
//! content actually says now.
//!
//! Two consumers share this: `add`, which transports a committed map onto staged
//! bytes and a pending prompt body, and the working-tree document, which
//! transports the same map onto the pending prompt body so a view can serve a
//! section's files without re-associating them by range arithmetic.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::attribution::{Attribution, Entry};
use crate::textdiff::{diff_lines, lines, Edit};

/// The line ancestry one diff proves, as a lookup from old line to new line.
///
/// `moved[i]` is where old line `i` (0-based) landed, or `None` when the diff
/// deleted it. `new_len` is the line count of the new content, which is the
/// observed bound a refusal reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMap {
    moved: Vec<Option<usize>>,
    new_len: usize,
}

impl LineMap {
    /// The number of lines the new content has: the bound every claim against it
    /// is checked in.
    pub fn new_line_count(&self) -> u32 {
        self.new_len as u32
    }

    /// The number of lines the old content had.
    pub fn old_line_count(&self) -> u32 {
        self.moved.len() as u32
    }

    /// Where a 1-based old line landed, 1-based, or `None` when it did not
    /// survive.
    pub fn moved_line(&self, old_line: u32) -> Option<u32> {
        let index = (old_line as usize).checked_sub(1)?;
        self.moved.get(index).copied().flatten().map(|new| new as u32 + 1)
    }

    /// The last surviving line at or before `old_line`, expressed in the new
    /// content: the proven anchor a refusal can be located at without inventing
    /// an extent for the claim. `None` when nothing at or before it survived.
    pub fn anchor_before(&self, old_line: u32) -> Option<u32> {
        let mut cursor = old_line.min(self.old_line_count());
        while cursor >= 1 {
            if let Some(new) = self.moved_line(cursor) {
                return Some(new);
            }
            cursor -= 1;
        }
        None
    }
}

/// Build the line ancestry between two texts.
pub fn line_map(old: &str, new: &str) -> LineMap {
    let old_lines = lines(old);
    let new_lines = lines(new);
    let mut moved: Vec<Option<usize>> = vec![None; old_lines.len()];
    for edit in diff_lines(&old_lines, &new_lines) {
        if let Edit::Keep(old_index, new_index) = edit {
            moved[old_index] = Some(new_index);
        }
    }
    LineMap {
        moved,
        new_len: new_lines.len(),
    }
}

/// A 1-based inclusive line range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: u32,
    pub end: u32,
}

impl Range {
    pub fn new(start: u32, end: u32) -> Range {
        Range { start, end }
    }
}

/// Why a range refused to transport, in the words the refusal is served in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The range names lines the old content never had, so there was nothing to
    /// carry: a claim already wrong before the diff.
    OutsideOldContent,
    /// At least one line of the range did not survive the diff. A rewritten
    /// region and a move that reads as a delete plus an add both land here, and
    /// the transport declines to tell them apart rather than guessing which.
    RegionRewritten,
    /// Every line survived, but not as one run: content entered the middle of
    /// the range, so the range's extent in the new content is an inference and
    /// not a fact the diff proves.
    RangeSplit,
}

impl Refusal {
    /// The wire word a payload carries.
    pub fn as_str(&self) -> &'static str {
        match self {
            Refusal::OutsideOldContent => "outside-recorded-content",
            Refusal::RegionRewritten => "region-rewritten",
            Refusal::RangeSplit => "range-split",
        }
    }

    /// One sentence saying what the transport could not prove.
    pub fn detail(&self) -> &'static str {
        match self {
            Refusal::OutsideOldContent => {
                "the recorded range names lines the recorded content does not have"
            }
            Refusal::RegionRewritten => {
                "the recorded range covers lines the diff shows were rewritten or removed, so where it moved to is not proven"
            }
            Refusal::RangeSplit => {
                "every recorded line survived but content entered the middle of the range, so its new extent would be a guess"
            }
        }
    }
}

/// What transport made of one range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Transported {
    /// The diff proves the range is now exactly this range.
    Proven(Range),
    /// The diff proves nothing about where the range went. `surviving` is the
    /// largest proven run inside the range, when there is one, and `anchor` is
    /// the last surviving line at or before the range's start: both are
    /// observations about the new content, never a repositioned claim.
    Unproven {
        refusal: Refusal,
        surviving: Option<Range>,
        anchor: Option<u32>,
    },
}

impl Transported {
    /// The proven range, or `None`.
    pub fn proven(&self) -> Option<Range> {
        match self {
            Transported::Proven(range) => Some(*range),
            Transported::Unproven { .. } => None,
        }
    }
}

/// Carry one range across a diff, or refuse.
pub fn transport_range(map: &LineMap, range: Range) -> Transported {
    if range.start == 0 || range.start > range.end || range.end > map.old_line_count() {
        return Transported::Unproven {
            refusal: Refusal::OutsideOldContent,
            surviving: None,
            anchor: map.anchor_before(range.start),
        };
    }
    let mut moved: Vec<Option<u32>> = Vec::new();
    for line in range.start..=range.end {
        moved.push(map.moved_line(line));
    }
    if moved.iter().any(Option::is_none) {
        return Transported::Unproven {
            refusal: Refusal::RegionRewritten,
            surviving: longest_run(&moved),
            anchor: map.anchor_before(range.start),
        };
    }
    let first = moved[0].expect("every line survived");
    let contiguous = moved
        .iter()
        .enumerate()
        .all(|(offset, line)| *line == Some(first + offset as u32));
    if !contiguous {
        return Transported::Unproven {
            refusal: Refusal::RangeSplit,
            surviving: longest_run(&moved),
            anchor: map.anchor_before(range.start),
        };
    }
    Transported::Proven(Range::new(
        first,
        first + (range.end - range.start),
    ))
}

/// The longest contiguous surviving run inside a partially surviving range,
/// expressed in the new content. This is an observation offered beside a
/// refusal, not a transported claim.
fn longest_run(moved: &[Option<u32>]) -> Option<Range> {
    let mut best: Option<Range> = None;
    let mut current: Option<Range> = None;
    for entry in moved {
        match (entry, current) {
            (Some(line), Some(run)) if *line == run.end + 1 => {
                current = Some(Range::new(run.start, *line));
            }
            (Some(line), _) => current = Some(Range::new(*line, *line)),
            (None, _) => current = None,
        }
        if let Some(run) = current {
            let longer = best
                .map(|seen| run.end - run.start > seen.end - seen.start)
                .unwrap_or(true);
            if longer {
                best = Some(run);
            }
        }
    }
    best
}

// ------------------------------------------------ transporting a whole record

/// The four texts a record is transported between: the prompt body as recorded
/// and as it stands pending, and the module's output as committed and as staged.
///
/// Both sides are content the caller already has in hand, so the transport is a
/// pure function of them and takes no filesystem or store of its own.
#[derive(Debug, Clone)]
pub struct TransportInputs<'a> {
    pub committed_body: &'a str,
    pub pending_body: &'a str,
    pub committed_files: &'a BTreeMap<String, String>,
    pub staged_files: &'a BTreeMap<String, String>,
}

/// One claim the transport declined, beside the bound it was checked against.
///
/// The bound is the point: a claim rejected without one costs the reader a
/// manual line count, and the whole reason attribution is machine-checked is so
/// nobody counts lines by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimRefusal {
    /// The claim's position in the recorded entry list, which is the order the
    /// refusal listing and any affirmation both use.
    pub index: usize,
    pub prompt_lines: Range,
    pub file: Option<String>,
    pub code_lines: Option<Range>,
    /// Which end of the reference could not be carried.
    pub side: &'static str,
    pub reason: &'static str,
    pub detail: String,
    /// The line count of the content the claim was checked against.
    pub observed_line_count: u32,
    /// The largest run of the claim that provably survived, when any did.
    pub observed_surviving: Option<Range>,
    /// The path the bound was observed in, for a code-side refusal.
    pub observed_path: Option<String>,
}

impl ClaimRefusal {
    /// The canonical JSON one listed claim is served as.
    pub fn as_json(&self) -> Value {
        json!({
            "detail": self.detail,
            "file": self.file.clone().map_or(Value::Null, Value::String),
            "lines": self
                .code_lines
                .map_or(Value::Null, |range| json!([range.start, range.end])),
            "observedBound": {
                "lineCount": self.observed_line_count,
                "path": self.observed_path.clone().map_or(Value::Null, Value::String),
                "survivingRange": self
                    .observed_surviving
                    .map_or(Value::Null, |range| json!([range.start, range.end])),
            },
            "promptLines": [self.prompt_lines.start, self.prompt_lines.end],
            "reason": self.reason,
            "side": self.side,
        })
    }
}

/// What transporting a whole record produced: the record carried forward as far
/// as the diffs prove, and the claims that refused.
///
/// The carried record is complete exactly when `refusals` is empty. When it is
/// not, the refused entries are still present in `record` at their recorded
/// ranges, so an affirmation can be layered onto them positionally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportOutcome {
    pub record: Attribution,
    pub refusals: Vec<ClaimRefusal>,
}

impl TransportOutcome {
    /// True when every claim was carried and no affirmation is needed.
    pub fn complete(&self) -> bool {
        self.refusals.is_empty()
    }
}

/// Transport every claim a recorded attribution makes onto the staged bytes and
/// the pending prompt body.
///
/// Each claim is carried through two diffs, the prompt's and its file's, and both
/// have to prove their side. A claim whose file is absent from either tree cannot
/// be proven at all and refuses with the same honesty as a rewritten region.
pub fn transport_attribution(record: &Attribution, inputs: &TransportInputs) -> TransportOutcome {
    let prompt_map = line_map(inputs.committed_body, inputs.pending_body);
    let mut carried = record.clone();
    let mut refusals: Vec<ClaimRefusal> = Vec::new();

    for (index, entry) in record.entries.iter().enumerate() {
        // A whole endpoint transports by construction: it names no lines, so no
        // diff can move it. The whole body is still the whole body and the whole
        // file is still the whole file, whatever the bytes between them did.
        let prompt_range = Range::new(entry.prompt_start, entry.prompt_end);
        let prompt_proven = if entry.whole_prompt {
            prompt_range
        } else {
            let prompt = transport_range(&prompt_map, prompt_range);
            match prompt.proven() {
                Some(proven) => proven,
                None => {
                    refusals.push(prompt_refusal(
                        index,
                        entry,
                        prompt_range,
                        &prompt,
                        &prompt_map,
                    ));
                    continue;
                }
            }
        };

        let Some(file) = entry.file.clone() else {
            // A law owns no file, so its prompt range is the whole claim.
            carried.entries[index].prompt_start = prompt_proven.start;
            carried.entries[index].prompt_end = prompt_proven.end;
            continue;
        };

        // A whole-file claim needs the file to still be there and nothing more.
        if entry.whole_file {
            if inputs.staged_files.contains_key(&file) {
                carried.entries[index].prompt_start = prompt_proven.start;
                carried.entries[index].prompt_end = prompt_proven.end;
                continue;
            }
            refusals.push(ClaimRefusal {
                index,
                prompt_lines: prompt_range,
                file: Some(file.clone()),
                code_lines: None,
                side: "code",
                reason: "file-absent",
                detail: format!(
                    "the claim names the whole of {file:?}, which the staged bytes do not contain"
                ),
                observed_line_count: 0,
                observed_surviving: None,
                observed_path: Some(file),
            });
            continue;
        }

        let code_range = Range::new(entry.line_start, entry.line_end);
        let (Some(before), Some(after)) = (
            inputs.committed_files.get(&file),
            inputs.staged_files.get(&file),
        ) else {
            refusals.push(ClaimRefusal {
                index,
                prompt_lines: prompt_range,
                file: Some(file.clone()),
                code_lines: Some(code_range),
                side: "code",
                reason: "file-absent",
                detail: format!(
                    "the claim names {file:?}, which is not present in both the committed output and the staged bytes, so nothing proves where its lines went"
                ),
                observed_line_count: inputs
                    .staged_files
                    .get(&file)
                    .map(|text| lines(text).len() as u32)
                    .unwrap_or(0),
                observed_surviving: None,
                observed_path: Some(file),
            });
            continue;
        };
        let code_map = line_map(before, after);
        let code = transport_range(&code_map, code_range);
        let Some(code_proven) = code.proven() else {
            refusals.push(code_refusal(
                index, entry, prompt_range, code_range, &code, &code_map, &file,
            ));
            continue;
        };

        carried.entries[index].prompt_start = prompt_proven.start;
        carried.entries[index].prompt_end = prompt_proven.end;
        carried.entries[index].line_start = code_proven.start;
        carried.entries[index].line_end = code_proven.end;
    }

    TransportOutcome {
        record: carried,
        refusals,
    }
}

fn prompt_refusal(
    index: usize,
    entry: &Entry,
    prompt_range: Range,
    outcome: &Transported,
    map: &LineMap,
) -> ClaimRefusal {
    let (refusal, surviving) = unproven_parts(outcome);
    ClaimRefusal {
        index,
        prompt_lines: prompt_range,
        file: entry.file.clone(),
        code_lines: entry
            .file
            .as_ref()
            .map(|_| Range::new(entry.line_start, entry.line_end)),
        side: "prompt",
        reason: refusal.as_str(),
        detail: refusal.detail().to_string(),
        observed_line_count: map.new_line_count(),
        observed_surviving: surviving,
        observed_path: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn code_refusal(
    index: usize,
    entry: &Entry,
    prompt_range: Range,
    code_range: Range,
    outcome: &Transported,
    map: &LineMap,
    file: &str,
) -> ClaimRefusal {
    let (refusal, surviving) = unproven_parts(outcome);
    ClaimRefusal {
        index,
        prompt_lines: prompt_range,
        file: entry.file.clone(),
        code_lines: Some(code_range),
        side: "code",
        reason: refusal.as_str(),
        detail: refusal.detail().to_string(),
        observed_line_count: map.new_line_count(),
        observed_surviving: surviving,
        observed_path: Some(file.to_string()),
    }
}

fn unproven_parts(outcome: &Transported) -> (Refusal, Option<Range>) {
    match outcome {
        Transported::Unproven {
            refusal, surviving, ..
        } => (*refusal, *surviving),
        Transported::Proven(_) => (Refusal::RegionRewritten, None),
    }
}

/// The structured facts an incomplete transport refuses with: every listed claim
/// beside its observed bound, and the flag that affirms them.
pub fn refusal_payload(module: &str, refusals: &[ClaimRefusal]) -> Value {
    json!({
        "affirmationFlag": "--attribution",
        "listedClaims": refusals.iter().map(ClaimRefusal::as_json).collect::<Vec<Value>>(),
        "module": module,
    })
}

/// The one sentence an incomplete transport says beside its listing.
pub fn refusal_detail(module: &str, refusals: &[ClaimRefusal]) -> String {
    format!(
        "{} recorded attribution claim(s) of module {module:?} could not be transported through the diff, so each is listed with the bound it was checked against; affirm exactly those with --attribution",
        refusals.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untouched_text_transports_every_range_verbatim() {
        let text = "a\nb\nc\nd\n";
        let map = line_map(text, text);
        assert_eq!(
            transport_range(&map, Range::new(2, 3)),
            Transported::Proven(Range::new(2, 3))
        );
    }

    #[test]
    fn an_insertion_above_a_range_shifts_it_by_the_delta() {
        let map = line_map("a\nb\nc\n", "x\ny\na\nb\nc\n");
        assert_eq!(
            transport_range(&map, Range::new(2, 3)),
            Transported::Proven(Range::new(4, 5))
        );
    }

    #[test]
    fn a_deletion_above_a_range_shifts_it_back() {
        let map = line_map("a\nb\nc\nd\n", "c\nd\n");
        assert_eq!(
            transport_range(&map, Range::new(3, 4)),
            Transported::Proven(Range::new(1, 2))
        );
    }

    #[test]
    fn a_rewritten_range_refuses_and_reports_what_survived() {
        let map = line_map("a\nb\nc\nd\n", "a\nB\nC\nd\n");
        match transport_range(&map, Range::new(2, 3)) {
            Transported::Unproven {
                refusal,
                surviving,
                anchor,
            } => {
                assert_eq!(refusal, Refusal::RegionRewritten);
                assert_eq!(surviving, None);
                assert_eq!(anchor, Some(1));
            }
            other => panic!("a rewritten range must not transport: {other:?}"),
        }
    }

    #[test]
    fn content_inserted_inside_a_range_refuses_rather_than_widening_it() {
        let map = line_map("a\nb\nc\n", "a\nb\nNEW\nc\n");
        match transport_range(&map, Range::new(1, 3)) {
            Transported::Unproven { refusal, .. } => assert_eq!(refusal, Refusal::RangeSplit),
            other => panic!("a split range must not transport: {other:?}"),
        }
    }

    #[test]
    fn a_range_past_the_end_of_the_recorded_content_refuses() {
        let map = line_map("a\nb\n", "a\nb\n");
        match transport_range(&map, Range::new(2, 9)) {
            Transported::Unproven { refusal, .. } => {
                assert_eq!(refusal, Refusal::OutsideOldContent)
            }
            other => panic!("an impossible range must not transport: {other:?}"),
        }
    }

    /// A region the diff resolves as a deletion plus an addition is exactly the
    /// ambiguity the transport declines: the old lines are gone, and whether the
    /// new lines are the same claim reworded is not something a byte diff knows.
    #[test]
    fn a_region_read_as_a_delete_plus_an_add_refuses() {
        let map = line_map("keep1\nblock\nkeep2\n", "keep1\nkeep2\nreworded\n");
        match transport_range(&map, Range::new(2, 2)) {
            Transported::Unproven { refusal, .. } => assert_eq!(refusal, Refusal::RegionRewritten),
            other => panic!("a delete plus add must not transport: {other:?}"),
        }
    }

    /// A block the diff still proves surviving as one run transports, even though
    /// its neighbours moved: that is a fact the ancestry carries, not a guess.
    #[test]
    fn a_block_the_diff_proves_surviving_transports_to_where_it_survived() {
        let map = line_map("head\nx\ny\ntail\n", "head\nx\ny\n");
        assert_eq!(
            transport_range(&map, Range::new(2, 3)),
            Transported::Proven(Range::new(2, 3))
        );
    }
}
