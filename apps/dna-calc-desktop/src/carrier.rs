//! Desktop bridge routing for level-1 `calc-skin` channels: Classic's primary worker and the further
//! workers a page starts.
//!
//! Compiled on Linux as well as Windows so the desktop carrier's packet framing and
//! `calc_skin::decode` agreement are verified without a Windows desktop session.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::agent_door::AgentDoors;
use calc_skin_host::{SKIN_HANDSHAKE, WireSession, is_skin_control};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// What Windows reports of the user's region. A part it does not report keeps the region's own setting.
#[derive(Clone, Debug, Default)]
pub(crate) struct WindowsRegion {
    /// The regional format's name, such as `en-ZA`.
    pub name: Option<String>,
    /// Decimal, thousands and list separators.
    pub separators: Option<[String; 3]>,
    /// The currency symbol, and Win32's numbers of the positive and the negative form.
    pub currency: Option<(String, u32, u32)>,
    pub short_date: Option<String>,
    pub time_leading_zero: bool,
}

/// The regional settings every workbook of the program opens with: the Windows region as it is set now.
pub(crate) fn regional_options() -> calc_host::HostOptions {
    #[cfg(windows)]
    let region = WindowsRegion {
        name: calc_xll_host::windows_region().ok(),
        separators: calc_xll_host::windows_separators().ok(),
        currency: calc_xll_host::windows_currency().ok(),
        short_date: calc_xll_host::windows_short_date().ok(),
        time_leading_zero: calc_xll_host::windows_time_leading_zero().unwrap_or_default(),
    };
    #[cfg(not(windows))]
    let region = WindowsRegion::default();
    classic_options(&region)
}

/// Regional settings of Classic's primary workbook, for both new and opened files: the region's profile, or that of
/// en-US for a region we have none for, with what the user changed in Windows.
pub(crate) fn classic_options(region: &WindowsRegion) -> calc_host::HostOptions {
    use calc_func::locale::{CANONICAL_LOCALE_IDS, format_profile};
    use calc_host::FormatProfile;

    let mut profile = region.name.as_deref().and_then(FormatProfile::for_culture)
        .or_else(|| FormatProfile::for_culture("en-US"))
        .expect("the en-US profile");
    if let Some([decimal, thousands, list]) = &region.separators {
        if let Some(own) = profile.with_separators(decimal, thousands)
            && (own.decimal_separator, own.thousands_separator) != (profile.decimal_separator, profile.thousands_separator)
        {
            profile = own;
        }
        // Between arguments Excel uses a semicolon where the comma is the decimal separator.
        profile.list_separator = if list == ";" || profile.decimal_separator == "," { ";" } else { "," };
    }
    if let Some((symbol, positive, negative)) = &region.currency {
        set_currency(&mut profile, symbol, *positive, *negative);
    }
    // Windows lets the user override the short date independently of
    // currency and numeric separators. Use a supported date pattern only.
    if let Some(pattern) = &region.short_date
        && let Some(date) = CANONICAL_LOCALE_IDS
            .into_iter()
            .map(format_profile)
            .find(|p| p.short_date_pattern == pattern)
    {
        profile.short_date_pattern = date.short_date_pattern;
        profile.short_date_order = date.short_date_order;
        profile.date_separator = date.date_separator;
    }
    calc_host::HostOptions {
        locale: Some(profile),
        time_leading_zero: region.time_leading_zero,
        ..calc_host::HostOptions::default()
    }
}

/// Take the currency Windows reports: `positive` is LOCALE_ICURRENCY and `negative` LOCALE_INEGCURR.
fn set_currency(profile: &mut calc_host::FormatProfile, symbol: &str, positive: u32, negative: u32) {
    use calc_func::locale::{CurrencyNegativePattern as Negative, CurrencyPlacement, CurrencySpacing};

    if !symbol.is_empty() {
        profile.currency_symbol = kept(symbol);
    }
    let Some((placement, spacing)) = (match positive {
        0 => Some((CurrencyPlacement::Before, CurrencySpacing::None)),
        1 => Some((CurrencyPlacement::After, CurrencySpacing::None)),
        2 => Some((CurrencyPlacement::Before, CurrencySpacing::Space)),
        3 => Some((CurrencyPlacement::After, CurrencySpacing::Space)),
        _ => None,
    }) else {
        return;
    };
    (profile.currency_placement, profile.currency_spacing) = (placement, spacing);
    profile.currency_negative_pattern = match negative {
        0 | 4 | 14 | 15 => Negative::Parentheses,
        1 | 5 | 8 | 9 => Negative::LeadingMinus,
        2 | 12 => Negative::MinusOnAmount,
        3 | 7 | 10 | 11 => Negative::TrailingMinus,
        // `1.1-$` and `1.1- $`, which no profile has.
        _ => profile.currency_negative_pattern,
    };
}

/// `symbol` for the life of the program, stored once however often it is read.
fn kept(symbol: &str) -> &'static str {
    static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
    let mut held = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(same) = held.iter().find(|own| **own == symbol) {
        return same;
    }
    let own: &'static str = Box::leak(symbol.into());
    held.push(own);
    own
}

/// The keyboard formats use the Windows clock and currency settings without
/// changing the workbook's decimal and grouping separators or explicit formats.
pub(crate) fn number_shortcuts(
    short_date: Option<&str>,
    pad_hour: bool,
    clock_24: Option<bool>,
    currency: Option<(String, u32, u32)>,
) -> calc_skin_host::NumberShortcuts {
    let time = clock_24.map(|full_day| {
        let hour = if pad_hour { "hh" } else { "h" };
        let suffix = if full_day { "" } else { " AM/PM" };
        format!("{hour}:mm{suffix}")
    });
    let date = short_date.filter(|pattern| pattern.contains("dd")).map(|_| "dd-mmm-yy".into());
    let currency = currency.and_then(|(symbol, positive, negative)| {
        // Keep format metacharacters and date/time letters in an override literal.
        let symbol = match symbol.as_str() {
            "" => return None,
            "$" | "£" | "€" | "¥" | "R" => symbol,
            _ if symbol.contains('"') || symbol.chars().any(char::is_control) => return None,
            _ => format!("\"{symbol}\""),
        };
        // Win32 LOCALE_ICURRENCY and LOCALE_INEGCURR are independent.
        // Substitute the symbol last so an override cannot change the template.
        let positive = *["$n", "n$", "$ n", "n $"].get(positive as usize)?;
        let negative = *[
            "($n)", "-$n", "$-n", "$n-", "(n$)", "-n$", "n-$", "n$-",
            "-n $", "-$ n", "n $-", "$ n-", "$ -n", "n- $", "($ n)", "(n $)",
        ].get(negative as usize)?;
        let separator = if negative.starts_with('(') { "_);" } else { ";[Red]" };
        Some(format!("{positive}{separator}{negative}").replace('n', "#,##0.00").replace('$', &symbol))
    });
    calc_skin_host::NumberShortcuts { date, time, currency }
}

/// The bridge prefixes every message of a worker other than the page's first with `@N` and U+0002
/// (channel N); the first worker's messages carry no prefix.
pub const CHANNEL_MARK: char = '\u{2}';

/// Splits an optional `@channel\u{2}` prefix from a desktop-bridge message.
pub fn channel_of(message: &str) -> (u32, &str) {
    message
        .strip_prefix('@')
        .and_then(|rest| rest.split_once(CHANNEL_MARK))
        .and_then(|(channel, rest)| Some((channel.parse().ok()?, rest)))
        .unwrap_or((0, message))
}

/// Whether `message` asks the desktop host to open a level-1 `calc-skin` channel.
pub fn is_skin_handshake(message: &str) -> bool {
    message == SKIN_HANDSHAKE
}

/// Level-1 `calc-skin` channels hosted by the desktop bridge (channel 0 plus auxiliary workers).
#[derive(Default)]
pub struct SkinCarrier {
    primary: Option<WireSession>,
    extras: BTreeMap<u32, WireSession>,
    close_ticket: u64,
    closing: Option<PendingClose>,
    /// How long the last update sent to a page took to prepare. In a large workbook this is far
    /// longer than one tick's calculation, which then gets as much time (dc-sr88m).
    publish_cost: Cell<Duration>,
    agents: AgentDoors,
}

/// The longest a tick calculates before the window handles its messages again.
const LONGEST_SLICE: Duration = Duration::from_millis(150);

struct PendingClose {
    started: Instant,
    ask: bool,
    ready: bool,
}

pub(crate) enum CloseStep {
    Confirm,
    Wait(u64),
    Unresponsive,
}

impl SkinCarrier {
    /// Creates an empty carrier with no active level-1 channels yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the primary channel (channel 0) with `session` and clears prior auxiliary workers.
    pub fn set_primary(&mut self, session: WireSession) {
        self.closing = None;
        self.extras.clear();
        self.agents.offer(&session);
        self.primary = Some(session);
    }

    /// Whether channel 0 is currently a level-1 `calc-skin` session.
    pub fn has_primary(&self) -> bool {
        self.primary.is_some()
    }

    /// Only Classic has commands waiting in the page between packets. A repeated
    /// Close may supersede a request cancelled by a failed edit or a view switch.
    pub(crate) fn request_close(&mut self, ask: bool, now: Instant) -> CloseStep {
        if !self.has_primary() {
            return CloseStep::Confirm;
        }
        let started = self.closing.take().map_or(now, |previous| previous.started);
        if now.duration_since(started) >= Duration::from_secs(10) {
            return CloseStep::Unresponsive;
        }
        self.close_ticket = self.close_ticket.wrapping_add(1);
        self.closing = Some(PendingClose { started, ask, ready: false });
        CloseStep::Wait(self.close_ticket)
    }

    pub(crate) fn close_ready(&mut self, ticket: u64) {
        if ticket == self.close_ticket && let Some(request) = &mut self.closing {
            request.ready = true;
        }
    }

    /// Consume the reply once, outside WebView's message callback. The native
    /// BeforeClose handler and save dialog can both pump window messages.
    pub(crate) fn take_ready_close(&mut self) -> Option<bool> {
        self.closing.take_if(|request| request.ready).map(|request| request.ask)
    }

    /// Returns the active primary level-1 session, if any.
    pub fn primary(&self) -> Option<&WireSession> {
        self.primary.as_ref()
    }

    /// Opens an auxiliary level-1 channel with a fresh blank workbook.
    pub fn open_extra(&mut self, channel: u32) -> Result<(), String> {
        let session = WireSession::open_blank(regional_options()).map_err(|err| format!("{err:?}"))?;
        self.extras.insert(channel, session);
        Ok(())
    }

    /// Closes an auxiliary level-1 channel if present.
    pub fn close_extra(&mut self, channel: u32) -> bool {
        self.extras.remove(&channel).is_some()
    }

    /// Routes one decoded `(control, bytes)` message if `channel` is a level-1 channel or if
    /// `control` carries a level-1 `calc_skin` envelope header (`"schema": <u32>`).
    ///
    /// Returns `None` when the channel has no skin workbook and `control` is not a skin envelope.
    pub fn handle_message(
        &mut self,
        channel: u32,
        control: &str,
        bytes: Option<Vec<u8>>,
    ) -> Option<Vec<(String, Option<Vec<u8>>)>> {
        if channel == 0 {
            if self.primary.is_none() && is_skin_control(control) {
                match WireSession::open_blank(regional_options()) {
                    Ok(session) => {
                        self.agents.offer(&session);
                        self.primary = Some(session);
                    }
                    Err(reason) => {
                        let envelope =
                            calc_skin::Envelope::new(0, calc_skin::Message::Failure(reason));
                        return Some(vec![(
                            serde_json::to_string(&envelope).expect("failure envelope encodes"),
                            None,
                        )]);
                    }
                }
            }
            return self
                .primary
                .as_ref()
                .map(|skin| self.answer(skin, control, bytes));
        }
        if !self.extras.contains_key(&channel) && is_skin_control(control) {
            if let Ok(session) = WireSession::open_blank(regional_options()) {
                self.extras.insert(channel, session);
            }
        }
        self.extras
            .get(&channel)
            .map(|skin| self.answer(skin, control, bytes))
    }

    /// Answers one message. A page that acknowledges an update before the next tick gets the
    /// following one with the answer, so its cost counts here as it does in [`Self::tick`].
    fn answer(&self, skin: &WireSession, control: &str, bytes: Option<Vec<u8>>) -> Vec<(String, Option<Vec<u8>>)> {
        let started = Instant::now();
        let packets = skin.handle_text(control, bytes);
        if packets.len() > 1 {
            self.publish_cost.set(started.elapsed());
        }
        packets
    }

    /// Advances the model clock and bounded calculation slices on every active level-1 channel,
    /// returning `(channel, control_json, Option<bytes>)` packets ready to post. A slice lasts
    /// `slice_budget`, or as long as the last update took to prepare, up to [`LONGEST_SLICE`].
    pub fn tick(&self, elapsed: Duration, slice_budget: Duration) -> Vec<(u32, String, Option<Vec<u8>>)> {
        let slice_budget = slice_budget.max(self.publish_cost.get().min(LONGEST_SLICE));
        self.agents.serve(self.primary.as_ref());
        let mut out = Vec::new();
        let drive = |channel: u32,
                     skin: &WireSession,
                     out: &mut Vec<(u32, String, Option<Vec<u8>>)>| {
            let ticked = skin.advance_model_clock(elapsed);
            let started = Instant::now();
            let mut worked = ticked;
            while skin.host().has_pending_calculation() {
                worked = true;
                skin.advance();
                if started.elapsed() >= slice_budget {
                    break;
                }
            }
            if worked || skin.has_pending_frame() {
                let started = Instant::now();
                let packets = skin.drain_packets();
                // Nothing is prepared while the page has yet to acknowledge the last update.
                if !packets.is_empty() {
                    self.publish_cost.set(started.elapsed());
                }
                out.extend(packets.into_iter().map(|(control, bytes)| (channel, control, bytes)));
            }
        };
        if let Some(primary) = &self.primary {
            drive(0, primary, &mut out);
        }
        for (&channel, extra) in &self.extras {
            drive(channel, extra, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_skin::grid::{Area, Key};
    use calc_skin::{
        Budget, Envelope, Interest, Message, WorkbookQuery, WorkbookReply,
        WorkbookRequest, WorkbookSummary, decode,
    };

    /// Native-only: a frame close crosses the desktop carrier twice.
    #[test]
    fn close_waits_for_the_current_page_and_ignores_late_or_duplicate_replies() {
        let mut carrier = SkinCarrier::new();
        let now = Instant::now();
        assert!(matches!(carrier.request_close(true, now), CloseStep::Confirm));
        carrier.set_primary(WireSession::open_blank(regional_options()).unwrap());
        let CloseStep::Wait(first) = carrier.request_close(true, now) else { panic!() };
        assert_eq!(carrier.take_ready_close(), None);
        let CloseStep::Wait(second) = carrier.request_close(true, now) else { panic!() };
        carrier.close_ready(first);
        assert_eq!(carrier.take_ready_close(), None);
        carrier.close_ready(second);
        assert_eq!(carrier.take_ready_close(), Some(true));
        carrier.close_ready(second);
        assert_eq!(carrier.take_ready_close(), None);
        let CloseStep::Wait(third) = carrier.request_close(true, now) else { panic!() };
        carrier.set_primary(WireSession::open_blank(regional_options()).unwrap());
        carrier.close_ready(third);
        assert_eq!(carrier.take_ready_close(), None);
        let CloseStep::Wait(quit) = carrier.request_close(false, now) else { panic!() };
        carrier.close_ready(quit);
        assert_eq!(carrier.take_ready_close(), Some(false));
        let CloseStep::Wait(lost) = carrier.request_close(true, now) else { panic!() };
        assert!(matches!(carrier.request_close(true, now + Duration::from_secs(11)), CloseStep::Unresponsive));
        carrier.close_ready(lost);
        assert_eq!(carrier.take_ready_close(), None);
    }

    /// Native-only: the regional inputs to Classic's Windows carrier.
    #[test]
    fn regional_shortcuts_follow_independent_clock_and_currency_settings() {
        let local = number_shortcuts(Some("yyyy/MM/dd"), true, Some(true), Some(("R".into(), 0, 1)));
        assert_eq!(local.time.as_deref(), Some("hh:mm"));
        assert_eq!(local.date.as_deref(), Some("dd-mmm-yy"));
        assert_eq!(local.currency.as_deref(), Some("R#,##0.00;[Red]-R#,##0.00"));
        let us = number_shortcuts(Some("M/d/yyyy"), false, Some(false), Some(("$".into(), 0, 0)));
        assert_eq!(us.time.as_deref(), Some("h:mm AM/PM"));
        assert_eq!(us.date, None);
        assert_eq!(us.currency.as_deref(), Some("$#,##0.00_);($#,##0.00)"));
        let custom = number_shortcuts(None, false, None, Some(("kr".into(), 3, 12)));
        assert_eq!(custom.currency.as_deref(), Some(r#"#,##0.00 "kr";[Red]"kr" -#,##0.00"#));
        let missing = number_shortcuts(None, true, None, None);
        assert_eq!((missing.date, missing.time, missing.currency), (None, None, None));
    }

    /// Native-only: uses the desktop workbook settings and the native entry route.
    #[test]
    fn classic_entries_use_the_windows_short_date_without_changing_number_separators() {
        use calc_host::{HostSession, MemorySource, OpenPolicy, SkinIntent, blank_package, value::CellKey};
        use std::sync::Arc;

        for (setting, expected, date) in [
            (Some("yyyy/MM/dd"), "yyyy/mm/dd", "2025/12/09"),
            (Some("dd.MM.yyyy"), "dd.mm.yyyy", "09.12.2025"),
            (Some("M/d/yyyy"), "m/d/yyyy", "12/9/2025"),
            (Some("unsupported"), "m/d/yyyy", "12/9/2025"),
            (None, "m/d/yyyy", "12/9/2025"),
        ] {
            let options = classic_options(&WindowsRegion { short_date: setting.map(str::to_owned), ..Default::default() });
            let profile = options.locale.unwrap();
            assert_eq!(profile.decimal_separator, ".");
            assert_eq!(profile.thousands_separator, ",");
            let mut book = HostSession::open(
                Arc::new(MemorySource::new(blank_package())),
                &OpenPolicy::default(),
                options,
            ).unwrap();
            let sheet = book.host().sheets()[0].id();
            for (row, formula, suffix, time) in [
                (1, "=NOW()", " h:mm", " 12:00"),
                (2, "=TODAY()", "", ""),
            ] {
                let at = CellKey::new(sheet, row, 1).unwrap();
                let receipt = book.dispatch(SkinIntent::EnterCell { at, text: formula.into() });
                assert!(receipt.accepted(), "{receipt:?}");
                let code = book.host().number_format(at).unwrap().to_owned();
                assert_eq!(code, format!("{expected}{suffix}"), "{setting:?}");
                let shown = calc_func::cell_text(
                    &profile,
                    calc_func::locale::DateSystem::System1900,
                    &calc_value::CalcValue::number(46_000.5),
                    &code,
                ).unwrap();
                assert_eq!(shown, format!("{date}{time}"), "{setting:?}");
            }
        }
    }

    /// Native-only: uses the desktop workbook settings. The answers are Excel's (docs/research/locale-regions-2026-12-23);
    /// each region's numbers are those Windows gives for it.
    #[test]
    fn dc_ezvt0__a_workbook_opens_in_the_windows_region() {
        use calc_host::{HostSession, MemorySource, OpenPolicy, ProjectedValue, ProjectionRequest, SkinIntent, blank_package, value::CellKey};
        use std::sync::Arc;

        let region = |name: &str, separators: [&str; 3], currency: (&str, u32, u32)| WindowsRegion {
            name: Some(name.into()),
            separators: Some(separators.map(str::to_owned)),
            currency: Some((currency.0.into(), currency.1, currency.2)),
            ..Default::default()
        };
        for (region, entry, value, dollar) in [
            (region("en-ZA", [".", "\u{a0}", ","], ("R", 0, 1)), "R5", 5.0, "-R1 234.57"),
            (region("en-ZA", [",", "\u{a0}", ";"], ("R", 0, 1)), "2,5", 2.5, "-R1 234,57"),
            (region("en-US", [".", ",", ","], ("$", 0, 0)), "$5", 5.0, "($1,234.57)"),
            (region("en-GB", [".", ",", ","], ("£", 0, 1)), "£5", 5.0, "-£1,234.57"),
            (region("de-DE", [",", ".", ";"], ("€", 3, 8)), "2,5", 2.5, "-1.234,57 €"),
            (region("de-CH", [".", "\u{2019}", ";"], ("CHF", 2, 2)), "2.5", 2.5, "CHF -1\u{2019}234.57"),
            // A region without a profile of its own keeps the user's separators and currency.
            (region("da-DK", [",", ".", ";"], ("kr.", 3, 8)), "2,5", 2.5, "-1.234,57 kr."),
        ] {
            let options = classic_options(&region);
            let mut book = HostSession::open(Arc::new(MemorySource::new(blank_package())), &OpenPolicy::default(), options).unwrap();
            let sheet = book.host().sheets()[0].id();
            let [typed, formula] = [1, 2].map(|row| CellKey::new(sheet, row, 1).unwrap());
            for (at, text) in [(typed, entry), (formula, "=DOLLAR(-1234567/1000)")] {
                let receipt = book.dispatch(SkinIntent::EnterCell { at, text: text.into() });
                assert!(receipt.accepted(), "{region:?}: {receipt:?}");
            }
            let page = calc_host::project(book.host(), &ProjectionRequest { cells: vec![typed, formula] }).unwrap();
            let shown = |index: usize| match page.cells()[index].value() {
                ProjectedValue::Literal(value) | ProjectedValue::Calculated { value, .. } => value.clone(),
                other => panic!("{region:?}: {other:?}"),
            };
            assert_eq!(shown(0), calc_value::CalcValue::number(value), "{region:?}");
            assert_eq!(shown(1).as_text().map(|text| text.to_string_lossy()).as_deref(), Some(dollar), "{region:?}");
        }
    }

    /// Native-only: uses Classic's desktop settings and reopens its saved workbook.
    #[test]
    fn classic_builtin_date_time_respects_the_windows_hour_setting_after_reopen() {
        use calc_host::{HostSession, MemorySource, OpenPolicy, SkinIntent, blank_package, value::CellKey};
        use std::sync::Arc;

        for (pad, time) in [(true, "07:05"), (false, "7:05")] {
            let options = classic_options(&WindowsRegion {
                short_date: Some("yyyy/MM/dd".into()),
                time_leading_zero: pad,
                ..Default::default()
            });
            let open = |bytes| HostSession::open(
                Arc::new(MemorySource::new(bytes)), &OpenPolicy::default(), options.clone(),
            ).unwrap();
            let mut book = open(blank_package());
            let at = CellKey::new(book.host().sheets()[0].id(), 1, 6).unwrap();
            let receipt = book.dispatch(SkinIntent::EnterCell { at, text: "=NOW()".into() });
            assert!(receipt.accepted(), "{receipt:?}");
            let mut bytes = Vec::new();
            book.save(&calc_host::SavePolicy::default(), &mut bytes).unwrap();
            for current in [book, open(bytes)] {
                let shown = calc_func::cell_text(
                    options.locale.as_ref().unwrap(),
                    calc_func::locale::DateSystem::System1900,
                    &calc_value::CalcValue::number(46_371. + 425. / 1440.),
                    current.host().number_format(at).unwrap(),
                ).unwrap();
                assert_eq!(shown, format!("2026/12/15 {time}"));
            }
        }
    }

    fn budget() -> Budget {
        Budget {
            cells: 1024,
            nodes: 1024,
            edges: 1024,
            bytes: 256 * 1024,
            millis: 1000,
        }
    }

    /// Native-only: drives the desktop carrier timer with a runtime event and no calculation.
    #[test]
    fn desktop_carrier_publishes_application_status_while_idle() {
        use calc_host::automation::{Actor, AppCommand};
        use calc_skin::Event;

        let mut carrier = SkinCarrier::new();
        let primary = WireSession::open_blank(regional_options()).unwrap();
        let runtime = primary.host().runtime();
        primary.welcome().unwrap();
        assert!(!primary.drain_packets().is_empty());
        carrier.set_primary(primary);
        runtime.execute_app(Actor::Face, AppCommand::SetStatusBar(Some("Desktop status".into()))).unwrap();
        let packets = carrier.tick(Duration::ZERO, Duration::ZERO);
        assert!(packets.into_iter().any(|(channel, control, bytes)| {
            assert_eq!(channel, 0);
            let Message::Frame(frame) = decode(control.as_bytes(), bytes).unwrap().envelope.message else {
                return false;
            };
            frame.events.iter().any(|event| matches!(event,
                Event::StatusBar { text: Some(text) } if text == "Desktop status"))
        }));
        assert!(carrier.tick(Duration::ZERO, Duration::ZERO).is_empty());
    }

    /// Native-only: proves the desktop level-1 carrier emits schema-1 replies, binary tiles and
    /// frames that `calc_skin::decode` accepts.
    #[test]
    fn desktop_carrier_agrees_with_level_one_decoder_for_summary_tiles_and_open() {
        let ask = serde_json::to_string(&Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Ask {
                query: WorkbookQuery::Summary,
                budget: budget(),
            }),
        ))
        .unwrap();

        // Now drive the level-1 desktop carrier with handshake + Ask + Watch + Open.
        let mut carrier = SkinCarrier::new();
        assert!(is_skin_handshake("hello:skin-v1"));
        assert!(!is_skin_handshake("hello"));
        carrier.set_primary(WireSession::open_blank(regional_options()).unwrap());

        let welcome = carrier.handle_message(0, &serde_json::to_string(&Envelope::hello(9)).unwrap(), None).expect("primary skin channel answers Hello");
        assert!(matches!(
            decode(welcome[0].0.as_bytes(), None).unwrap().envelope.message,
            Message::WorkbookReply(WorkbookReply::Welcome { .. })
        ));
        let summary_out = carrier
            .handle_message(0, &ask, None)
            .expect("primary skin channel answers Ask");
        let reply = decode(summary_out[0].0.as_bytes(), summary_out[0].1.clone()).unwrap();
        assert_eq!(reply.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert_eq!(reply.envelope.request, 1);
        let summary: WorkbookSummary = match reply.envelope.message {
            Message::WorkbookReply(WorkbookReply::Answer(answer)) => {
                serde_json::from_value(answer.body).unwrap()
            }
            other => panic!("expected Summary answer, got {other:?}"),
        };
        let sheet = summary.sheets[0].sheet;

        let watch = serde_json::to_string(&Envelope::new(
            2,
            Message::WorkbookRequest(WorkbookRequest::Watch {
                query: WorkbookQuery::Cells {
                    interest: Interest::Area(Area(
                        Key(sheet.0, sheet.1, 1, 1),
                        Key(sheet.0, sheet.1, 4, 4),
                    )),
                },
                budget: budget(),
            }),
        ))
        .unwrap();
        let watch_packets: Vec<_> = carrier
            .handle_message(0, &watch, None)
            .expect("primary skin channel answers Watch")
            .into_iter()
            .map(|(control, bytes)| decode(control.as_bytes(), bytes).unwrap())
            .collect();
        assert!(watch_packets.iter().any(|p| matches!(
            p.envelope.message,
            Message::WorkbookReply(WorkbookReply::Watching(_))
        )));
        assert!(watch_packets.iter().any(|p| matches!(
            p.envelope.message,
            Message::Tile(_)
        ) && p.bytes.as_ref().is_some_and(|b| !b.is_empty())));
        assert!(watch_packets
            .iter()
            .any(|p| matches!(p.envelope.message, Message::Frame(_))));

        // Open a real .xlsx file through the carrier (bytes arrive via the desktop bridge upload).
        let bytes = include_bytes!("../../../crates/calc-host/tests/fixtures/dc_gf0/cut-base.xlsx");
        let open = serde_json::to_string(&Envelope::new(
            3,
            Message::WorkbookRequest(WorkbookRequest::Open {
                name: "cut-base.xlsx".into(),
            }),
        ))
        .unwrap();
        let open_packets: Vec<_> = carrier
            .handle_message(0, &open, Some(bytes.to_vec()))
            .expect("primary skin channel answers Open")
            .into_iter()
            .map(|(control, bytes)| decode(control.as_bytes(), bytes).unwrap())
            .collect();
        assert!(open_packets.iter().any(|p| matches!(
            p.envelope.message,
            Message::WorkbookReply(WorkbookReply::Stamp(_))
        )));
    }

    /// Native-only: even without an explicit `hello:skin-v1` handshake, a level-1 envelope
    /// routes to the skin carrier rather than producing a schema-less legacy failure.
    #[test]
    fn level_one_envelope_without_handshake_still_decodes_with_schema() {
        let mut carrier = SkinCarrier::new();
        assert_eq!(
            carrier.handle_message(0, r#"{"id":1,"request":"Ping"}"#, None),
            None
        );
        let ask = serde_json::to_string(&Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Ask {
                query: WorkbookQuery::Summary,
                budget: budget(),
            }),
        ))
        .unwrap();
        carrier.handle_message(0, &serde_json::to_string(&Envelope::hello(9)).unwrap(), None).expect("level-1 envelope upgrades channel");
        let out = carrier
            .handle_message(0, &ask, None)
            .expect("level-1 envelope upgrades channel");
        let reply = decode(out[0].0.as_bytes(), out[0].1.clone()).unwrap();
        assert_eq!(reply.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert!(matches!(
            reply.envelope.message,
            Message::WorkbookReply(WorkbookReply::Answer(_))
        ));
    }

    /// Native-only: auxiliary level-1 channels decode independently and respect channel prefixes.
    #[test]
    fn auxiliary_skin_channel_and_channel_prefix_routing() {
        let (channel, rest) = channel_of("@2\u{2}hello:skin-v1");
        assert_eq!((channel, rest), (2, "hello:skin-v1"));
        assert!(is_skin_handshake(rest));

        let mut carrier = SkinCarrier::new();
        carrier.open_extra(2).unwrap();
        let ask = serde_json::to_string(&Envelope::new(
            1,
            Message::WorkbookRequest(WorkbookRequest::Ask {
                query: WorkbookQuery::Summary,
                budget: budget(),
            }),
        ))
        .unwrap();
        carrier.handle_message(2, &serde_json::to_string(&Envelope::hello(9)).unwrap(), None).expect("extra channel answers Hello");
        let out = carrier
            .handle_message(2, &ask, None)
            .expect("extra channel answers");
        let reply = decode(out[0].0.as_bytes(), out[0].1.clone()).unwrap();
        assert_eq!(reply.envelope.schema, calc_skin::SCHEMA_VERSION);
        assert!(carrier.close_extra(2));
        assert!(!carrier.close_extra(2));
    }
}
