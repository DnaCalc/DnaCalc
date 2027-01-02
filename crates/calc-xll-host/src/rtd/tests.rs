//! The RTD client's logic over a Rust server fixture (these ran over an injected COM fixture in
//! calc-com-host before the client moved here; the server calls they observe are the same).
use super::*;
use calc_value::ExcelText;
use std::rc::Rc;

/// What the fixture server saw: (1, topic) ConnectData, (2, topic) DisconnectData, (3, 0) ServerTerminate.
#[derive(Default)]
struct FixtureState {
    unknown: std::cell::Cell<bool>,
    /// RefreshData fails with this HRESULT.
    refresh_fails: std::cell::Cell<Option<i32>>,
    start: std::cell::Cell<i32>,
    /// ConnectData fails with this HRESULT.
    connect_fails: std::cell::Cell<Option<i32>>,
    /// ServerTerminate fails with this HRESULT.
    terminate_fails: std::cell::Cell<Option<i32>>,
    calls: RefCell<Vec<(i32, i32)>>,
}
struct Fixture {
    state: Rc<FixtureState>,
}
impl RtdServerObject for Fixture {
    fn server_start(&mut self, _: &Arc<RtdNotices>) -> Result<i32, i32> {
        Ok(self.state.start.get())
    }
    fn connect_data(&mut self, topic: i32, _: &[String]) -> Result<Result<CalcValue, i32>, i32> {
        self.state.calls.borrow_mut().push((1, topic));
        if let Some(error) = self.state.connect_fails.get() {
            return Err(error);
        }
        Ok(Ok(CalcValue::number(f64::from(topic) * 11.0)))
    }
    fn refresh_data(&mut self) -> Result<Vec<RefreshColumn>, i32> {
        if let Some(error) = self.state.refresh_fails.get() {
            return Err(error);
        }
        Ok((0..3)
            .map(|column| {
                let topic = if self.state.unknown.get() && column == 0 {
                    4
                } else {
                    column + 1
                };
                Ok((topic, Ok(CalcValue::number(11.0 * f64::from(column + 1)))))
            })
            .collect())
    }
    fn disconnect_data(&mut self, topic: i32) -> Result<(), i32> {
        self.state.calls.borrow_mut().push((2, topic));
        Ok(())
    }
    fn heartbeat(&mut self) -> Result<i32, i32> {
        Ok(1)
    }
    fn server_terminate(&mut self) -> Result<(), i32> {
        self.state.calls.borrow_mut().push((3, 0));
        self.state.terminate_fails.get().map_or(Ok(()), Err)
    }
}
struct Source(Rc<FixtureState>);
impl RtdServerSource for Source {
    fn create(&mut self, progid: &str) -> Result<Box<dyn RtdServerObject>, i32> {
        if progid != "fixture" {
            return Err(REGDB_E_CLASSNOTREG);
        }
        Ok(Box::new(Fixture {
            state: self.0.clone(),
        }))
    }
}
/// Two servers, "bad" and "good", which are polled in that order.
struct Two(Rc<FixtureState>, Rc<FixtureState>);
impl RtdServerSource for Two {
    fn create(&mut self, progid: &str) -> Result<Box<dyn RtdServerObject>, i32> {
        let state = if progid == "bad" { &self.0 } else { &self.1 };
        Ok(Box::new(Fixture { state: state.clone() }))
    }
}
fn two_servers() -> (RtdServers, Rc<FixtureState>, Rc<FixtureState>) {
    let (bad, good) = (Rc::new(FixtureState::default()), Rc::new(FixtureState::default()));
    bad.start.set(1);
    good.start.set(1);
    let mut servers = RtdServers::new(Box::new(Two(bad.clone(), good.clone())));
    servers.set_throttle(0);
    for topic in 1..=3 {
        servers.connect("good", topic, &[topic.to_string()]).unwrap();
    }
    (servers, bad, good)
}
fn fixture_client() -> (RtdClient, Rc<FixtureState>) {
    let state = Rc::new(FixtureState::default());
    state.start.set(1);
    (RtdClient::new(Box::new(Source(state.clone()))), state)
}
fn queued_events(state: &FixtureState) -> Vec<(i32, i32)> {
    state.calls.borrow().clone()
}
fn fixture_topic(name: &str) -> TopicKey {
    TopicKey::new("fixture", "", &[name.to_owned()])
}
const PROVIDER: RtdProvider = RtdProvider {
    table: 1,
    slot: 0,
    generation: 1,
};
fn cell(column: u32) -> CellKey {
    CellKey::new(calc_value::SheetId::from_parts(0, 0), 1, column).unwrap()
}

/// Native-only: the client and its server set run on the owner's thread of a native host.
#[test]
fn replacement_connects_before_retired_transport_disconnects() {
    let (client, events) = fixture_client();
    let providers = BTreeSet::from([PROVIDER]);
    let caller = cell(1);
    let old = client.subscribe(caller, &fixture_topic("old")).unwrap();
    assert_eq!(
        client.begin_replacement(&providers, caller).unwrap(),
        vec![(fixture_topic("old"), old)]
    );
    assert_eq!(client.subscriptions(), 0);
    assert_eq!(queued_events(&events), vec![(1, 1)]);
    let next = client.subscribe(caller, &fixture_topic("new")).unwrap();
    assert_ne!(old, next);
    client.finish_replacement(&providers, caller).unwrap();
    assert_eq!(queued_events(&events), vec![(1, 1), (1, 2), (2, 1)]);
    let updates = client.poll().unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0].lease, next);
    assert_eq!(updates[0].sequence, 1);
    assert_eq!(updates[0].value, CalcValue::number(22.));
    assert!(client.state.borrow().pending_disconnects.is_empty());
    client.disconnect_caller(&providers, caller).unwrap();
    assert_eq!(client.subscriptions(), 0);
    // The server's last topic went: DisconnectData, then ServerTerminate (dc-26wtr.1.2).
    assert_eq!(
        queued_events(&events),
        vec![(1, 1), (1, 2), (2, 1), (2, 2), (3, 0)]
    );
    RtdService::close(&client).unwrap();
}
/// Native-only: the client and its server set run on the owner's thread. dc-9v55h: a topic stayed after its last reader had gone.
#[test]
fn a_disconnected_topic_goes_once_no_value_rests_on_it() {
    let (client, _) = fixture_client();
    let caller = cell(1);
    let lease = client.subscribe(caller, &fixture_topic("price")).unwrap();
    client.poll().unwrap();
    let unread = |_: &TopicKey, _| false;
    assert!(client.take_unread(&unread).is_empty(), "it is connected");
    client.keep_reads(caller, &BTreeSet::new(), &BTreeSet::new()).unwrap();
    assert!(client.take_unread(&unread).is_empty(), "its server has not heard yet");
    client.poll().unwrap();
    assert_eq!(client.connected_topics(), 0);
    assert!(client.take_unread(&|_, _| true).is_empty(), "a value still rests on it");
    assert_eq!(client.take_unread(&unread), vec![(fixture_topic("price"), lease)]);
    assert_eq!(client.subscriptions(), 0);
    assert_ne!(client.subscribe(caller, &fixture_topic("price")).unwrap(), lease, "a new connection");
    RtdService::close(&client).unwrap();
}
/// Native-only: checks native transport ownership shared by two callers during replacement.
#[test]
fn replacement_preserves_another_callers_topic_lease() {
    let (client, events) = fixture_client();
    let providers = BTreeSet::from([PROVIDER]);
    let (first, other) = (cell(1), cell(2));
    let old = client.subscribe(first, &fixture_topic("old")).unwrap();
    assert_eq!(client.subscribe(other, &fixture_topic("old")).unwrap(), old);
    assert!(
        client
            .begin_replacement(&providers, first)
            .unwrap()
            .is_empty()
    );
    client.subscribe(first, &fixture_topic("new")).unwrap();
    client.finish_replacement(&providers, first).unwrap();
    assert_eq!(queued_events(&events), vec![(1, 1), (1, 2)]);
    assert_eq!(
        client.disconnect_caller(&providers, other).unwrap(),
        vec![(fixture_topic("old"), old)]
    );
    assert_eq!(queued_events(&events), vec![(1, 1), (1, 2), (2, 1)]);
    RtdService::close(&client).unwrap();
}

/// Native-only: two cells (and a third on another topic) show that a topic is one connection.
#[test]
fn two_cells_on_one_topic_make_one_connect_data_call() {
    let (client, events) = fixture_client();
    let (first, second, third) = (cell(1), cell(2), cell(3));
    let lease = client.subscribe(first, &fixture_topic("one")).unwrap();
    assert_eq!(
        client.subscribe(second, &fixture_topic("one")).unwrap(),
        lease,
        "the second cell joins the topic's lease"
    );
    assert_eq!(queued_events(&events), vec![(1, 1)]);
    assert_eq!(client.subscriptions(), 1);
    let other = client.subscribe(third, &fixture_topic("two")).unwrap();
    assert_ne!(other, lease, "another topic is another connection");
    assert_eq!(queued_events(&events), vec![(1, 1), (1, 2)]);
    let inputs = client.poll().unwrap();
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs[0].topic, fixture_topic("one"));
    assert_eq!(inputs[0].lease, lease);
    assert_eq!(inputs[1].topic, fixture_topic("two"));
    RtdService::close(&client).unwrap();
}

/// Native-only: the topic has a value, as with Excel-DNA's server, but its function still gives #N/A.
#[test]
fn a_topic_waits_as_long_as_its_function_gives_no_answer() {
    let (client, _) = fixture_client();
    let caller = cell(1);
    let topic = client.subscribe(caller, &fixture_topic("slow")).unwrap();
    client.finish_call(PROVIDER, caller, 100, &[], &[topic], &[topic], true).unwrap();
    assert_eq!(client.unanswered(&BTreeSet::from([100])), 1);
    client.finish_call(PROVIDER, caller, 101, &[], &[topic], &[topic], false).unwrap();
    assert_eq!(client.unanswered(&BTreeSet::from([101])), 0);
    RtdService::close(&client).unwrap();
}

/// Native-only: observes the server calls across a completed call and its replacement.
#[test]
fn completed_call_defers_disconnect_until_replacement_can_connect() {
    let (client, events) = fixture_client();
    let providers = BTreeSet::from([PROVIDER]);
    let caller = cell(1);
    let old = client.subscribe(caller, &fixture_topic("old")).unwrap();
    client
        .finish_call(PROVIDER, caller, 100, &[], &[], &[], false)
        .unwrap();
    client
        .reconcile_evaluation(&providers, caller, &BTreeSet::from([100]))
        .unwrap();
    assert_eq!(queued_events(&events), vec![(1, 1)]);
    assert_eq!(
        client.begin_replacement(&providers, caller).unwrap(),
        vec![(fixture_topic("old"), old)]
    );
    client.subscribe(caller, &fixture_topic("next")).unwrap();
    client.finish_replacement(&providers, caller).unwrap();
    assert_eq!(queued_events(&events), vec![(1, 1), (1, 2), (2, 1)]);
    RtdService::close(&client).unwrap();
}

/// Native-only: renews one completed call's live signal after both logical callers retire.
#[test]
fn cached_replacement_renews_one_signal_for_main_and_dependent_reads() {
    let (client, events) = fixture_client();
    let providers = BTreeSet::from([PROVIDER]);
    let (main, dependent) = (cell(1), cell(2));
    let text =
        |s: &str| CalcValue::text(ExcelText::from_utf16_code_units(s.encode_utf16().collect()));
    let arguments = [text("shared")];
    let old = client.subscribe(main, &fixture_topic("shared")).unwrap();
    assert_eq!(
        client
            .subscribe(dependent, &fixture_topic("shared"))
            .unwrap(),
        old
    );
    client
        .finish_call(PROVIDER, main, 100, &arguments, &[], &[old], false)
        .unwrap();
    client
        .finish_call(PROVIDER, dependent, 101, &arguments, &[], &[old], false)
        .unwrap();
    client
        .reconcile_evaluation(&providers, main, &BTreeSet::from([100]))
        .unwrap();
    client
        .reconcile_evaluation(&providers, dependent, &BTreeSet::from([101]))
        .unwrap();
    assert!(
        client
            .begin_replacement(&providers, dependent)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        client.begin_replacement(&providers, main).unwrap(),
        vec![(fixture_topic("shared"), old)]
    );
    assert!(
        client
            .cached_call_inputs(PROVIDER, main, &[text("different")])
            .unwrap()
            .is_empty()
    );
    assert_eq!(client.subscriptions(), 0);
    // A signal arriving during the handoff must not enter the old logical queue.
    {
        let mut state = client.state.borrow_mut();
        assert_eq!(publish(&mut state, 1, &CalcValue::number(42.)), 0);
        assert!(state.updates.is_empty());
    }
    let renewed_inputs = client
        .cached_call_inputs(PROVIDER, main, &arguments)
        .unwrap();
    assert_eq!(renewed_inputs.len(), 1);
    assert_eq!(renewed_inputs[0].0, fixture_topic("shared"));
    let renewed: Vec<RtdLease> = renewed_inputs.iter().map(|(_, lease)| *lease).collect();
    assert_ne!(renewed[0], old);
    assert_eq!(
        client
            .cached_call_inputs(PROVIDER, dependent, &arguments)
            .unwrap(),
        renewed_inputs
    );
    assert_eq!(queued_events(&events), vec![(1, 1)]);
    {
        let state = client.state.borrow();
        let queued = &state.updates;
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].lease, renewed[0]);
        assert_eq!(queued[0].sequence, 1);
        assert_eq!(queued[0].value, CalcValue::number(42.));
    }
    // Only these successful replacement calls can be used by the next edit.
    client
        .finish_call(PROVIDER, main, 102, &arguments, &[], &renewed, false)
        .unwrap();
    client
        .finish_call(PROVIDER, dependent, 103, &arguments, &[], &renewed, false)
        .unwrap();
    client.finish_replacement(&providers, main).unwrap();
    client.finish_replacement(&providers, dependent).unwrap();
    client
        .reconcile_evaluation(&providers, main, &BTreeSet::new())
        .unwrap();
    // A new call can still conservatively adopt the sibling's observed input.
    assert_eq!(
        client
            .cached_call_inputs(PROVIDER, main, &arguments)
            .unwrap(),
        renewed_inputs
    );
    // Completed generators do not remain connected throughout an idle owner turn.
    assert!(client.has_pending_inputs());
    let delivered = client.poll().unwrap();
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].lease, renewed[0]);
    assert_eq!(delivered[0].sequence, 1);
    assert!(!client.has_pending_inputs());
    assert!(client.state.borrow().topics[&renewed[0].0].connected);
    client.poll_during_evaluation().unwrap();
    assert!(client.state.borrow().topics[&renewed[0].0].connected);
    client.poll().unwrap();
    assert!(!client.state.borrow().topics[&renewed[0].0].connected);
    RtdService::close(&client).unwrap();
}

/// Native-only: keeps admitted inputs after native disconnect and refuses an expired handoff.
#[test]
fn cached_reads_survive_disconnect_but_not_unrenewable_retirement() {
    let (client, _events) = fixture_client();
    let providers = BTreeSet::from([PROVIDER]);
    let caller = cell(1);
    let arguments = [CalcValue::number(0.)];
    let topic = client.subscribe(caller, &fixture_topic("cached")).unwrap();
    assert_eq!(client.poll().unwrap().len(), 1);
    client
        .finish_call(PROVIDER, caller, 100, &arguments, &[], &[topic], false)
        .unwrap();
    client
        .reconcile_evaluation(&providers, caller, &BTreeSet::from([100]))
        .unwrap();
    client.poll().unwrap();
    assert!(!client.state.borrow().topics[&topic.0].connected);
    assert_eq!(
        client
            .cached_call_inputs(PROVIDER, caller, &arguments)
            .unwrap(),
        vec![(fixture_topic("cached"), topic)]
    );
    assert!(
        client
            .cached_call_inputs(PROVIDER, caller, &[CalcValue::number(-0.)])
            .unwrap()
            .is_empty()
    );
    client.begin_replacement(&providers, caller).unwrap();
    assert!(
        client
            .cached_call_inputs(PROVIDER, caller, &arguments)
            .unwrap_err()
            .starts_with("dc-snz.23:")
    );
    client.finish_replacement(&providers, caller).unwrap();
    RtdService::close(&client).unwrap();
}

/// Native-only: checks call keys and the typed refusal of reference-argument recovery.
#[test]
fn cached_call_keys_preserve_number_bits_and_refuse_reference_recovery() {
    let positive = CalcValue::number(0.);
    let negative = CalcValue::number(-0.);
    assert!(!same_argument(&positive, &negative));
    let array = |value| CalcValue::array(calc_value::CalcArray::from_scalar(value));
    assert!(!same_argument(&array(positive.clone()), &array(negative)));
    assert!(same_argument(&array(positive.clone()), &array(positive)));
    let (client, _events) = fixture_client();
    let caller = cell(1);
    let arguments = [CalcValue::reference(calc_value::ReferenceLike::cell(
        caller,
    ))];
    let topic = client.subscribe(caller, &fixture_topic("cached")).unwrap();
    client
        .finish_call(PROVIDER, caller, 100, &arguments, &[topic], &[topic], false)
        .unwrap();
    assert!(
        client
            .cached_call_inputs(PROVIDER, caller, &arguments)
            .unwrap_err()
            .starts_with("dc-snz.23:")
    );
    RtdService::close(&client).unwrap();
}

/// Native-only: observes the fixture's initial value and shared lease.
#[test]
fn first_cache_only_sibling_keeps_the_observed_input() {
    let (client, _events) = fixture_client();
    let (main, sibling) = (cell(1), cell(2));
    let arguments = [CalcValue::number(42.)];
    let id = client.subscribe(main, &fixture_topic("shared")).unwrap();
    let shared = fixture_topic("shared");
    assert_eq!(
        client.initial_value(&shared, id),
        Some((1, CalcValue::number(11.)))
    );
    // The topic is Excel's identity: another topic does not answer for this lease.
    assert_eq!(client.initial_value(&fixture_topic("other"), id), None);
    let observed = client.poll().unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!((observed[0].lease, observed[0].sequence), (id, 1));
    assert_eq!(observed[0].topic, shared);
    assert_eq!(observed[0].value, CalcValue::number(11.));
    assert_eq!(client.initial_value(&shared, id), None);
    client
        .finish_call(PROVIDER, main, 100, &arguments, &[id], &[id], false)
        .unwrap();
    assert_eq!(
        client
            .cached_call_inputs(PROVIDER, sibling, &arguments)
            .unwrap(),
        vec![(shared.clone(), id)]
    );
    assert!(
        client
            .cached_call_inputs(PROVIDER, sibling, &[CalcValue::number(43.)])
            .unwrap()
            .is_empty()
    );
    client
        .finish_call(PROVIDER, sibling, 101, &arguments, &[], &[id], false)
        .unwrap();
    let providers = BTreeSet::from([PROVIDER]);
    client
        .reconcile_evaluation(&providers, main, &BTreeSet::from([100]))
        .unwrap();
    client
        .reconcile_evaluation(&providers, sibling, &BTreeSet::from([101]))
        .unwrap();
    assert!(
        client
            .begin_replacement(&providers, main)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        client
            .cached_call_inputs(PROVIDER, sibling, &arguments)
            .unwrap(),
        vec![(shared, id)]
    );
    RtdService::close(&client).unwrap();
}

/// Native-only: RefreshData values reach only the live topics; an unknown topic stops the batch.
#[test]
fn obsolete_transport_updates_cannot_reach_a_reconnected_topic() {
    let state = Rc::new(FixtureState::default());
    state.start.set(1);
    let mut servers = RtdServers::new(Box::new(Source(state.clone())));
    servers.set_throttle(0);
    assert_eq!(
        servers.connect("fixture", 1, &["old".into()]).unwrap(),
        CalcValue::number(11.)
    );
    servers.connect("fixture", 2, &["other".into()]).unwrap();
    servers.disconnect(1).unwrap();
    assert_eq!(
        servers.connect("fixture", 3, &["new".into()]).unwrap(),
        CalcValue::number(33.)
    );
    servers.notices("fixture").unwrap().update_notify();
    let mut values = Vec::new();
    servers
        .poll(|id, value| {
            values.push((id, value.clone()));
            Ok(())
        })
        .unwrap();
    assert_eq!(
        values,
        [(2, CalcValue::number(22.)), (3, CalcValue::number(33.))]
    );
    state.unknown.set(true);
    servers.notices("fixture").unwrap().update_notify();
    assert_eq!(servers.poll(|_, _| Ok(())).unwrap_err(), E_INVALIDARG);
    servers.close().unwrap();
}

/// Native-only: a failing RefreshData turns every topic of that server to #N/A and disconnects
/// nothing; the next UpdateNotify refreshes again and the values come back (Excel, rtd1 D).
#[test]
fn a_failing_refresh_shows_na_in_every_topic_of_the_server() {
    let state = Rc::new(FixtureState::default());
    state.start.set(1);
    let mut servers = RtdServers::new(Box::new(Source(state.clone())));
    servers.set_throttle(0);
    for topic in 1..=3 {
        servers.connect("fixture", topic, &[topic.to_string()]).unwrap();
    }
    let notices = servers.notices("fixture").unwrap();
    let poll = |servers: &mut RtdServers| {
        let mut values = Vec::new();
        servers
            .poll(|id, value| {
                values.push((id, value.clone()));
                Ok(())
            })
            .unwrap();
        values
    };
    state.refresh_fails.set(Some(E_FAIL));
    notices.update_notify();
    let na = CalcValue::error(calc_value::WorksheetErrorCode::NA);
    assert_eq!(poll(&mut servers), [(1, na.clone()), (2, na.clone()), (3, na)]);
    assert_eq!(queued_events(&state), vec![(1, 1), (1, 2), (1, 3)], "no DisconnectData, no ServerTerminate");
    state.refresh_fails.set(None);
    notices.update_notify();
    assert_eq!(
        poll(&mut servers),
        [(1, CalcValue::number(11.)), (2, CalcValue::number(22.)), (3, CalcValue::number(33.))]
    );
    servers.close().unwrap();
}

/// Native-only: RefreshData waits for UpdateNotify and then for the 2,000 ms throttle.
#[test]
fn refresh_follows_update_notify_under_the_throttle() {
    let state = Rc::new(FixtureState::default());
    state.start.set(1);
    let mut servers = RtdServers::new(Box::new(Source(state.clone())));
    // The fixture's RefreshData answers topics 1 to 3: three values per refresh.
    for topic in 1..=3 {
        servers
            .connect("fixture", topic, &[topic.to_string()])
            .unwrap();
    }
    let mut refreshes = 0;
    servers.poll(|_, _| Ok(refreshes += 1)).unwrap();
    assert_eq!(refreshes, 0, "no UpdateNotify, no RefreshData");
    let notices = servers.notices("fixture").unwrap();
    notices.update_notify();
    servers.poll(|_, _| Ok(refreshes += 1)).unwrap();
    assert_eq!(refreshes, 3, "the first refresh is not throttled");
    notices.update_notify();
    servers.poll(|_, _| Ok(refreshes += 1)).unwrap();
    assert_eq!(refreshes, 3, "within the throttle the notice waits");
    assert!(notices.is_dirty(), "and is kept for the next turn");
    servers.close().unwrap();
}

/// Native-only: a server whose ServerStart answers 0 is terminated and its topic is refused
/// (the connect failure the built-in RTD shows as #N/A).
#[test]
fn a_server_that_does_not_start_is_terminated_and_refused() {
    let state = Rc::new(FixtureState::default());
    state.start.set(0);
    let mut servers = RtdServers::new(Box::new(Source(state.clone())));
    assert_eq!(
        servers.connect("fixture", 1, &["a".into()]).unwrap_err(),
        E_FAIL
    );
    assert_eq!(queued_events(&state), vec![(3, 0)]);
    assert_eq!(
        servers.connect("unknown", 2, &["a".into()]).unwrap_err(),
        REGDB_E_CLASSNOTREG
    );
    servers.close().unwrap();
}

/// Native-only: the value rule for a value crossing the add-in ABI is the COM transport's.
#[test]
fn values_crossing_the_addin_abi_keep_the_automation_kind_rules() {
    let units: Vec<u16> = "tick".encode_utf16().collect();
    let value = |vt: i32, number: f64| RtdValue {
        vt,
        reserved: 0,
        number,
        text: units.as_ptr(),
        length: units.len() as i32,
        reserved2: 0,
    };
    use calc_value::WorksheetErrorCode as E;
    let cases: [(i32, f64, Result<CalcValue, i32>); 14] = [
        (0, 0., Ok(CalcValue::empty())),
        (1, 0., Ok(CalcValue::empty())),
        (3, 7., Ok(CalcValue::number(7.))),
        (5, 1.5, Ok(CalcValue::number(1.5))),
        (17, 255., Ok(CalcValue::number(255.))),
        (11, -1., Ok(CalcValue::logical(true))),
        (
            8,
            0.,
            Ok(CalcValue::text(ExcelText::from_utf16_code_units(
                units.clone(),
            ))),
        ),
        (
            10,
            f64::from(0x800A_07FA_u32 as i32),
            Ok(CalcValue::error(E::NA)),
        ),
        (
            10,
            f64::from(DISP_E_PARAMNOTFOUND),
            Err(DISP_E_TYPEMISMATCH),
        ),
        (7, 46_381., Ok(CalcValue::number(46_381.))),
        (6, 1.25, Ok(CalcValue::number(1.25))),
        (14, 1.5, Ok(CalcValue::number(1.5))),
        (20, 1., Err(DISP_E_TYPEMISMATCH)),
        (0x200C, 0., Ok(CalcValue::error(E::NA))),
    ];
    for (vt, number, expected) in cases {
        assert_eq!(
            unsafe { rtd_value(&value(vt, number)) },
            expected,
            "vt {vt}"
        );
    }
    assert_eq!(unsafe { rtd_value(&value(5, f64::NAN)) }, Err(E_INVALIDARG));
}

/// Native-only: a server that can't be ended leaves the others working, and they are still
/// ended when the host closes.
#[test]
fn a_server_that_fails_to_stop_does_not_stop_the_others() {
    let (mut servers, bad, good) = two_servers();
    servers.connect("bad", 9, &["x".into()]).unwrap();
    bad.terminate_fails.set(Some(E_FAIL));
    assert_eq!(servers.disconnect(9).unwrap_err(), E_FAIL);
    assert_eq!(servers.disconnect(9).unwrap_err(), E_INVALIDARG, "the topic is gone");
    servers.notices("good").unwrap().update_notify();
    let mut read = 0;
    servers.poll(|_, _| Ok(read += 1)).unwrap();
    assert_eq!(read, 3);
    assert_eq!(servers.connect("bad", 10, &["x".into()]).unwrap_err(), E_FAIL, "not started twice");
    assert_eq!(servers.close().unwrap_err(), E_FAIL);
    assert_eq!(queued_events(&bad), vec![(1, 9), (2, 9), (3, 0)]);
    assert_eq!(queued_events(&good)[3..], [(2, 1), (2, 2), (2, 3), (3, 0)]);
}

/// Native-only: a server whose first topic failed has nothing to live for; it would keep its
/// add-in from being unloaded.
#[test]
fn a_server_whose_only_topic_failed_is_ended() {
    let (mut servers, bad, _good) = two_servers();
    bad.connect_fails.set(Some(E_FAIL));
    assert_eq!(servers.connect("bad", 9, &["x".into()]).unwrap_err(), E_FAIL);
    assert_eq!(queued_events(&bad), vec![(1, 9), (3, 0)]);
    assert!(servers.notices("bad").is_none());
    bad.connect_fails.set(None);
    servers.connect("bad", 9, &["x".into()]).unwrap();
    servers.close().unwrap();
}

/// Native-only: a server that disconnected itself is reported once, after the others were read.
#[test]
fn a_server_that_disconnected_does_not_starve_the_others() {
    let (mut servers, _bad, _good) = two_servers();
    servers.connect("bad", 9, &["x".into()]).unwrap();
    servers.notices("bad").unwrap().disconnect();
    servers.notices("good").unwrap().update_notify();
    let mut read = 0;
    assert_eq!(servers.poll(|_, _| Ok(read += 1)).unwrap_err(), CO_E_OBJNOTCONNECTED);
    assert_eq!(read, 3);
    servers.poll(|_, _| Ok(())).unwrap();
    servers.disconnect(9).unwrap();
    servers.close().unwrap();
}
