use super::*;
use crate::{Mode, Planner};
use std::sync::mpsc::{self, Receiver};

fn begin() -> (Desktop, Receiver<Request>) {
	let mut d = Desktop::new(Mode::Panel);
	d.mode = Mode::Launcher;
	d.open = true;
	d.trial = Some(Source::Fixture);
	d.planner = Some(Planner::Fixture);
	let (tx, rx) = mpsc::sync_channel(4);
	d.connection = Some(tx);
	d.search(QUERY.into());
	let _ = d.update(Msg::Ask);
	(d, rx)
}

fn decide(d: &mut Desktop) {
	let _ = d.update(Msg::DecideDocument(d.generation, None));
}

#[test]
fn isolated_planner_may_only_offer_a_fresh_local_review() {
	let (mut d, rx) = begin();
	d.trial = Some(Source::CodexLab);
	let _ = d.update(Msg::Close);
	assert!(matches!(d.proposal, Proposal::Idle));
	let _ = d.update(Msg::Ask);
	decide(&mut d);
	let old = d.generation;
	assert!(matches!(phase(&d), Phase::Planning { .. }));
	decide(&mut d);
	assert!(matches!(phase(&d), Phase::Planning { .. }));
	let _ = d.update(Msg::Close);
	let _ = d.update(Msg::DocumentProposed(old, true));
	assert!(matches!(d.proposal, Proposal::Idle));

	let _ = d.update(Msg::Ask);
	decide(&mut d);
	let id = d.generation;
	let _ = d.update(Msg::DocumentProposed(old, true));
	assert!(matches!(phase(&d), Phase::Planning { .. }));
	let _ = d.update(Msg::DocumentProposed(id, true));
	assert!(matches!(phase(&d), Phase::Permission(_)));
	let _ = d.update(Msg::DocumentProposed(id, true));
	assert!(matches!(phase(&d), Phase::Permission(_)));
	assert!(rx.try_recv().is_err());
}

#[test]
fn missing_isolation_and_expired_or_edited_requests_do_not_fall_back() {
	for case in 0..3 {
		let (mut d, rx) = begin();
		d.trial = Some(Source::CodexLab);
		decide(&mut d);
		let id = d.generation;
		match case {
			0 => {}
			1 => {
				let Proposal::Document(r) = &mut d.proposal else {
					panic!()
				};
				r.until = Instant::now() - Duration::from_secs(1);
			}
			_ => {
				let _ = d.update(Msg::Search("Iná otázka".into()));
			}
		}
		let _ = d.update(Msg::DocumentProposed(id, case != 0));
		assert!(matches!(d.proposal, Proposal::Idle));
		assert!(rx.try_recv().is_err());
		if case == 0 {
			assert!(d.error.as_ref().unwrap().contains("Bubblewrap"));
		}
		if case == 1 {
			assert_eq!(d.error.as_deref(), Some(EXPIRED));
		}
	}
}

fn phase(d: &Desktop) -> &Phase {
	let Proposal::Document(r) = &d.proposal else {
		panic!("expected a local review")
	};
	&r.phase
}

fn approving_search() -> (Desktop, u64) {
	let (mut d, rx) = begin();
	decide(&mut d);
	assert!(matches!(phase(&d), Phase::Permission(_)));
	decide(&mut d);
	let Request::CheckDocument(id) = rx.try_recv().unwrap() else {
		panic!("missing seat check")
	};
	assert!(matches!(phase(&d), Phase::CheckSearch(_)));
	(d, id)
}

#[test]
fn denial_is_local_and_no_search_request_passes_before_consent() {
	let (mut d, rx) = begin();
	assert!(matches!(phase(&d), Phase::Share));
	let old = d.generation;
	decide(&mut d);
	let _ = d.update(Msg::DecideDocument(old, None));
	let Phase::Permission(samples) = phase(&d) else {
		panic!()
	};
	let path = samples.path.clone();
	let _ = d.update(Msg::Close);
	assert!(!path.exists());
	assert!(rx.try_recv().is_err());
	assert!(matches!(d.proposal, Proposal::Idle));
	assert_eq!(d.query, QUERY);
}

#[test]
fn a_cancelled_or_stale_seat_reply_cannot_start_a_search() {
	for reply in [
		None,
		Some(Reply::Denied),
		Some(Reply::Ready),
		Some(Reply::DocumentReady(0)),
	] {
		let (mut d, _) = approving_search();
		let _ = d.update(Msg::Planned(reply));
		assert!(matches!(d.proposal, Proposal::Idle));
	}
	let (mut d, id) = approving_search();
	let _ = d.update(Msg::Close);
	let _ = d.update(Msg::Planned(Some(Reply::DocumentReady(id))));
	assert!(matches!(d.proposal, Proposal::Idle));
}

#[test]
fn keyboard_choice_never_reuses_a_previous_row_and_editing_revokes_access() {
	let (mut d, id) = approving_search();
	let _ = d.update(Msg::Planned(Some(Reply::DocumentReady(id))));
	assert!(matches!(phase(&d),Phase::Choose(_,items,0) if items.len()==3));
	let old = d.generation;
	let _ = d.update(Msg::Step(-1));
	let _ = d.update(Msg::DecideDocument(old, None));
	assert!(matches!(phase(&d), Phase::Choose(_, _, 2)));
	let _ = d.update(Msg::Search("iné".into()));
	assert!(matches!(d.proposal, Proposal::Idle));
	decide(&mut d);
	assert!(matches!(d.proposal, Proposal::Idle));
}

#[test]
fn expiry_is_enforced_at_use_even_if_the_timer_event_is_late() {
	let (mut d, id) = approving_search();
	let Proposal::Document(r) = &mut d.proposal else {
		panic!()
	};
	r.until = Instant::now() - Duration::from_secs(1);
	let _ = d.update(Msg::Planned(Some(Reply::DocumentReady(id))));
	assert_eq!(d.error.as_deref(), Some(EXPIRED));
	assert!(matches!(d.proposal, Proposal::Idle));
}

#[test]
fn cancelling_the_final_check_revokes_the_file_and_drops_late_replies() {
	let (mut d, rx) = begin();
	let samples = Samples::create().unwrap();
	let path = samples.path.clone();
	let chosen = samples.search(SystemTime::now()).unwrap().remove(0);
	let _ = d.show_document(Review {
		until: Instant::now() + LIFETIME,
		phase: Phase::Review(samples, chosen, Reader::unavailable()),
	});
	let revision = d.generation;
	decide(&mut d);
	let Request::CheckDocument(check) = rx.try_recv().unwrap() else {
		panic!()
	};
	assert!(matches!(phase(&d), Phase::CheckOpen(..)));
	let _ = d.update(Msg::Close);
	assert!(!path.exists());
	for _ in 0..2 {
		let _ = d.update(Msg::Planned(Some(Reply::DocumentReady(check))));
		let _ = d.update(Msg::DecideDocument(revision, None));
		assert!(matches!(d.proposal, Proposal::Idle));
		assert!(d.open && d.error.is_none());
		assert!(rx.try_recv().is_err());
	}
}

#[test]
fn missing_and_unsupported_queries_never_widen_the_search() {
	let (mut d, id) = approving_search();
	let Phase::CheckSearch(samples) = phase(&d) else {
		panic!()
	};
	for file in std::fs::read_dir(&samples.path).unwrap() {
		std::fs::remove_file(file.unwrap().path()).unwrap();
	}
	let _ = d.update(Msg::Planned(Some(Reply::DocumentReady(id))));
	assert!(d.error.as_ref().unwrap().contains("žiadny"));
	assert!(matches!(d.proposal, Proposal::Idle));
	d.search("Otvor celý priečinok".into());
	let _ = d.update(Msg::Ask);
	assert!(matches!(d.proposal, Proposal::Idle));
}
