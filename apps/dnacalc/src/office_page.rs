//! The local asset routes for Office frames. Each route owns one add-in directory.

use crate::office_addins::{LoadedOfficeAddin, asset, read_asset};
use calc_platform_desktop::assets;
use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use serde::Serialize;
use std::path::PathBuf;

pub(crate) const PATH: &str = "/office-addon/";
pub(crate) const HOST_SCRIPT: &str = include_str!("../../dna-calc/web/office-js/host.js");
pub(crate) const HOST_STYLE: &str = include_str!("../../dna-calc/web/office-js/host.css");
const FRAME_SCRIPT: &str = concat!(
    include_str!("../../dna-calc/web/office-js/office.js"),
    "\n",
    include_str!("../../dna-calc/web/office-js/frame.js"),
);
const FRAME_FILE: &str = "__dna_office.js";
const ASSET_PATH_ENCODING: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'%')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'`');

pub(crate) struct OfficePage {
    routes: Vec<AssetRoute>,
    pub(crate) index: Vec<u8>,
}

struct AssetRoute {
    prefix: String,
    root: PathBuf,
}

pub(crate) struct FrameAsset {
    pub(crate) body: Vec<u8>,
    pub(crate) kind: &'static str,
    pub(crate) policy: String,
}

#[derive(Serialize)]
struct AddinPage<'a> {
    id: &'a str,
    name: &'a str,
    path: &'a str,
    pane: String,
}

impl OfficePage {
    pub(crate) fn new(addins: &[LoadedOfficeAddin]) -> Result<Self, String> {
        let mut routes = Vec::new();
        let mut list = Vec::new();
        for (index, addin) in addins.iter().enumerate() {
            let Some(manifest) = &addin.manifest else {
                continue;
            };
            let Some(pane) = manifest.task_pane_url.as_deref() else {
                continue;
            };
            if addins.iter().enumerate().any(|(other_index, other)| {
                index != other_index
                    && (addin.root.starts_with(&other.root) || other.root.starts_with(&addin.root))
            }) {
                return Err(format!(
                    "{}: a task pane needs its own add-in directory",
                    addin.path
                ));
            }
            let relative = percent_decode_str(pane)
                .decode_utf8()
                .map_err(|error| error.to_string())?;
            let pane_path = asset(&addin.root, &relative)?;
            if !pane_path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
            {
                return Err(format!(
                    "{}: the task pane must be an HTML file",
                    addin.path
                ));
            }
            let mut secret = [0; 32];
            getrandom::fill(&mut secret).map_err(|_| "cannot create an Office asset URL")?;
            let token: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
            let prefix = format!("{PATH}{token}/");
            list.push(AddinPage {
                id: &manifest.id,
                name: &manifest.name,
                path: &addin.path,
                pane: format!(
                    "{prefix}{}",
                    utf8_percent_encode(&relative, ASSET_PATH_ENCODING)
                ),
            });
            routes.push(AssetRoute {
                prefix,
                root: addin.root.clone(),
            });
        }
        Ok(Self {
            routes,
            index: serde_json::to_vec(&list).map_err(|error| error.to_string())?,
        })
    }

    pub(crate) fn has_frames(&self) -> bool {
        !self.routes.is_empty()
    }

    pub(crate) fn asset(&self, path: &str, origin: &str) -> Option<FrameAsset> {
        let path = path.split('?').next()?;
        let (route, name) = self
            .routes
            .iter()
            .find_map(|route| path.strip_prefix(&route.prefix).map(|name| (route, name)))?;
        let name = percent_decode_str(name).decode_utf8().ok()?;
        let (body, kind) = if name == FRAME_FILE {
            (
                FRAME_SCRIPT.as_bytes().to_vec(),
                assets::content_type(FRAME_FILE),
            )
        } else {
            let file = asset(&route.root, &name).ok()?;
            let bytes = read_asset(&file).ok()?;
            if file
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("html"))
            {
                let mut html = format!(
                    "<!doctype html>\n<script src=\"{}{FRAME_FILE}\"></script>\n",
                    route.prefix
                )
                .into_bytes();
                html.extend(bytes);
                (html, "text/html; charset=utf-8")
            } else {
                (bytes, assets::content_type(&name))
            }
        };
        let source = format!("{origin}{}", route.prefix);
        let policy = format!(
            "sandbox allow-scripts; default-src 'none'; script-src {source} 'unsafe-inline'; \
             style-src {source} 'unsafe-inline'; img-src {source} data:; font-src {source}; \
             connect-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors {origin}"
        );
        Some(FrameAsset { body, kind, policy })
    }
}
