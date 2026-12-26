//! The pictures of headers and footers (dc-3zb90): `PageSetup.LeftHeaderPicture` and the others, and
//! `FirstPage.LeftHeader.Picture`. Each is a `Graphic`, also before it shows an image: naming a file gives it one.
//! The text of the section shows it where it says `&G`, which a macro writes itself.
use super::*;
use crate::PageSetupChange;
use calc_doc_model::{HeaderPicture, PictureMedia, VML_ONE, header_picture_place};
use calc_object_model::ReportItem;

const OWNER: &str = "dc-3zb90";
const EMU: f64 = 12_700.0;
/// `gain` and `blacklevel` of the watermark color type.
const WASHED: (i64, i64) = (19_661, 22_938);
/// The most a contrast of nearly 1 multiplies by.
const MOST_GAIN: i64 = 512 * VML_ONE;

/// The pages of `first`: `None` for the ones without texts of their own.
fn pages(first: Option<bool>) -> &'static str {
    match first {
        None => "odd",
        Some(true) => "first",
        Some(false) => "even",
    }
}

fn failed(call: &Call<'_>, verb: &str) -> AutoError {
    AutoError::excel(1004, format!("Unable to {verb} the {} property of the Graphic class", call.member.name))
}

/// The nearest number of whole pixels to `emu`, at least one, in EMU.
fn whole_pixels(emu: f64) -> i64 {
    ((emu / 9_525.0).round() as i64).max(1) * 9_525
}

/// `Contrast`, from 0 to 1, of a VML `gain`.
fn contrast(gain: i64) -> f64 {
    let gain = gain as f64 / VML_ONE as f64;
    if gain <= 1.0 { gain / 2.0 } else { 1.0 - 0.5 / gain }
}

fn gain(contrast: f64) -> i64 {
    let gain = if contrast <= 0.5 { contrast * 2.0 } else { 0.5 / (1.0 - contrast).max(1e-6) };
    ((gain * VML_ONE as f64).round() as i64).min(MOST_GAIN)
}

/// What a dimension of the uncropped image is on paper, in points.
fn uncropped(picture: &HeaderPicture, across: bool) -> Option<f64> {
    let (width, height) = crate::picture_size::picture_facts(&picture.image.bytes)?.size?;
    Some(if across { width } else { height })
}

fn side(member: &str) -> usize {
    ["CropLeft", "CropTop", "CropRight", "CropBottom"].iter().position(|name| *name == member).unwrap_or(0)
}

impl WorkbookAutomation {
    pub(super) fn register_header_pictures(handlers: &mut Handlers<Self>) {
        use InvokeKind::{Get, Put};
        let has = |interface: &str, member: &str| {
            let descriptor = Descriptor::get();
            descriptor.id(interface).is_some_and(|id| descriptor.member(descriptor.default_interface(id), member, Get).is_some())
        };
        for place in crate::print_members::HEADER_PLACES {
            let member = format!("{place}Picture");
            if has("PageSetup", &member) {
                handlers.on("PageSetup", &member, Get, |m, t, c| {
                    no_args(c)?;
                    let at = crate::print_members::HEADER_PLACES.iter()
                        .position(|name| c.member.name.strip_suffix("Picture") == Some(*name)).unwrap_or(0);
                    m.collection(t, "Graphic", ReportItem::HeaderPicture(None, at as u8))
                });
            }
        }
        if !has("Graphic", "Filename") {
            return;
        }
        handlers.on("HeaderFooter", "Picture", Get, |m, t, c| {
            no_args(c)?;
            let ReportItem::HeaderText(first, at) = Self::report_key(t)?.2 else { return Err(geometry::type_mismatch()) };
            m.collection(t, "Graphic", ReportItem::HeaderPicture(Some(first), at))
        });
        for member in [
            "Filename", "Width", "Height", "LockAspectRatio", "CropLeft", "CropTop", "CropRight", "CropBottom", "Brightness", "Contrast",
            "ColorType",
        ] {
            handlers.on("Graphic", member, Get, Self::header_picture_get);
            handlers.on("Graphic", member, Put, Self::header_picture_put);
        }
    }

    /// The place in the file's drawing that `target` stands for.
    fn header_picture_key(target: &ObjectRef) -> Result<String, AutoError> {
        let ReportItem::HeaderPicture(first, at) = Self::report_key(target)?.2 else { return Err(geometry::type_mismatch()) };
        Ok(header_picture_place(pages(first), at >= 3, usize::from(at % 3)))
    }

    fn held_header_picture(&self, target: &ObjectRef) -> Result<Option<HeaderPicture>, AutoError> {
        let place = Self::header_picture_key(target)?;
        self.read_host(target, |session, sheet, _| {
            Ok(session.host().model().definitions().page_setup(sheet).pictures.get(&place).cloned())
        })
    }

    fn header_picture_get(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        no_args(call)?;
        let member = call.member.name.as_str();
        let Some(picture) = self.held_header_picture(target)? else {
            // One that never had an image has nothing to read; one that lost it says so with an empty name.
            let lost = self.runtime().app.emptied_pictures.borrow().contains(&target.key);
            return if member == "Filename" && lost { Ok(AutoValue::text("")) } else { Err(failed(call, "get")) };
        };
        let share = |part: i64| part as f64 / VML_ONE as f64;
        Ok(match member {
            "Filename" => AutoValue::text(picture.file.as_deref().unwrap_or(&picture.title)),
            "Width" => AutoValue::R4((picture.width as f64 / EMU) as f32),
            "Height" => AutoValue::R4((picture.height as f64 / EMU) as f32),
            "LockAspectRatio" => AutoValue::I4(if picture.keeps_shape { -1 } else { 0 }),
            "Brightness" => AutoValue::R4((0.5 + share(picture.black_level)) as f32),
            "Contrast" => AutoValue::R4(contrast(picture.gain) as f32),
            "ColorType" => AutoValue::I4(match (picture.grayscale, picture.bilevel) {
                (_, true) => 3,
                (true, _) => 2,
                _ if (picture.gain, picture.black_level) == (VML_ONE, 0) => 1,
                // Levels of someone's own.
                _ => -2,
            }),
            crop => {
                let side = side(crop);
                let size = uncropped(&picture, side % 2 == 0)
                    .ok_or_else(|| AutoError::not_modelled(format!("{} of this kind of image", call.label()), OWNER))?;
                AutoValue::R4((share(picture.crop[side]) * size) as f32)
            }
        })
    }

    fn header_picture_put(&self, target: &ObjectRef, call: &Call<'_>) -> Reply {
        let [value] = call.args.as_slice() else { return Err(geometry::bad_count()) };
        let (_, sheet, _) = Self::report_key(target)?;
        let place = Self::header_picture_key(target)?;
        let held = self.held_header_picture(target)?;
        let picture = if call.member.name == "Filename" {
            Some(self.header_picture_of(call, value)?).flatten()
        } else {
            let mut picture = held.ok_or_else(|| failed(call, "set"))?;
            Self::change_header_picture(&mut picture, call, value)?;
            Some(picture)
        };
        let emptied = picture.is_none();
        self.print_change(sheet, call.label(), |_| {
            Ok(PageSetupChange { pictures: vec![(place.clone(), picture.clone())], ..Default::default() })
        })?;
        if emptied {
            self.runtime().app.emptied_pictures.borrow_mut().push(target.key.clone());
        }
        Ok(AutoValue::Empty)
    }

    /// The picture in the file that `value` names, in its own size. An empty name takes the picture away.
    fn header_picture_of(&self, call: &Call<'_>, value: &AutoValue) -> Result<Option<HeaderPicture>, AutoError> {
        let path = value.as_text().ok_or_else(geometry::type_mismatch)?;
        if path.is_empty() {
            return Ok(None);
        }
        let bytes = self
            .read_file(&path)
            .ok_or_else(|| AutoError::not_modelled(format!("{} where the macro has no files", call.label()), OWNER))?
            .map_err(|why| match why {
                AutoError::Excel { ref description, .. } if !description.contains("macro level") => failed(call, "set"),
                why => why,
            })?;
        let facts = crate::picture_size::picture_facts(&bytes).ok_or_else(|| failed(call, "set"))?;
        let (width, height) = facts.size
            .ok_or_else(|| AutoError::not_modelled(format!("{} of a file of type {}", call.label(), facts.content_type), OWNER))?;
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        let title = name.rsplit_once('.').map_or(name, |(stem, _)| stem).to_owned();
        let image = PictureMedia {
            part: String::new(), content_type: facts.content_type.into(), size: bytes.len() as u64, bytes: bytes.into(),
        };
        Ok(Some(HeaderPicture {
            file: Some(self.full_path(&path)),
            ..HeaderPicture::new(image, title, (width * EMU).round() as i64, (height * EMU).round() as i64)
        }))
    }

    fn change_header_picture(picture: &mut HeaderPicture, call: &Call<'_>, value: &AutoValue) -> Result<(), AutoError> {
        let member = call.member.name.as_str();
        if member == "LockAspectRatio" {
            picture.keeps_shape = match value {
                AutoValue::Bool(on) => *on,
                value => geometry::integer(value)? != 0,
            };
            return Ok(());
        }
        let number = super::report_draw::number(value)?;
        match member {
            "Width" | "Height" => {
                // The largest that paper has room for is far below this.
                if !(0.0..=100_000.0).contains(&number) {
                    return Err(failed(call, "set"));
                }
                // Excel keeps whole pixels, at least one.
                let size = whole_pixels(number * EMU);
                let (own, other) = if member == "Width" {
                    (&mut picture.width, &mut picture.height)
                } else {
                    (&mut picture.height, &mut picture.width)
                };
                if picture.keeps_shape {
                    *other = whole_pixels(*other as f64 * size as f64 / *own as f64);
                }
                *own = size;
            }
            "Brightness" | "Contrast" => {
                if !(0.0..=1.0).contains(&number) {
                    return Err(failed(call, "set"));
                }
                if member == "Brightness" {
                    picture.black_level = ((number - 0.5) * VML_ONE as f64).round() as i64;
                } else {
                    picture.gain = gain(number);
                }
            }
            "ColorType" => {
                let kind = geometry::integer(value)?;
                if !(1..=4).contains(&kind) {
                    return Err(AutoError::excel(-2147024809, "The specified value is out of range."));
                }
                // Excel answers gray for a washed out picture, and gray keeps the levels it finds.
                (picture.grayscale, picture.bilevel) = (matches!(kind, 2 | 4), kind == 3);
                match kind {
                    4 => (picture.gain, picture.black_level) = WASHED,
                    1 => (picture.gain, picture.black_level) = (VML_ONE, 0),
                    _ => {}
                }
            }
            crop => {
                let side = side(crop);
                let across = side % 2 == 0;
                let size = uncropped(picture, across)
                    .ok_or_else(|| AutoError::not_modelled(format!("{} of this kind of image", call.label()), OWNER))?;
                let part = (number / size * VML_ONE as f64).round() as i64;
                let kept = |crop: &[i64; 4]| VML_ONE - crop[side % 2] - crop[side % 2 + 2];
                let before = kept(&picture.crop).max(1);
                picture.crop[side] = part;
                let after = kept(&picture.crop);
                if after <= 0 {
                    return Err(failed(call, "set"));
                }
                // What stays of the image keeps its scale.
                let own = if across { &mut picture.width } else { &mut picture.height };
                *own = ((*own as f64 * after as f64 / before as f64).round() as i64).max(1);
            }
        }
        Ok(())
    }
}
