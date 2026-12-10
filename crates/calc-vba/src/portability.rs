//! Joins DnaCalc's object-model descriptor needs and host provisions with CalcVBA's static
//! portability analysis (dc-4hzu2, docs/design/PORTABLE_EXECUTION.md sections 1.3, 2.2, 8.1).

use calc_object_model::{
    descriptor::Need,
    policy::Provision,
};
use calcvba_symbol::portability::Support;

/// One object-model descriptor member referenced by the project that declares host needs or
/// execution-policy reach.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ObjectModelNeed {
    /// Descriptor key (`Interface.Member (Invoke)`).
    pub member: String,
    /// Host facilities required by this member (`descriptor/needs.json`).
    pub needs: Vec<&'static str>,
    /// Execution-policy capabilities declared for this member (`descriptor/reach.json`).
    pub reach: Vec<&'static str>,
    /// Worst provision across `needs` on the target host (or `native` when `needs` is empty).
    pub verdict: Support,
}

/// Maps a host-profile [`Provision`] onto CalcVBA's [`Support`] scale.
pub const fn provision_to_support(provision: Provision) -> Support {
    match provision {
        Provision::Native => Support::Native,
        Provision::Model => Support::Model,
        Provision::Host => Support::Host,
        Provision::Shim => Support::Shim,
        Provision::Replace => Support::Replace,
        Provision::Mediated => Support::Mediated,
        Provision::Reject => Support::Reject,
    }
}

pub(crate) fn host_need_for_vba_feature(feature: &str) -> Option<Need> {
    match feature {
        "MsgBox" | "InputBox" => Some(Need::Dialog),
        "Shell" => Some(Need::Process),
        "SendKeys" | "AppActivate" => Some(Need::Keys),
        "Environ" | "Environ/$" => Some(Need::Environment),
        "GetSetting" | "SaveSetting" | "DeleteSetting" | "GetAllSettings" => Some(Need::Settings),
        "Unload" => Some(Need::Forms),
        _ => None,
    }
}

fn remap_support(
    feature: &str,
    support: Support,
    provision: &dyn Fn(Need) -> Provision,
) -> Support {
    if matches!(feature, "Declare" | "Native reference") && support == Support::Native {
        return provision_to_support(provision(Need::NativeLibrary));
    }
    host_need_for_vba_feature(feature)
        .map_or(support, |need| provision_to_support(provision(need)))
}

/// Applies host-profile provisions to source findings whose host support depends on the embedding
/// (for example `MsgBox` on `server` vs desktop Linux).
pub(crate) fn remap_report_findings(
    report: &mut calcvba_symbol::portability::Report,
    provision: &dyn Fn(Need) -> Provision,
) {
    use calcvba_symbol::portability::{Verdict, verdict_for_support};
    for finding in &mut report.findings {
        finding.verdict = remap_support(&finding.feature, finding.verdict, provision);
    }
    report.verdict = report.findings.iter().fold(Verdict::Portable, |acc, f| {
        acc.max(verdict_for_support(f.verdict))
    });
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use native::join_descriptor_effects;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{ObjectModelNeed, provision_to_support, remap_report_findings, remap_support};
    use calc_object_model::{
        descriptor::{Descriptor, Guid, InvokeKind, Member, Need, TypeInfo},
        policy::Provision,
    };
    use calcvba_bundle::{ExportTarget, NativeImplId};
    use calcvba_com::TypeLibMemberInvokeKind;
    use calcvba_oxir::{
        OxProgram, OxTerminator,
        com::{ComInterface, ComMethodRef},
        inst::OxInst,
        value::OxNativeCallee,
    };
    use calcvba_symbol::portability::{
        EntryStatus, PortabilityEffect, Report, Support, Verdict, verdict_for_support,
    };
    use std::collections::{BTreeMap, BTreeSet};

    const DYNAMIC_ACTIVATION_ARGUMENTS: &str = "dynamic activation pathname or server";

    #[derive(Default)]
    struct Block {
        successors: Vec<usize>,
        calls: Vec<usize>,
        may: BTreeSet<PortabilityEffect>,
        must: BTreeSet<PortabilityEffect>,
        unknown: bool,
    }

    struct Procedure {
        entry: usize,
        blocks: Vec<Block>,
        dynamic_control: bool,
        base_unknown: bool,
    }

    #[derive(Default, PartialEq, Eq)]
    struct Solved {
        may: BTreeSet<PortabilityEffect>,
        must: BTreeSet<PortabilityEffect>,
        unknown: bool,
    }

    fn resolve_descriptor_member(
        program: &OxProgram,
        method: ComMethodRef,
    ) -> Option<(&'static TypeInfo, &'static Member)> {
        let ComInterface::Com(iface) = program.com_interfaces.get(method.iface.0)? else {
            return None;
        };
        let member_meta = program.com_method(method)?;
        let descriptor = Descriptor::get();
        let guid = iface.iid.map(|iid| Guid {
            data1: iid.data1,
            data2: iid.data2,
            data3: iid.data3,
            data4: iid.data4,
        });
        let global_guid = Guid::parse(crate::descriptor::GLOBAL_GUID_TEXT);
        let iface_id = if guid.is_some() && guid == global_guid {
            descriptor.default_interface(descriptor.id("Application")?)
        } else {
            guid.and_then(|guid| descriptor.by_guid(&guid))
                .or_else(|| descriptor.id(&iface.name).map(|id| descriptor.default_interface(id)))?
        };
        let invoke = match member_meta.invoke_kind {
            TypeLibMemberInvokeKind::Method => InvokeKind::Method,
            TypeLibMemberInvokeKind::PropertyGet => InvokeKind::Get,
            TypeLibMemberInvokeKind::PropertyPut => InvokeKind::Put,
            TypeLibMemberInvokeKind::PropertyPutRef => InvokeKind::Putref,
        };
        let dispid = member_meta.token;
        let lookup = |kind| {
            descriptor
                .member_by_dispid(iface_id, dispid, kind)
                .or_else(|| descriptor.member(iface_id, &member_meta.name, kind))
        };
        let member = lookup(invoke).or_else(|| match invoke {
            InvokeKind::Get => lookup(InvokeKind::Method),
            InvokeKind::Method => lookup(InvokeKind::Get),
            InvokeKind::Putref => lookup(InvokeKind::Put),
            InvokeKind::Put => lookup(InvokeKind::Putref),
        })?;
        Some((descriptor.ty(iface_id), member))
    }

    fn is_dynamic_descriptor_member(ty: &TypeInfo, member: &Member) -> bool {
        let name = member.name.as_str();
        if ty.name.eq_ignore_ascii_case("_Application") {
            name.eq_ignore_ascii_case("Run")
                || name.eq_ignore_ascii_case("Evaluate")
                || name.eq_ignore_ascii_case("_Evaluate")
                || name.eq_ignore_ascii_case("ExecuteExcel4Macro")
        } else if ty.name.eq_ignore_ascii_case("_Worksheet") || ty.name.eq_ignore_ascii_case("_Chart")
        {
            name.eq_ignore_ascii_case("Evaluate") || name.eq_ignore_ascii_case("_Evaluate")
        } else {
            false
        }
    }

    fn remap_vba_effect(
        effect: &mut PortabilityEffect,
        provision: &dyn Fn(Need) -> Provision,
    ) {
        effect.verdict = remap_support(&effect.feature, effect.verdict, provision);
    }

    fn resolve_import(
        programs: &[&OxProgram],
        offsets: &[usize],
        import: &calcvba_bundle::BundleImport,
    ) -> Option<usize> {
        let (unit, program) = programs
            .iter()
            .enumerate()
            .find(|(_, program)| program.unit_name.eq_ignore_ascii_case(&import.unit))?;
        let export = program
            .exports
            .iter()
            .find(|export| export.token.matches(&import.token))?;
        match export.target {
            ExportTarget::Proc(index) if index < program.funcs.len() => {
                Some(offsets[unit] + index)
            }
            _ => None,
        }
    }

    fn reachable(procedure: &Procedure) -> Vec<usize> {
        if procedure.entry >= procedure.blocks.len() {
            return Vec::new();
        }
        if procedure.dynamic_control {
            return (0..procedure.blocks.len()).collect();
        }
        let mut seen = vec![false; procedure.blocks.len()];
        let mut pending = vec![procedure.entry];
        while let Some(block) = pending.pop() {
            if !seen[block] {
                seen[block] = true;
                pending.extend(&procedure.blocks[block].successors);
            }
        }
        seen.into_iter()
            .enumerate()
            .filter_map(|(index, seen)| seen.then_some(index))
            .collect()
    }

    fn summarize(procedure: &Procedure, reachable: &[usize], callees: &[Solved]) -> Solved {
        let mut result = Solved {
            may: BTreeSet::new(),
            must: BTreeSet::new(),
            unknown: procedure.base_unknown,
        };
        if reachable.is_empty() {
            result.unknown = true;
            return result;
        }
        let mut local_must = vec![BTreeSet::new(); procedure.blocks.len()];
        for &index in reachable {
            let block = &procedure.blocks[index];
            result.may.extend(block.may.iter().cloned());
            result.unknown |= block.unknown;
            local_must[index].extend(block.must.iter().cloned());
            for &callee in &block.calls {
                let effects = &callees[callee];
                result.may.extend(effects.may.iter().cloned());
                result.unknown |= effects.unknown;
                local_must[index].extend(effects.must.iter().cloned());
            }
        }
        if procedure.dynamic_control {
            return result;
        }

        let mut must = local_must.clone();
        loop {
            let mut changed = false;
            for &index in reachable.iter().rev() {
                let mut next = local_must[index].clone();
                let successors = &procedure.blocks[index].successors;
                if let Some((&first, rest)) = successors.split_first() {
                    next.extend(
                        must[first]
                            .iter()
                            .filter(|effect| {
                                rest.iter().all(|&target| must[target].contains(*effect))
                            })
                            .cloned(),
                    );
                }
                if must[index] != next {
                    must[index] = next;
                    changed = true;
                }
            }
            if !changed {
                result.must = std::mem::take(&mut must[procedure.entry]);
                return result;
            }
        }
    }

    fn solve(procedures: Vec<Procedure>) -> Vec<Solved> {
        let reachable: Vec<_> = procedures.iter().map(reachable).collect();
        let mut caller_lists = vec![Vec::new(); procedures.len()];
        for (caller, procedure) in procedures.iter().enumerate() {
            for &block in &reachable[caller] {
                for &callee in &procedure.blocks[block].calls {
                    caller_lists[callee].push(caller);
                }
            }
        }
        let mut pending: Vec<_> = (0..procedures.len()).collect();
        let mut queued = vec![true; procedures.len()];
        let mut effects: Vec<_> = procedures.iter().map(|_| Solved::default()).collect();
        while let Some(index) = pending.pop() {
            queued[index] = false;
            let next = summarize(&procedures[index], &reachable[index], &effects);
            if next != effects[index] {
                effects[index] = next;
                for &caller in &caller_lists[index] {
                    if !std::mem::replace(&mut queued[caller], true) {
                        pending.push(caller);
                    }
                }
            }
        }
        effects
    }

    /// Joins DnaCalc's descriptor needs overlay and `HostProfile` provisions into CalcVBA's
    /// bound-procedure report.
    pub(crate) fn join_descriptor_effects(
        programs: &[&OxProgram],
        report: &mut Report,
        vba_effects: &mut Report,
        provision: &dyn Fn(Need) -> Provision,
    ) -> Vec<ObjectModelNeed> {
        remap_report_findings(report, provision);

        // Procedures that CalcVBA flagged with a dynamic ProgID or dynamic activation argument.
        let mut dynamic_activation_procs: BTreeSet<(String, String)> = BTreeSet::new();
        for finding in &vba_effects.findings {
            if matches!(
                finding.detail.as_deref(),
                Some("dynamic or omitted ProgID" | DYNAMIC_ACTIVATION_ARGUMENTS)
            ) && let (Some(module), Some(procedure)) = (&finding.module, &finding.procedure)
            {
                dynamic_activation_procs.insert((
                    module.to_ascii_lowercase(),
                    procedure.to_ascii_lowercase(),
                ));
            }
        }

        let offsets: Vec<_> = programs
            .iter()
            .scan(0, |next, unit| {
                let offset = *next;
                *next += unit.funcs.len();
                Some(offset)
            })
            .collect();

        let mut object_model_needs: BTreeMap<String, ObjectModelNeed> = BTreeMap::new();
        let mut graph = Vec::new();
        let mut proc_index = 0usize;

        for (unit, program) in programs.iter().enumerate() {
            for func in &program.funcs {
                let proc_effects = vba_effects.procedures.get(proc_index);
                let base_unknown = proc_effects.is_some_and(|entry| {
                    dynamic_activation_procs.contains(&(
                        entry.module.to_ascii_lowercase(),
                        entry.procedure.to_ascii_lowercase(),
                    ))
                });
                proc_index += 1;

                let mut procedure = Procedure {
                    entry: func.entry.0,
                    blocks: Vec::with_capacity(func.blocks.len()),
                    dynamic_control: false,
                    base_unknown,
                };
                let gosub_returns: Vec<_> = func
                    .blocks
                    .iter()
                    .filter_map(|block| match &block.terminator {
                        OxTerminator::GoSub { ret, .. } => Some(ret.0),
                        _ => None,
                    })
                    .collect();

                for block in &func.blocks {
                    let mut footprint = Block::default();
                    match &block.terminator {
                        OxTerminator::Jump(target) => footprint.successors.push(target.0),
                        OxTerminator::Branch {
                            cond,
                            then_blk,
                            else_blk,
                        } => match cond {
                            calcvba_oxir::value::OxOperand::Const(
                                calcvba_oxir::value::OxConst::Bool(true),
                            ) => footprint.successors.push(then_blk.0),
                            calcvba_oxir::value::OxOperand::Const(
                                calcvba_oxir::value::OxConst::Bool(false),
                            ) => footprint.successors.push(else_blk.0),
                            _ => footprint.successors.extend([then_blk.0, else_blk.0]),
                        },
                        OxTerminator::GoSub { target, .. } => footprint.successors.push(target.0),
                        OxTerminator::GoSubReturn => footprint.successors.extend(&gosub_returns),
                        OxTerminator::Resume
                        | OxTerminator::ResumeNext
                        | OxTerminator::ResumeLabel(_) => procedure.dynamic_control = true,
                        _ => {}
                    }
                    footprint
                        .successors
                        .retain(|target| *target < func.blocks.len());
                    procedure.dynamic_control |= block
                        .instrs
                        .iter()
                        .any(|inst| matches!(inst, OxInst::SetErrorHandler(_)));

                    for inst in &block.instrs {
                        match inst {
                            OxInst::CallProc { proc, .. } if proc.0 < program.funcs.len() => {
                                footprint.calls.push(offsets[unit] + proc.0);
                            }
                            OxInst::CallExtern { import, .. } => {
                                if let Some(import) = program.imports.get(import.0)
                                    && !import.unit.eq_ignore_ascii_case("VBA")
                                {
                                    if let Some(target) = resolve_import(programs, &offsets, import)
                                    {
                                        footprint.calls.push(target);
                                    } else {
                                        footprint.unknown = true;
                                    }
                                }
                            }
                            OxInst::NewObject { class, .. } => {
                                if let Some(init) = program
                                    .classes
                                    .get(class.0)
                                    .and_then(|class| class.initialize)
                                    && init.0 < program.funcs.len()
                                {
                                    footprint.calls.push(offsets[unit] + init.0);
                                }
                            }
                            OxInst::ComCallEarly { method, .. } => {
                                if let Some((ty, member)) =
                                    resolve_descriptor_member(program, *method)
                                {
                                    let label =
                                        format!("{}.{} ({:?})", ty.name, member.name, member.invoke);
                                    if !member.needs.is_empty() || !member.reach.is_empty() {
                                        let mut worst = Support::Native;
                                        for &need in &member.needs {
                                            let verdict = provision_to_support(provision(need));
                                            worst = worst.max(verdict);
                                            let effect = PortabilityEffect {
                                                feature: label.clone(),
                                                detail: Some(need.key().to_owned()),
                                                verdict,
                                            };
                                            footprint.may.insert(effect.clone());
                                            footprint.must.insert(effect);
                                        }
                                        object_model_needs.entry(label.clone()).or_insert_with(
                                            || ObjectModelNeed {
                                                member: label,
                                                needs: member
                                                    .needs
                                                    .iter()
                                                    .map(|need| need.key())
                                                    .collect(),
                                                reach: member
                                                    .reach
                                                    .iter()
                                                    .map(|cap| cap.key())
                                                    .collect(),
                                                verdict: worst,
                                            },
                                        );
                                    }
                                    if is_dynamic_descriptor_member(ty, member) {
                                        footprint.unknown = true;
                                    }
                                } else {
                                    footprint.unknown = true;
                                }
                            }
                            OxInst::ComCallLate {
                                default_member: true,
                                name,
                                args,
                                invoke_kind: TypeLibMemberInvokeKind::PropertyGet,
                                ..
                            } if name.is_empty() && args.is_empty() => {
                                // Synthetic Variant Let-coercion (`x = VariantExpr`); no Excel
                                // default member declares host needs, so this is unknown only when
                                // the project defines a user class with a default member.
                                let has_user_default = program.classes.iter().any(|class| {
                                    class.methods.iter().any(|method| method.is_default_member)
                                });
                                if has_user_default {
                                    footprint.unknown = true;
                                }
                            }
                            OxInst::CallByName { .. }
                            | OxInst::ComCallLate { .. }
                            | OxInst::NewExtern { .. }
                            | OxInst::PredeclaredExtern { .. }
                            | OxInst::CallProcRef { .. }
                            | OxInst::CallNative {
                                callee: OxNativeCallee::Builtin(NativeImplId::EvaluateForeign),
                                ..
                            } => {
                                footprint.unknown = true;
                            }
                            _ => {}
                        }
                    }
                    procedure.blocks.push(footprint);
                }
                graph.push(procedure);
            }
        }

        let solved = solve(graph);
        for (entry, om) in vba_effects.procedures.iter_mut().zip(solved) {
            let mut may: BTreeSet<PortabilityEffect> = entry
                .may
                .drain(..)
                .map(|mut effect| {
                    remap_vba_effect(&mut effect, provision);
                    effect
                })
                .collect();
            may.extend(om.may);
            let mut must: BTreeSet<PortabilityEffect> = entry
                .must
                .drain(..)
                .map(|mut effect| {
                    remap_vba_effect(&mut effect, provision);
                    effect
                })
                .collect();
            must.extend(om.must);
            let unknown = om.unknown;
            entry.status = if must.iter().any(|effect| effect.verdict == Support::Reject) {
                EntryStatus::CannotRun
            } else if unknown || may.iter().any(|effect| effect.verdict == Support::Reject) {
                EntryStatus::MayStop
            } else {
                EntryStatus::Runs
            };
            entry.may = may.into_iter().collect();
            entry.must = must.into_iter().collect();
            entry.unknown = unknown;
        }

        let mut worst_verdict = Verdict::Portable;
        for finding in &report.findings {
            worst_verdict = worst_verdict.max(verdict_for_support(finding.verdict));
        }
        for proc in &vba_effects.procedures {
            for effect in &proc.may {
                worst_verdict = worst_verdict.max(verdict_for_support(effect.verdict));
            }
        }
        for need in object_model_needs.values() {
            worst_verdict = worst_verdict.max(verdict_for_support(need.verdict));
        }
        report.verdict = worst_verdict;

        object_model_needs.into_values().collect()
    }
}
