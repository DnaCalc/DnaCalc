//! Private, in-memory Automation type information generated from the one descriptor.
//! No file is saved and no library is registered. The cache belongs to the caller's STA.
//!
//! In memory each interface is in a library with the name and id of the one it comes from, Excel's or Office's: NetOffice looks at
//! that id to choose its class for an object. A reference from one library to another is an IDispatch there.
use crate::{runtime::guid, values::status};
use calc_object_model::{
    AutoError, Descriptor, InterfaceId, InvokeKind, ParamFlag,
    descriptor::{TypeKind, TypeRef},
};
use std::{cell::RefCell, collections::HashMap, mem::ManuallyDrop, ptr};
use windows::{
    Win32::System::{Com::*, Ole::*, Variant::*},
    core::{GUID, Interface, PCWSTR},
};

const SYSTEM: SYSKIND = if cfg!(target_pointer_width = "32") { SYS_WIN32 } else { SYS_WIN64 };

struct Types {
    _libraries: Vec<ICreateTypeLib2>,
    interfaces: HashMap<InterfaceId, ITypeInfo>,
}
// Never let go: a thread ends after it has left COM.
thread_local! { static TYPES: ManuallyDrop<RefCell<Option<Result<Types, AutoError>>>> = const { ManuallyDrop::new(RefCell::new(None)) }; }
pub(crate) fn get(id: InterfaceId) -> Result<ITypeInfo, AutoError> {
    TYPES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.is_none() {
            *cache = Some(build(None));
        }
        match cache.as_ref().unwrap() {
            Ok(types) => types.interfaces.get(&id).cloned().ok_or(AutoError::Status(
                windows::Win32::Foundation::DISP_E_BADINDEX.0,
            )),
            Err(error) => Err(error.clone()),
        }
    })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
/// The file type library's interface id for a descriptor interface: Excel's id with a fixed mask,
/// so DNA Calc's saved library never repeats an Excel interface id (and no key of Excel's is shadowed).
pub(crate) fn own_iid(excel: GUID) -> GUID {
    const MASK: u128 = 0x6d3a_c41f_9e27_4b08_a15c_72f0_d8e3_b694;
    GUID::from_u128(excel.to_u128() ^ MASK)
}

/// What a saved library is: its file and its library and class ids.
struct Saved<'a> {
    file: &'a [u16],
    libid: GUID,
    clsid: GUID,
}

fn build(saved: Option<&Saved>) -> Result<Types, AutoError> {
    unsafe {
        let descriptor = Descriptor::get();
        let mut libraries: Vec<(String, ICreateTypeLib2)> = Vec::new();
        if let Some(saved) = saved {
            let library = CreateTypeLib2(SYSTEM, PCWSTR(saved.file.as_ptr())).map_err(status)?;
            library
                .SetName(windows::core::w!("DnaCalcObjects"))
                .map_err(status)?;
            library.SetGuid(&saved.libid).map_err(status)?;
            library.SetVersion(1, 0).map_err(status)?;
            library
                .SetDocString(windows::core::w!("DNA Calc Object Library"))
                .map_err(status)?;
            libraries.push((String::new(), library));
        }
        // The dispinterfaces of a compiled library derive from the IDispatch of OLE's own library, which comtypes checks.
        const STDOLE: GUID = GUID::from_u128(0x00020430_0000_0000_c000_000000000046);
        let dispatch = LoadRegTypeLib(&STDOLE, 2, 0, 0).and_then(|library| library.GetTypeInfoOfGuid(&IDispatch::IID)).ok();
        let mut creates = HashMap::new();
        let mut interfaces = HashMap::new();
        let mut used = std::collections::HashSet::from([".dnacalcobjects".to_owned(), ".dnacalcapplication".to_owned()]);
        for (id, ty) in descriptor
            .types()
            .filter(|(_, ty)| ty.kind != TypeKind::Coclass)
        {
            let from = descriptor.library(id);
            let at = if saved.is_some() { "" } else { &from.name };
            let library = match libraries.iter().find(|(name, _)| name == at) {
                Some((_, library)) => library.clone(),
                None => {
                    let library = CreateTypeLib2(SYSTEM, PCWSTR(wide(&format!("{at}.tlb")).as_ptr())).map_err(status)?;
                    library.SetName(PCWSTR(wide(at).as_ptr())).map_err(status)?;
                    library.SetGuid(&windows::Win32::System::Com::CLSIDFromString(PCWSTR(wide(&from.guid).as_ptr())).map_err(status)?).map_err(status)?;
                    let mut version = from.version.split('.').map(|part| part.parse().unwrap_or(0));
                    library.SetVersion(version.next().unwrap_or(1), version.next().unwrap_or(0)).map_err(status)?;
                    libraries.push((at.to_owned(), library.clone()));
                    library
                }
            };
            // A type library's names are unique case-insensitively; MSForms repeats Excel's Font, Page and Pages,
            // so a repeat is named after its library (MSForms_Font): CreateTypeInfo fails with
            // TYPE_E_NAMECONFLICT (0x8002802d) otherwise, and with it every type lookup and --register-com.
            let unique = if used.insert(format!("{at}.{}", ty.name.to_lowercase())) {
                ty.name.clone()
            } else {
                let library: String = from.name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                let name = format!("{library}_{}", ty.name);
                used.insert(format!("{at}.{}", name.to_lowercase()));
                name
            };
            let name = wide(&unique);
            let create = library
                .CreateTypeInfo(PCWSTR(name.as_ptr()), TKIND_DISPATCH)
                .map_err(status)?;
            create
                .SetGuid(&if saved.is_some() { own_iid(guid(id)) } else { guid(id) })
                .map_err(status)?;
            create
                .SetTypeFlags(TYPEFLAG_FDISPATCHABLE.0 as u32)
                .map_err(status)?;
            if let Some(dispatch) = &dispatch {
                let mut href = 0u32;
                create.AddRefTypeInfo(dispatch, &mut href).map_err(status)?;
                create.AddImplType(0, href).map_err(status)?;
            }
            interfaces.insert(id, create.cast::<ITypeInfo>().map_err(status)?);
            creates.insert(id, create);
        }
        for (id, create) in &creates {
            let near: HashMap<_, _> = interfaces
                .iter()
                .filter(|(other, _)| saved.is_some() || descriptor.library(**other).guid == descriptor.library(*id).guid)
                .map(|(other, info)| (*other, info.clone()))
                .collect();
            let interfaces = &near;
            for (index, member) in descriptor.members(*id).into_iter().enumerate() {
                add_member(create, *id, index as u32, member, interfaces)?;
            }
            if let Err(why) = create.LayOut() {
                let name = &descriptor.ty(*id).name;
                eprintln!("type information for {name} did not lay out: {why}");
                // Diagnose: lay out each DISPID's functions alone in a scratch library.
                let mut groups: std::collections::BTreeMap<i32, Vec<&calc_object_model::Member>> =
                    Default::default();
                for member in descriptor.members(*id) {
                    groups.entry(member.dispid).or_default().push(member);
                }
                for (dispid, members) in groups {
                    let scratch = CreateTypeLib2(SYSTEM, windows::core::w!("Scratch.tlb")).map_err(status)?;
                    let probe = scratch
                        .CreateTypeInfo(windows::core::w!("Probe"), TKIND_DISPATCH)
                        .map_err(status)?;
                    for (index, member) in members.iter().enumerate() {
                        add_member(&probe, *id, index as u32, member, interfaces)?;
                    }
                    if let Err(why) = probe.LayOut() {
                        let kinds: Vec<_> = members.iter().map(|m| format!("{}:{:?}/{}", m.name, m.invoke, m.params.len())).collect();
                        eprintln!("  dispid {dispid:#x} {kinds:?}: {why}");
                    }
                }
                return Err(status(why));
            }
        }
        if let (Some(saved), Some((_, library))) = (saved, libraries.first()) {
            // The coclass a client creates: DnaCalc.Application, whose default interface is
            // the Application dispinterface.
            // Excel's descriptor names the dispatch interface `_Application`; `Application` is its coclass.
            let application = Descriptor::get().id("_Application").ok_or(AutoError::Status(
                windows::Win32::Foundation::DISP_E_BADINDEX.0,
            ))?;
            let default = interfaces.get(&application).ok_or(AutoError::Status(
                windows::Win32::Foundation::DISP_E_BADINDEX.0,
            ))?;
            let class = library
                .CreateTypeInfo(windows::core::w!("DnaCalcApplication"), TKIND_COCLASS)
                .map_err(status)?;
            class.SetGuid(&saved.clsid).map_err(status)?;
            class
                .SetTypeFlags((TYPEFLAG_FCANCREATE.0 | TYPEFLAG_FAPPOBJECT.0) as u32)
                .map_err(status)?;
            let mut href = 0u32;
            class.AddRefTypeInfo(default, &mut href).map_err(status)?;
            class.AddImplType(0, href).map_err(status)?;
            class
                .SetImplTypeFlags(0, IMPLTYPEFLAG_FDEFAULT)
                .map_err(status)?;
            class.LayOut().map_err(status)?;
            library.SaveAllChanges().map_err(status)?;
        }
        Ok(Types {
            _libraries: libraries.into_iter().map(|(_, library)| library).collect(),
            interfaces,
        })
    }
}

/// The library id of DNA Calc's own type library.
pub const LIBID: GUID = GUID::from_u128(calc_identity::guid(calc_identity::THIS.com.libid));

fn braced(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1, g.data2, g.data3, g.data4[0], g.data4[1], g.data4[2], g.data4[3], g.data4[4],
        g.data4[5], g.data4[6], g.data4[7]
    )
}

/// The class id and library id DNA Calc registers, as `{XXXXXXXX-...}` text: the registration
/// code compares them with its own constants before it writes a key.
pub fn identity() -> (String, String) {
    (braced(&crate::automation::APPLICATION_CLSID), braced(&LIBID))
}

/// Writes DNA Calc's own type library (own library id and interface ids, the Application
/// coclass) to `path`, for registration (`--register-com`). It is built from the same
/// descriptor as the in-memory type information; Excel's interface ids are masked, never reused.
pub fn write_type_library(path: &std::path::Path) -> Result<(), String> {
    let (libid, clsid) = (&LIBID, &crate::automation::APPLICATION_CLSID);
    use std::os::windows::ffi::OsStrExt;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    build(Some(&Saved {
        file: &file,
        libid: *libid,
        clsid: *clsid,
    }))
    .map(|_| ())
    .map_err(|e| e.description())
}

/// Add one member's FUNCDESC and names (the dispatch view of the descriptor member).
unsafe fn add_member(
    create: &ICreateTypeInfo,
    owner: InterfaceId,
    index: u32,
    member: &calc_object_model::Member,
    interfaces: &HashMap<InterfaceId, ITypeInfo>,
) -> Result<(), AutoError> {
    unsafe {
        let mut arena = Vec::new();
        let mut defaults = Vec::new();
        let mut params = Vec::new();
        // IDispatch exposes the dispatch view: lcid and retval are removed from the
        // parameter list and retval becomes the return type (the dual ABI remains
        // in the descriptor and generated vtable). This is MIDL's dual conversion.
        for param in member.arguments() {
            let mut flags = 0;
            for (flag, value) in [
                (ParamFlag::In, PARAMFLAG_FIN),
                (ParamFlag::Out, PARAMFLAG_FOUT),
                (ParamFlag::Lcid, PARAMFLAG_FLCID),
                (ParamFlag::Retval, PARAMFLAG_FRETVAL),
                (ParamFlag::Optional, PARAMFLAG_FOPT),
                (ParamFlag::Hasdefault, PARAMFLAG_FHASDEFAULT),
            ] {
                if param.has(flag) {
                    flags |= value.0;
                }
            }
            let mut default = ptr::null_mut();
            if let Some(value) = &param.default {
                let value = if let Some(n) = value.as_i64() {
                    VARIANT::from(n as i32)
                } else if let Some(v) = value.as_bool() {
                    VARIANT::from(v)
                } else if let Some(v) = value.as_f64() {
                    VARIANT::from(v)
                } else if let Some(v) = value.as_str() {
                    VARIANT::from(v)
                } else {
                    VARIANT::default()
                };
                let mut held = Box::new(PARAMDESCEX {
                    cBytes: size_of::<PARAMDESCEX>() as u32,
                    varDefaultValue: value,
                });
                default = &mut *held;
                defaults.push(held);
            }
            params.push(ELEMDESC {
                tdesc: describe(&param.type_ref(), create, interfaces, &mut arena)?,
                Anonymous: ELEMDESC_0 {
                    paramdesc: PARAMDESC {
                        pparamdescex: default,
                        wParamFlags: PARAMFLAGS(flags),
                    },
                },
            });
        }
        let function = FUNCDESC {
            memid: member.dispid,
            lprgelemdescParam: params.as_mut_ptr(),
            funckind: FUNC_DISPATCH,
            invkind: match member.invoke {
                InvokeKind::Get => INVOKE_PROPERTYGET,
                InvokeKind::Put => INVOKE_PROPERTYPUT,
                InvokeKind::Putref => INVOKE_PROPERTYPUTREF,
                InvokeKind::Method => INVOKE_FUNC,
            },
            callconv: CC_STDCALL,
            cParams: params.len() as i16,
            cParamsOpt: if member.vararg {
                -1
            } else {
                member.optional_count as i16
            },
            oVft: 0,
            elemdescFunc: ELEMDESC {
                tdesc: describe(&dispatch_return(member), create, interfaces, &mut arena)?,
                ..Default::default()
            },
            wFuncFlags: FUNCFLAGS(
                if member.hidden { FUNCFLAG_FHIDDEN.0 } else { 0 }
                    | if member.restricted {
                        FUNCFLAG_FRESTRICTED.0
                    } else {
                        0
                    },
            ),
            ..Default::default()
        };
        create
            .AddFuncDesc(index, &function)
            .map_err(status)?;
        // Excel's library leaves some property-put arguments unnamed; LayOut requires a put's
        // arguments to carry its get's names, so a missing name is taken from that get.
        let getter = Descriptor::get()
            .member_by_dispid(owner, member.dispid, InvokeKind::Get)
            .filter(|_| matches!(member.invoke, InvokeKind::Put | InvokeKind::Putref));
        let strings: Vec<_> = std::iter::once(member.name.clone())
            .chain(member.arguments().enumerate().map(|(i, p)| {
                p.name
                    .clone()
                    .or_else(|| getter.and_then(|g| g.arguments().nth(i)).and_then(|g| g.name.clone()))
                    .unwrap_or_else(|| "value".into())
            }))
            .map(|name| wide(&name))
            .collect();
        let names: Vec<_> = strings.iter().map(|s| PCWSTR(s.as_ptr())).collect();
        // Property-put's last parameter is the assigned value and has no published name.
        let named = if matches!(member.invoke, InvokeKind::Put | InvokeKind::Putref) {
            names.len().saturating_sub(1)
        } else {
            names.len()
        };
        create
            .SetFuncAndParamNames(index, &names[..named])
            .map_err(status)?;
            Ok(())
    }
}

fn dispatch_return(member: &calc_object_model::Member) -> TypeRef {
    if let Some(retval) = member.retval() {
        match retval.type_ref().underlying() {
            TypeRef::Pointer(inner) => *inner,
            other => other,
        }
    } else if member.ret == "HRESULT" {
        TypeRef::Base("VOID".into())
    } else {
        TypeRef::parse(&member.ret)
    }
}

fn describe(
    ty: &TypeRef,
    create: &ICreateTypeInfo,
    interfaces: &HashMap<InterfaceId, ITypeInfo>,
    arena: &mut Vec<Box<TYPEDESC>>,
) -> Result<TYPEDESC, AutoError> {
    let ty = ty.underlying();
    let array = matches!(ty, TypeRef::SafeArray(_));
    let vt = match ty {
        TypeRef::Base(base) => match base.as_str() {
            "VARIANT" => VT_VARIANT,
            "BSTR" => VT_BSTR,
            "BOOL" => VT_BOOL,
            "I1" => VT_I1,
            "I2" => VT_I2,
            "I4" => VT_I4,
            "INT" => VT_INT,
            "I8" => VT_I8,
            "UI1" => VT_UI1,
            "UI2" => VT_UI2,
            "UI4" => VT_UI4,
            "UI8" => VT_UI8,
            "UINT" => VT_UINT,
            "R4" => VT_R4,
            "R8" => VT_R8,
            "DATE" => VT_DATE,
            "CY" => VT_CY,
            "ERROR" => VT_ERROR,
            "HRESULT" => VT_HRESULT,
            "VOID" => VT_VOID,
            "DECIMAL" => VT_DECIMAL,
            _ => VT_VARIANT,
        },
        TypeRef::Pointer(inner) | TypeRef::SafeArray(inner) => {
            let mut child = Box::new(describe(&inner, create, interfaces, arena)?);
            if !array && matches!(child.vt, VT_DISPATCH | VT_UNKNOWN) && matches!(&*inner, TypeRef::Named(_)) {
                return Ok(*child);
            }
            let pointer = &mut *child as *mut TYPEDESC;
            arena.push(child);
            return Ok(TYPEDESC {
                vt: if array { VT_SAFEARRAY } else { VT_PTR },
                Anonymous: TYPEDESC_0 { lptdesc: pointer },
            });
        }
        TypeRef::Named(name) => {
            if let Some(info) = Descriptor::get()
                .id(&name)
                .and_then(|id| interfaces.get(&Descriptor::get().default_interface(id)))
            {
                let mut href = 0u32;
                unsafe { create.AddRefTypeInfo(info, &mut href) }.map_err(status)?;
                return Ok(TYPEDESC {
                    vt: VT_USERDEFINED,
                    Anonymous: TYPEDESC_0 { hreftype: href },
                });
            }
            if name == "IUnknown" {
                VT_UNKNOWN
            } else {
                VT_DISPATCH
            }
        }
        _ => VT_VARIANT,
    };
    Ok(TYPEDESC {
        vt,
        ..Default::default()
    })
}
#[cfg(test)]
mod tests {
    /// Native-only: builds the type information through oleaut32. Libraries repeat type names (MSForms'
    /// Font, Page and Pages beside Excel's); the one DNA Calc library still builds, in memory and as a file.
    #[test]
    fn the_type_library_builds_in_memory_and_as_a_file_although_libraries_repeat_type_names() {
        let descriptor = calc_object_model::Descriptor::get();
        let (dispatch, _) = descriptor.types().find(|(_, t)| t.name == "_Application" || t.name == "Application" && t.kind != super::TypeKind::Coclass).expect("a dispatch Application type");
        super::get(dispatch).expect("in-memory type information");
        for (name, library) in [("Range", "Excel"), ("_CustomTaskPane", "Office")] {
            let info = super::get(descriptor.id(name).unwrap()).unwrap();
            let (mut containing, mut index) = (None, 0);
            let mut named = windows::core::BSTR::new();
            let id = unsafe {
                info.GetContainingTypeLib(&mut containing, &mut index).unwrap();
                let containing = containing.unwrap();
                containing.GetDocumentation(-1, Some(&mut named), None, std::ptr::null_mut(), None).unwrap();
                let attributes = containing.GetLibAttr().unwrap();
                let id = (*attributes).guid;
                containing.ReleaseTLibAttr(attributes);
                id
            };
            let expected = descriptor.library(descriptor.id(name).unwrap());
            assert_eq!((named.to_string().as_str(), super::braced(&id)), (library, expected.guid.clone()));
        }
        let file = std::env::temp_dir().join(format!("calc-com-host-typeinfo-{}.tlb", std::process::id()));
        super::write_type_library(&file).expect("the registration type library");
        assert!(std::fs::metadata(&file).unwrap().len() > 0);
        let _ = std::fs::remove_file(&file);
    }
}
