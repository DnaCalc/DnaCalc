//! The page's view, through `wry`: what [`crate::webview`] is on Windows, with the same bridge. `wry` takes all it needs
//! when the view is made, so [`WebView`] collects it and makes the view at [`WebView::navigate`].
use super::system::{dialogs::open_url, shell::{Window, window_of}};
use crate::assets::{Assets, content_type, requested_name};
use crate::bridge::{SEPARATOR, base64, proposed_name};
use crate::page_origin::{Navigation, decide_navigation, origin_of};
use std::{
    borrow::Cow,
    cell::RefCell,
    ffi::c_void,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};
use wry::{
    NewWindowResponse, WebContext, WebViewBuilder,
    http::{Request, Response},
};

/// The scheme of the page that the program itself serves. See [`crate::page_url`].
pub(crate) const SCHEME: &str = "dnacalc";

/// Draws the characters of a worksheet, for the page's painter: `None` leaves them to the page.
pub type Characters = fn(&calc_glyphs::Wanted) -> Option<calc_glyphs::Set>;

/// How a [`WebView`] is made.
pub struct WebViewOptions<'a> {
    /// The browser's user data folder.
    pub user_data: &'a Path,
    /// Chromium's switches. WebKit has none, so they are refused.
    pub browser_args: String,
    /// What the window shows until its page does. WebKit's view comes at once and needs none.
    pub look: crate::StartLook,
    /// The name of the program's own pages, which WebView2 has to know of. WebKit gets them as `page_url` says.
    pub host: &'a str,
}

/// [`WebView::begin`]'s answer. WebKit's view has nothing to wait for.
pub struct StartingWebView(Result<WebView, String>);

impl StartingWebView {
    pub fn finish(self) -> Result<WebView, String> {
        self.0
    }
}

type Handler = Rc<dyn Fn(String)>;

enum Files {
    Folder(PathBuf),
    Assets(Arc<Assets>),
}

impl Files {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        match self {
            // The names of a page's files are flat, so no name leaves the folder.
            Self::Folder(folder) => std::fs::read(folder.join(name)).ok(),
            Self::Assets(assets) => assets.get(name).map(<[u8]>::to_vec),
        }
    }
}

/// The page's view inside a window.
pub struct WebView {
    window: Window,
    // Before `context`, which has to outlive it.
    view: Rc<RefCell<Option<wry::WebView>>>,
    context: RefCell<WebContext>,
    scripts: RefCell<Vec<String>>,
    files: RefCell<Option<Files>>,
    characters: RefCell<Option<Characters>>,
    message: RefCell<Option<Handler>>,
    title: RefCell<Option<Handler>>,
    #[cfg(target_os = "macos")]
    ended: RefCell<Option<Box<dyn Fn()>>>,
    clipboard: RefCell<Option<String>>,
    downloads: RefCell<Option<PathBuf>>,
    ground: RefCell<Option<[u8; 3]>>,
}

impl WebView {
    /// As on Windows, where the browser takes a while to come.
    pub fn begin(parent: *mut c_void, options: &WebViewOptions<'_>) -> StartingWebView {
        StartingWebView(Self::create(parent, options))
    }

    /// The view of the window `parent`. It shows from [`Self::navigate`] on.
    pub fn create(parent: *mut c_void, options: &WebViewOptions<'_>) -> Result<Self, String> {
        if !options.browser_args.trim().is_empty() {
            return Err(format!("WebKit takes no Chromium switches: {}", options.browser_args.trim()));
        }
        Ok(Self {
            window: window_of(parent as usize).ok_or("the window closed during startup")?,
            view: Rc::default(),
            context: RefCell::new(WebContext::new(Some(options.user_data.to_owned()))),
            scripts: RefCell::new(vec![include_str!("shim.js").to_owned()]),
            files: RefCell::default(),
            characters: RefCell::default(),
            message: RefCell::default(),
            title: RefCell::default(),
            #[cfg(target_os = "macos")]
            ended: RefCell::default(),
            clipboard: RefCell::default(),
            downloads: RefCell::default(),
            ground: RefCell::default(),
        })
    }

    /// WebKit keeps no keys for itself: reload, find and print are the program's to offer.
    pub fn disable_browser_keys(&self) -> Result<(), String> {
        Ok(())
    }

    /// Lets the page at `origin` read the clipboard without a question.
    pub fn allow_clipboard_read(&self, origin: &str) -> Result<(), String> {
        *self.clipboard.borrow_mut() = Some(origin.to_owned());
        Ok(())
    }

    /// The color that shows until the page has drawn something.
    pub fn start_on(&self, color: [u8; 3]) {
        *self.ground.borrow_mut() = Some(color);
    }

    /// Runs `source` in the page before its own scripts.
    pub fn add_script(&self, source: &str) -> Result<(), String> {
        self.scripts.borrow_mut().push(source.to_owned());
        Ok(())
    }

    /// Serves `folder` as [`crate::page_url`] names it.
    pub fn map_folder(&self, _host: &str, folder: &Path) -> Result<(), String> {
        *self.files.borrow_mut() = Some(Files::Folder(folder.to_owned()));
        Ok(())
    }

    /// Serves `assets` from memory, as [`crate::page_url`] names them.
    pub fn serve_assets(&self, _host: &str, assets: Arc<Assets>) -> Result<(), String> {
        *self.files.borrow_mut() = Some(Files::Assets(assets));
        Ok(())
    }

    /// Answers the page's requests for a worksheet's characters.
    pub fn draw_characters(&self, characters: Characters) {
        *self.characters.borrow_mut() = Some(characters);
    }

    /// Calls `handler` with the page's title, each time it changes.
    pub fn on_title_changed(&self, handler: impl Fn(String) + 'static) -> Result<(), String> {
        *self.title.borrow_mut() = Some(Rc::new(handler));
        Ok(())
    }

    /// Calls `handler` with each string the page posts.
    pub fn on_message(&self, handler: impl Fn(String) + 'static) -> Result<(), String> {
        *self.message.borrow_mut() = Some(Rc::new(handler));
        Ok(())
    }

    /// Calls `handler` when the process that runs the page ended: a fault in it, or the system took its memory. The view is
    /// blank from then on, until [`Self::navigate`] brings a page in. WebKit loads a page again by itself only where the
    /// view's delegate does not ask to hear of this, and wry's always does.
    #[cfg(target_os = "macos")]
    pub fn on_page_ended(&self, handler: impl Fn() + 'static) {
        *self.ended.borrow_mut() = Some(Box::new(handler));
    }

    /// Saves every download the page starts into `folder`, under the name the page gave it. A file of the same name is
    /// replaced. Without this they go to the person's folder for downloads.
    pub fn save_downloads_to(&self, folder: &Path) -> Result<(), String> {
        *self.downloads.borrow_mut() = Some(folder.canonicalize().map_err(|why| why.to_string())?);
        Ok(())
    }

    /// Posts `text` to the page, followed by `bytes` after the [`SEPARATOR`] when there are any.
    pub fn post(&self, text: &str, bytes: Option<&[u8]>) -> Result<(), String> {
        let view = self.view.borrow();
        let Some(view) = &*view else { return Err("post to page failed: it is not loaded yet".into()) };
        let text = match bytes {
            None => serde_json::to_string(text),
            Some(bytes) => serde_json::to_string(&format!("{text}{SEPARATOR}{}", base64(bytes))),
        };
        let text = text.map_err(|why| why.to_string())?;
        view.evaluate_script(&format!("__dnacalcPost({text})")).map_err(|why| format!("post to page failed: {why}"))
    }

    /// The view follows its window by itself.
    pub fn sync_parent(&self) {}

    /// Loads `url` (a web address, or one of [`crate::page_url`]).
    pub fn navigate(&self, url: &str) -> Result<(), String> {
        if let Some(view) = &*self.view.borrow() {
            return view.load_url(url).map_err(|why| why.to_string());
        }
        let origin = page_origin(url);
        let mut context = self.context.borrow_mut();
        let mut builder = WebViewBuilder::new_with_web_context(&mut context).with_url(url).with_clipboard(true);
        if let Some([red, green, blue]) = self.ground.take() {
            builder = builder.with_background_color((red, green, blue, 255));
        }
        for script in self.scripts.borrow_mut().drain(..) {
            builder = builder.with_initialization_script(script);
        }
        let handler = self.message.take();
        if handler.is_some() || cfg!(target_os = "macos") {
            let own = origin.clone();
            #[cfg(target_os = "macos")]
            let view = Rc::downgrade(&self.view);
            builder = builder.with_ipc_handler(move |request: Request<String>| {
                if own.is_none() || page_origin(&request.uri().to_string()) != own {
                    return;
                }
                #[cfg(target_os = "macos")]
                if view.upgrade().is_some_and(|view| super::system::view::answer(view.borrow().as_ref(), request.body())) {
                    return;
                }
                if let Some(handler) = &handler {
                    handler(request.into_body());
                }
            });
        }
        if let Some(files) = self.files.take() {
            let characters = self.characters.take();
            builder = builder.with_custom_protocol(SCHEME.to_owned(), move |_, request| answer(&files, characters, &request));
        }
        if let Some(handler) = self.title.take() {
            builder = builder.with_document_title_changed_handler(move |title| handler(title));
        }
        #[cfg(target_os = "macos")]
        if let Some(handler) = self.ended.take() {
            use wry::WebViewBuilderExtDarwin;
            builder = builder.with_on_web_content_process_terminate_handler(handler);
        }
        if let Some(folder) = self.downloads.take() {
            builder = builder.with_download_started_handler(move |_, path| {
                // A download without a usable name is not saved elsewhere instead.
                let Some(name) = proposed_name(path) else { return false };
                *path = folder.join(name);
                let _ = std::fs::remove_file(path);
                true
            });
        }
        let own = origin.clone();
        let outside = move |target: &str| match (&own, page_origin(target)) {
            (Some(own), Some(other)) if *own == other => Navigation::Allow,
            // The page's own scheme is none that `decide_navigation` knows.
            _ => decide_navigation(target, Some("")),
        };
        let (inside, blobs) = (outside.clone(), origin.clone());
        builder = builder
            .with_navigation_handler(move |target| match inside(&target) {
                Navigation::Allow => true,
                Navigation::OpenOutside => {
                    open_url(&target);
                    false
                }
                // A frame the page fills itself.
                Navigation::Cancel => {
                    target.starts_with("about:")
                        || target.strip_prefix("blob:").is_some_and(|made| blobs.is_some() && page_origin(made) == blobs)
                }
            })
            .with_new_window_req_handler(move |target, _| {
                if outside(&target) == Navigation::OpenOutside {
                    open_url(&target);
                }
                NewWindowResponse::Deny
            });
        let view = super::system::view::build(builder, &self.window, self.clipboard.take())
            .map_err(|why| format!("the page's view: {why}"))?;
        *self.view.borrow_mut() = Some(view);
        Ok(())
    }
}

/// The origin of `url`, also for the page's own [`SCHEME`].
pub(in crate::window) fn page_origin(url: &str) -> Option<String> {
    match url.split_at_checked(SCHEME.len()) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(SCHEME) => origin_of(&format!("https{rest}")).map(|origin| origin.replacen("https", SCHEME, 1)),
        _ => origin_of(url),
    }
}

fn answer(files: &Files, characters: Option<Characters>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let uri = request.uri();
    let path = uri.path_and_query().map_or("/", |path| path.as_str());
    let drawn = path
        .strip_prefix("/characters?")
        .and_then(calc_glyphs::Wanted::parse)
        .and_then(|wanted| characters?(&wanted))
        .map(|set| ("characters".to_owned(), set.write()));
    let found = drawn.or_else(|| requested_name(path).and_then(|name| files.read(&name).map(|bytes| (name, bytes))));
    let (status, kind, bytes) = match found {
        Some((name, bytes)) => (200, content_type(&name), bytes),
        None => (404, "text/plain", b"not found".to_vec()),
    };
    Response::builder()
        .status(status)
        .header("Content-Type", kind)
        .header("Cache-Control", "no-store")
        .body(bytes.into())
        .expect("a plain answer")
}

/// The version of the web view that the program runs with.
pub fn runtime_version() -> Option<String> {
    wry::webview_version().ok()
}
