//! One GET over the system's URL loading (NSURLSession), with its certificates and proxy. As `winhttp.rs`: it follows no
//! redirect and carries no rules; those are the caller's.
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSMutableURLRequest, NSString, NSURL, NSURLRequest, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionDelegate, NSURLSessionTask, NSURLSessionTaskDelegate, ns_string,
};
use std::{sync::mpsc, time::{Duration, Instant}};

/// The time one step (a connect or a wait for data) may take, in seconds, and the whole answer's.
const STEP: f64 = 6.0;
const WHOLE: Duration = Duration::from_secs(8);
/// The most body bytes read.
const MOST_BODY: usize = 64 * 1024 * 1024;

/// What one GET answered: the status, the `Location` header when there is one, and the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this one has no state and no Drop.
    #[unsafe(super(NSObject))]
    #[name = "DnaCalcNoRedirect"]
    struct NoRedirect;

    unsafe impl NSObjectProtocol for NoRedirect {}
    unsafe impl NSURLSessionDelegate for NoRedirect {}

    unsafe impl NSURLSessionTaskDelegate for NoRedirect {
        /// No new request: the redirect itself is the answer.
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirected(
            &self, _: &NSURLSession, _: &NSURLSessionTask, _: &NSHTTPURLResponse, _: &NSURLRequest,
            go_on: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            go_on.call((std::ptr::null_mut(),));
        }
    }
);

/// One GET of `url`, or `None` when no whole answer came (connection, name resolution, TLS, timeout). It blocks, on a
/// thread of its own.
pub fn get(url: &str) -> Option<Response> {
    download(url, MOST_BODY, WHOLE)
}

/// One GET of a larger file: at most `most` bytes, all within `whole`. As [`get`] in all else.
pub fn download(url: &str, most: usize, whole: Duration) -> Option<Response> {
    if !["http://", "https://"].iter().any(|scheme| url.get(..scheme.len()).is_some_and(|at| at.eq_ignore_ascii_case(scheme))) {
        return None;
    }
    let url = NSURL::URLWithString(&NSString::from_str(url))?;
    let request = NSMutableURLRequest::requestWithURL(&url);
    request.setValue_forHTTPHeaderField(Some(ns_string!("identity")), ns_string!("Accept-Encoding"));
    request.setValue_forHTTPHeaderField(Some(ns_string!("DNA Calc")), ns_string!("User-Agent"));
    let settings = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    settings.setTimeoutIntervalForRequest(STEP);
    settings.setTimeoutIntervalForResource(whole.as_secs_f64());
    // SAFETY: NSObject's own initializer, and a session with a queue of its own for what it tells.
    let session = unsafe {
        let delegate: Retained<NoRedirect> = msg_send![NoRedirect::alloc(), init];
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&settings, Some(ProtocolObject::from_ref(&*delegate)), None)
    };
    let (told, hears) = mpsc::channel();
    let done = RcBlock::new(move |body: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
        // SAFETY: each is null or an object that lives through this call.
        let (body, response) = unsafe { (body.as_ref(), response.as_ref()) };
        let answer = error.is_null().then(|| {
            let response = response?.downcast_ref::<NSHTTPURLResponse>()?;
            let location = response.valueForHTTPHeaderField(ns_string!("Location")).map(|text| text.to_string());
            if body.is_some_and(|body| body.length() > most) {
                return None;
            }
            let body = body.map(NSData::to_vec).unwrap_or_default();
            Some(Response { status: response.statusCode() as u16, location, body })
        });
        let _ = told.send(answer.flatten());
    });
    // SAFETY: the block may run on any thread: all it holds is the channel's sender.
    let task = unsafe { session.dataTaskWithRequest_completionHandler(&request, &done) };
    task.resume();
    let end = Instant::now() + whole + Duration::from_secs(1);
    let answer = loop {
        match hears.recv_timeout(Duration::from_millis(20)) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) if Instant::now() < end && task.countOfBytesReceived() <= most as i64 => {}
            // Out of time, or more than the most is on its way.
            Err(_) => break None,
        }
    };
    session.invalidateAndCancel();
    answer
}
