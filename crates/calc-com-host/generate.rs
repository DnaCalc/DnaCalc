//! Generate complete interface layouts for 64-bit and 32-bit Windows; ABI facts come only from the shared descriptor.
use crate::descriptor::{Descriptor, InterfaceId, TypeRef};
use std::{collections::BTreeSet, fmt::Write, path::PathBuf};

/// How a parameter is passed. The compiler knows each Windows ABI: a by-value VARIANT, for one, is a hidden
/// pointer on x64 and 16 bytes of the stack on x86.
fn class(ty: &TypeRef) -> &'static str {
    match ty.underlying() {
        TypeRef::Base(base) => match base.as_str() {
            "R4" => "f32",
            "R8" | "DATE" => "f64",
            "CY" => "i64",
            "VARIANT" => "Variant",
            _ => "usize",
        },
        _ => "usize",
    }
}

/// The SysV x86_64 classes: there a Currency is a word like any other.
fn class_sysv(ty: &TypeRef) -> &'static str {
    match class(ty) {
        "i64" => "usize",
        class => class,
    }
}

/// Exact native types for foreign interfaces and generated verification callers. Unlike the
/// thunk register classes, these retain integer widths and every pointer level.
fn native_type(ty: &TypeRef) -> String {
    match ty.underlying() {
        TypeRef::Base(base) => match base.as_str() {
            "HRESULT" => "HRESULT",
            "I4" | "INT" | "ERROR" => "i32",
            "UI4" | "UINT" => "u32",
            "I2" | "BOOL" => "i16",
            "R4" => "f32",
            "R8" | "DATE" => "f64",
            "CY" => "i64",
            "BSTR" => "*const u16",
            "VARIANT" => "VARIANT",
            other => panic!("unsupported native ABI type {other}"), // ubs:ignore - This build-script error must stop generation rather than emit an incorrect COM signature.
        }
        .into(),
        TypeRef::Named(_) => "c_void".into(),
        TypeRef::Pointer(inner) => format!("*mut {}", native_type(&inner)),
        TypeRef::SafeArray(_) => "*mut SAFEARRAY".into(),
        other => panic!("unsupported native ABI type {other:?}"), // ubs:ignore - Build-script-only rejection of a descriptor type without a proven native ABI mapping.
    }
}

fn verification_callers(descriptor: &Descriptor, code: &mut String) {
    let application = descriptor.id("_Application").unwrap();
    for (name, caller) in [
        ("Version", "call_version"),
        ("Hwnd", "call_hwnd"),
        ("ThisCell", "call_this_cell"),
    ] {
        let member = descriptor
            .member(application, name, crate::descriptor::InvokeKind::Get)
            .unwrap();
        let types: Vec<_> = member
            .params
            .iter()
            .map(|p| native_type(&p.type_ref()))
            .collect();
        let parameters = types
            .iter()
            .enumerate()
            .map(|(i, ty)| format!("a{i}: {ty}"))
            .collect::<Vec<_>>()
            .join(",");
        let arguments = (0..types.len())
            .map(|i| format!("a{i}"))
            .collect::<Vec<_>>()
            .join(",");
        if name == "ThisCell" {
            code.push_str("#[cfg(test)]\n");
        }
        writeln!(code, "pub(crate) unsafe fn {caller}(this: *mut c_void, {parameters}) -> HRESULT {{\n\
            let table = unsafe {{ *(this as *const *const *const c_void) }};\n\
            let function: unsafe extern \"system\" fn(*mut c_void, {signature}) -> HRESULT = unsafe {{ std::mem::transmute(*table.add({slot})) }};\n\
            unsafe {{ function(this, {arguments}) }}\n}}", signature=types.join(","), slot=member.slot.unwrap()).unwrap();
    }
}

fn foreign_checks(descriptor: &Descriptor, out_dir: &std::path::Path) {
    let mut checks = String::from("fn check_foreign_parameter_types() {\n");
    let mut coverage = Vec::new();
    for (name, rust) in [
        ("_IDTExtensibility2", "IDTExtensibility2"),
        ("IRibbonExtensibility", "IRibbonExtensibility"),
        ("ICustomTaskPaneConsumer", "ICustomTaskPaneConsumer"),
        ("IRtdServer", "IRtdServer"),
        ("IRTDUpdateEvent", "IRTDUpdateEvent"),
    ] {
        let id = descriptor.id(name).unwrap();
        writeln!(checks, "let _ = |table: &{rust}_Vtbl| {{").unwrap();
        for member in descriptor.members(id) {
            let field = match member.invoke {
                crate::descriptor::InvokeKind::Put | crate::descriptor::InvokeKind::Putref => {
                    format!("Set{}", member.name)
                }
                _ => member.name.clone(),
            };
            let parameters = member
                .params
                .iter()
                .map(|p| native_type(&p.type_ref()))
                .collect::<Vec<_>>()
                .join(",");
            writeln!(checks, "let _: unsafe extern \"system\" fn(*mut c_void{comma}{parameters}) -> {ret} = table.{field};",
                comma=if parameters.is_empty() { "" } else { "," }, ret=native_type(&TypeRef::parse(&member.ret))).unwrap();
            coverage.push(format!(
                "({name:?}, {}, {}),",
                member.slot.unwrap(),
                member.params.len()
            ));
        }
        checks.push_str("};\n");
    }
    checks.push_str("}\n");
    std::fs::write(out_dir.join("foreign_checks.rs"), checks).unwrap();
    std::fs::write(
        out_dir.join("foreign_coverage.rs"),
        format!(
            "const FOREIGN_PARAMETERS: &[(&str, u16, usize)] = &[{}];",
            coverage.join("")
        ),
    )
    .unwrap();
}

pub fn write() {
    for file in [
        "excel.json",
        "excel.direct.json",
        "office.json",
        "addin-designer.json",
        "accessibility.json",
        "reach.json",
    ] {
        println!("cargo:rerun-if-changed=../calc-object-model/descriptor/{file}");
    }
    println!("cargo:rerun-if-changed=../calc-object-model/src/descriptor.rs");
    println!("cargo:rerun-if-changed=generate.rs");
    let descriptor = Descriptor::get();
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut code = String::from("// Generated from calc-object-model/descriptor. Do not edit.\n");
    let mut shapes = BTreeSet::new();
    let mut layouts = Vec::new();
    let mut sysv = String::from("// Generated from calc-object-model/descriptor. Do not edit.\n");
    let mut sysv_shapes = BTreeSet::new();
    let mut sysv_layouts = Vec::new();
    for (id, ty) in descriptor.types() {
        let Some(slots) = descriptor.vtable_slots(id) else {
            continue;
        };
        let members: Option<Vec<_>> = (7..slots)
            .map(|slot| descriptor.member_by_slot(id, slot))
            .collect();
        // Rule 4: a missing inherited layout is never replaced by an ABI-incorrect stub.
        let Some(members) = members else { continue };
        // `Parent` of Office's DocumentProperties and DocumentProperty returns its object directly, not an HRESULT.
        let direct = |member: &crate::descriptor::Member| member.ret == "IDispatch*" && member.params.is_empty();
        let mut entries = vec![
            "query".to_string(),
            "add_ref".into(),
            "release".into(),
            "type_count".into(),
            "type_info".into(),
            "names".into(),
            "invoke".into(),
        ];
        for member in members {
            // A hidden `void _DummyNN()` slot (Excel's _Chart has one at slot 35) takes no
            // arguments, so a thunk that returns an HRESULT is ABI-compatible: the caller never
            // reads the return register of a void function.
            if direct(member) {
                entries.push(format!("direct::<{}>", member.dispid));
                continue;
            }
            assert!(
                member.ret == "HRESULT" || (member.ret == "VOID" && member.params.is_empty()),
                "unsupported ABI return {} in {}",
                member.ret,
                ty.name
            );
            let shape: Vec<_> = member
                .params
                .iter()
                .map(|param| class(&param.type_ref()))
                .collect();
            let key = shape.join("_").to_lowercase();
            shapes.insert(shape);
            entries.push(format!("thunk_{key}::<{}, {}>", id.0, member.slot.unwrap()));
        }
        let sysv_shape = |member: &crate::descriptor::Member| -> Vec<&'static str> {
            member.params.iter().map(|p| class_sysv(&p.type_ref())).collect()
        };
        let sysv_entries: Vec<String> = [
            "query_interface",
            "add_ref",
            "release",
            "get_type_info_count",
            "get_type_info",
            "get_ids_of_names",
            "invoke",
        ]
        .iter()
        .map(|e| format!("{e} as *const () as *const c_void"))
            .chain((7..slots).map(|slot| {
                let member = descriptor.member_by_slot(id, slot).unwrap();
                if direct(member) {
                    return format!("sdirect::<{}> as *const () as *const c_void", member.dispid);
                }
                let shape = sysv_shape(member);
                let key = shape.join("_").to_lowercase();
                sysv_shapes.insert(shape);
                format!("sthunk_{key}::<{}, {}> as *const () as *const c_void", id.0, slot)
            }))
            .collect();
        writeln!(
            sysv,
            "static SVTABLE_{}: SysvTable<{}> = SysvTable([{}]);",
            id.0,
            slots,
            sysv_entries.join(",")
        )
        .unwrap();
        sysv_layouts.push(id);
        writeln!(
            code,
            "static VTABLE_{}: RawVtable<{}> = RawVtable([{}]);",
            id.0,
            slots,
            entries
                .iter()
                .map(|e| format!("{e} as *const () as *const c_void"))
                .collect::<Vec<_>>()
                .join(",")
        )
        .unwrap();
        layouts.push((id, slots));
    }
    for shape in sysv_shapes {
        let key = shape.join("_").to_lowercase();
        let params = shape
            .iter()
            .enumerate()
            .map(|(n, ty)| format!("a{n}: {ty}"))
            .collect::<Vec<_>>()
            .join(",");
        let args = shape
            .iter()
            .enumerate()
            .map(|(n, ty)| match *ty {
                "usize" => format!("Raw::Word(a{n})"),
                "Variant" => format!("Raw::Variant(a{n})"),
                _ => format!("Raw::Word(a{n}.to_bits() as usize)"),
            })
            .collect::<Vec<_>>()
            .join(",");
        writeln!(sysv, "unsafe extern \"C\" fn sthunk_{key}<const I: u32, const S: u16>(this: *mut Wrapper{comma}{params}) -> i32 {{ guard(|| unsafe {{ decode_slot(this, InterfaceId(I), S, &[{args}]) }}) }}", comma=if params.is_empty(){""}else{","}).unwrap();
    }
    sysv.push_str("fn generated_sysv_vtable(id: InterfaceId) -> Option<&'static [*const c_void]> { match id.0 {\n");
    for InterfaceId(id) in &sysv_layouts {
        writeln!(sysv, "{id} => Some(&SVTABLE_{id}.0),").unwrap();
    }
    sysv.push_str("_ => None } }\n");
    std::fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("sysv_vtables.rs"), sysv).unwrap();
    code.push_str("type Variant = ManuallyDrop<VARIANT>;\n");
    for shape in shapes {
        let key = shape.join("_").to_lowercase();
        let params = shape
            .iter()
            .enumerate()
            .map(|(n, ty)| format!("a{n}: {ty}"))
            .collect::<Vec<_>>()
            .join(",");
        let args = shape
            .iter()
            .enumerate()
            .map(|(n, ty)| match *ty {
                "usize" | "i64" => format!("a{n} as u64"),
                "Variant" => format!("&raw const a{n} as usize as u64"),
                _ => format!("u64::from(a{n}.to_bits())"),
            })
            .collect::<Vec<_>>()
            .join(",");
        writeln!(code, "unsafe extern \"system\" fn thunk_{key}<const I: u32, const S: u16>(this: *mut Wrapper{comma}{params}) -> HRESULT {{ abi(|| unsafe {{ decode_slot(this, InterfaceId(I), S, &[{args}]) }}) }}", comma=if params.is_empty(){""}else{","}).unwrap();
    }
    code.push_str(
        "fn generated_vtable(id: InterfaceId) -> Option<&'static [*const c_void]> { match id.0 {\n",
    );
    for (InterfaceId(id), _) in &layouts {
        writeln!(code, "{id} => Some(&VTABLE_{id}.0),").unwrap();
    }
    code.push_str("_ => None } }\n");
    verification_callers(descriptor, &mut code);
    foreign_checks(descriptor, &out_dir);
    // The public run_early control must drive the generated slot with the caller's real
    // by-value VARIANT ABI. Derive its argument count and slot from that same descriptor.
    let application = descriptor.id("_Application").unwrap();
    let run = descriptor
        .member(application, "Run", crate::descriptor::InvokeKind::Method)
        .unwrap();
    assert!(run.arguments().all(|p| p.ty == "VARIANT"));
    assert_eq!(run.retval().unwrap().ty, "VARIANT*");
    let count = run.arguments().count();
    let signature = std::iter::repeat_n("std::mem::ManuallyDrop<VARIANT>", count)
        .collect::<Vec<_>>()
        .join(",");
    let args = (0..count)
        .map(|i| {
            format!(
                "std::mem::ManuallyDrop::new(std::ptr::read({}))",
                if i == 0 { "macro_value" } else { "missing" }
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    writeln!(code, "pub(crate) unsafe fn call_run(this: *mut c_void, macro_value: &VARIANT, missing: &VARIANT, output: *mut VARIANT) -> HRESULT {{\nlet table = unsafe {{ *(this as *const *const *const c_void) }};\nlet function: unsafe extern \"system\" fn(*mut c_void, {signature}, *mut VARIANT) -> HRESULT = unsafe {{ std::mem::transmute(*table.add({slot})) }};\nunsafe {{ function(this, {args}, output) }}\n}}", slot=run.slot.unwrap()).unwrap();
    std::fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("vtables.rs"),
        code,
    )
    .unwrap();
    let manifest = layouts
        .iter()
        .map(|(id, slots)| format!("({}, {}),", id.0, slots))
        .collect::<String>();
    std::fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("layouts.rs"),
        format!("pub const GENERATED_LAYOUTS: &[(u32, u16)] = &[{manifest}];\n"),
    )
    .unwrap();
}
