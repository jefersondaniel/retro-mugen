//! Who reports a missing file: the host for a required request, the search
//! for its optional candidates, and the cache for a required request that
//! meets a miss nobody reported.

use super::*;

const SKIN: &str = "data/skin/fight.def";
const DATA: &str = "data/fight.def";

fn candidates() -> [String; 2] {
    [SKIN.to_string(), DATA.to_string()]
}

/// Answers the one request waiting, and returns it.
fn answer(cache: &mut FileCache, answer: FileAnswer) -> FileRequest {
    let request = cache.take_requests().remove(0);
    cache.complete(request.clone(), answer);
    request
}

#[test]
fn a_search_asks_for_its_candidates_as_optional() {
    let mut cache = FileCache::new();
    let candidates = candidates();
    cache.first_found(&candidates);
    let first = answer(&mut cache, FileAnswer::NotFound);
    assert_eq!(first.necessity, Necessity::Optional);
    cache.first_found(&candidates);
    let second = answer(&mut cache, FileAnswer::Found([1].into()));
    assert_eq!(second.necessity, Necessity::Optional);
    assert!(matches!(
        cache.first_found(&candidates),
        FirstFound::Ready { path: DATA, .. }
    ));
    assert!(
        cache.take_missing_files().is_empty(),
        "a miss then a find reports nothing"
    );
}

#[test]
fn a_search_that_finds_nothing_is_reported_once_with_every_place() {
    let mut cache = FileCache::new();
    let candidates = candidates();
    for _ in &candidates {
        cache.first_found(&candidates);
        answer(&mut cache, FileAnswer::NotFound);
    }
    assert!(matches!(cache.first_found(&candidates), FirstFound::Missing));
    assert!(cache.take_missing_files().is_empty(), "the search reports it");
    cache.report_left_out(&candidates, || "the fight screen".to_string());
    let reported = cache.take_missing_files();
    assert_eq!(
        reported,
        [MissingFile::LeftOut {
            what: "the fight screen".to_string(),
            looked_for: candidates.to_vec(),
        }]
    );
    assert_eq!(
        reported[0].to_string(),
        "the fight screen is missing, so it is left out; looked for data/skin/fight.def, data/fight.def"
    );
    cache.report_left_out(&candidates, || panic!("not described again"));
    assert!(
        cache.take_missing_files().is_empty(),
        "the same search again says nothing new"
    );
}

#[test]
fn a_required_request_reusing_a_quiet_miss_reports_it_once() {
    let mut cache = FileCache::new();
    cache.optional_file(SKIN);
    answer(&mut cache, FileAnswer::NotFound);
    assert!(matches!(cache.file(SKIN), FileLookup::Missing));
    assert_eq!(
        cache.take_missing_files(),
        [MissingFile::Required { path: SKIN.to_string() }]
    );
    assert!(matches!(cache.file(SKIN), FileLookup::Missing));
    assert!(cache.take_missing_files().is_empty(), "once");
    assert!(cache.take_requests().is_empty(), "nothing is fetched again");
}

#[test]
fn a_required_request_joining_an_optional_one_reports_its_miss() {
    let mut cache = FileCache::new();
    cache.optional_file(SKIN);
    cache.file(SKIN);
    let request = answer(&mut cache, FileAnswer::NotFound);
    assert_eq!(
        request.necessity,
        Necessity::Optional,
        "sent before the required one came"
    );
    assert_eq!(
        cache.take_missing_files().len(),
        1,
        "the host kept quiet, so the cache tells"
    );
    cache.report_left_out(&[SKIN.to_string()], || panic!("already reported"));
}

#[test]
fn a_miss_the_host_reported_is_not_reported_again() {
    let mut cache = FileCache::new();
    cache.file(SKIN);
    let request = answer(&mut cache, FileAnswer::NotFound);
    assert_eq!(request.necessity, Necessity::Required);
    cache.file(SKIN);
    cache.report_left_out(&[SKIN.to_string()], || panic!("the host reported it"));
    assert!(cache.take_missing_files().is_empty());
}

#[test]
fn a_failed_candidate_still_ends_the_search_and_is_the_hosts_to_report() {
    let mut cache = FileCache::new();
    let candidates = candidates();
    cache.first_found(&candidates);
    answer(&mut cache, FileAnswer::Failed("permission denied".to_string()));
    assert!(matches!(
        cache.first_found(&candidates),
        FirstFound::Failed { path: SKIN, .. }
    ));
    assert!(
        cache.take_requests().is_empty(),
        "the next candidate is never asked for"
    );
    cache.report_left_out(&candidates, || panic!("a failure is not a miss"));
    assert!(cache.take_missing_files().is_empty());
}

#[test]
fn ranged_reads_follow_the_same_rules() {
    const SPRITES: &str = "chars/one/one.sff";
    let mut cache = FileCache::new();
    let range = ByteRange::new(0, 512);
    cache.optional_read_range(SPRITES, range, ReadAhead::None);
    let request = answer(&mut cache, FileAnswer::NotFound);
    assert_eq!(request.necessity, Necessity::Optional);
    assert!(matches!(
        cache.optional_read_range(SPRITES, range, ReadAhead::None),
        RangeLookup::Missing
    ));
    assert!(cache.take_missing_files().is_empty());
    assert!(matches!(
        cache.read_range(SPRITES, range, ReadAhead::None),
        RangeLookup::Missing
    ));
    assert_eq!(
        cache.take_missing_files().len(),
        1,
        "a required read reuses the quiet miss"
    );
    cache.report_left_out(&[SPRITES.to_string()], || panic!("already reported"));
}

#[test]
fn a_left_out_file_is_reported_from_its_ranged_reads_too() {
    const SPRITES: &str = "chars/one/one.sff";
    let mut cache = FileCache::new();
    cache.optional_read_range(SPRITES, ByteRange::new(0, 512), ReadAhead::Growing);
    answer(&mut cache, FileAnswer::NotFound);
    cache.report_left_out(&[SPRITES.to_string()], || "the portraits' sprite file".to_string());
    assert_eq!(cache.take_missing_files().len(), 1);
}

#[test]
fn a_missing_file_read_in_parts_stays_known_after_ranges_are_forgotten() {
    const SPRITES: &str = "chars/one/one.sff";
    let mut cache = FileCache::new();
    let range = ByteRange::new(0, 512);
    cache.optional_read_range(SPRITES, range, ReadAhead::None);
    answer(&mut cache, FileAnswer::NotFound);
    cache.report_left_out(&[SPRITES.to_string()], || "the portraits' sprite file".to_string());
    assert_eq!(cache.take_missing_files().len(), 1);
    cache.forget_ranges();
    assert!(matches!(
        cache.optional_read_range(SPRITES, range, ReadAhead::None),
        RangeLookup::Missing
    ));
    assert!(cache.take_requests().is_empty(), "not asked for again");
    cache.report_left_out(&[SPRITES.to_string()], || panic!("the next session says nothing new"));
}

#[test]
fn a_file_read_in_parts_then_found_missing_holds_no_bytes() {
    const SPRITES: &str = "chars/one/one.sff";
    let mut cache = FileCache::new();
    cache.optional_read_range(SPRITES, ByteRange::new(0, 4), ReadAhead::None);
    let request = cache.take_requests().remove(0);
    cache.complete(
        request,
        FileAnswer::FoundRange(RangeBytes {
            start: 0,
            bytes: [1, 2, 3, 4].into(),
            file_length: Some(4096),
        }),
    );
    assert_eq!(cache.held_bytes(), 4);
    assert!(matches!(
        cache.optional_read_range(SPRITES, ByteRange::new(512, 32), ReadAhead::None),
        RangeLookup::Pending
    ));
    answer(&mut cache, FileAnswer::NotFound);
    cache.forget_ranges();
    assert_eq!(cache.held_bytes(), 0, "nothing of a missing file is held");
    assert!(matches!(
        cache.optional_read_range(SPRITES, ByteRange::new(0, 4), ReadAhead::None),
        RangeLookup::Missing
    ));
    assert!(cache.take_requests().is_empty(), "not asked for again");
    assert!(cache.take_missing_files().is_empty(), "nor reported by the cache");
}

#[test]
fn a_file_found_missing_lets_go_of_its_bytes_at_once() {
    const SPRITES: &str = "chars/one/one.sff";
    let mut cache = FileCache::new();
    cache.optional_read_range(SPRITES, ByteRange::new(0, 4), ReadAhead::Growing);
    let request = cache.take_requests().remove(0);
    let length = request.range.unwrap().length;
    cache.complete(
        request,
        FileAnswer::FoundRange(RangeBytes {
            start: 0,
            bytes: vec![1; length as usize].into(),
            file_length: Some(1 << 20),
        }),
    );
    assert!(cache.held_bytes() > 0);
    cache.optional_read_range(SPRITES, ByteRange::new(1 << 19, 32), ReadAhead::None);
    answer(&mut cache, FileAnswer::NotFound);
    assert_eq!(cache.held_bytes(), 0);
}
