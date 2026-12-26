//! The published type codes, return codes and function numbers.

pub const XL_NUM: u32 = 1;
pub const XL_STR: u32 = 2;
pub const XL_BOOL: u32 = 4;
pub const XL_REF: u32 = 8;
pub const XL_ERR: u32 = 16;
pub const XL_FLOW: u32 = 32;
pub const XL_MULTI: u32 = 64;
pub const XL_MISSING: u32 = 128;
pub const XL_NIL: u32 = 256;
pub const XL_SREF: u32 = 1024;
pub const XL_INT: u32 = 2048;
pub const XL_BIG_DATA: u32 = XL_STR | XL_INT;
pub const XL_FREE: u32 = 0x1000;
pub const DLL_FREE: u32 = 0x4000;
pub const TYPE_MASK: u32 = 0x0fff;

/// Callback return codes: the published set, exact integers, never OR-ed together.
pub const SUCCESS: i32 = 0;
pub const ABORT: i32 = 1;
pub const INVALID_FUNCTION: i32 = 2;
pub const INVALID_COUNT: i32 = 4;
pub const INVALID_OPER: i32 = 8;
pub const STACK_OVERFLOW: i32 = 16;
pub const FAILED: i32 = 32;
pub const UNCALCED: i32 = 64;
pub const NOT_THREAD_SAFE: i32 = 128;
pub const INVALID_ASYNC: i32 = 256;
pub const NOT_CLUSTER_SAFE: i32 = 512;

/// Function-number flag bits: command (Cetab index), special (host service), international
/// (`0x2000`) and prompt. A callback number keeps them; nothing strips them silently.
pub const XL_COMMAND: i32 = 0x8000;
pub const XL_SPECIAL: i32 = 0x4000;
pub const XL_INTL: i32 = 0x2000;
pub const XL_PROMPT: i32 = 0x1000;

pub const XLF_REGISTER: i32 = 149;
pub const XLF_CALL: i32 = 150;
pub const XLF_REGISTER_ID: i32 = 267;
pub const XLF_UNREGISTER: i32 = 201;
pub const XLF_SET_NAME: i32 = 88;
pub const XLF_CALLER: i32 = 89;
pub const XLF_ACTIVE_CELL: i32 = 94;
pub const XLF_SELECTION: i32 = 95;
pub const XLF_GET_CELL: i32 = 185;
pub const XLF_EVALUATE: i32 = 257;
pub const XLF_REFTEXT: i32 = 146;
pub const XLF_TEXTREF: i32 = 147;
pub const XLF_GET_WORKSPACE: i32 = 186;
pub const XLF_VOLATILE: i32 = 237;
/// The information functions of the macro language beside GET.CELL and GET.WORKSPACE.
pub const XLF_WINDOWS: i32 = 91;
pub const XLF_DOCUMENTS: i32 = 93;
pub const XLF_LINKS: i32 = 103;
pub const XLF_GET_FORMULA: i32 = 106;
pub const XLF_GET_NAME: i32 = 107;
pub const XLF_NAMES: i32 = 122;
pub const XLF_GET_DEF: i32 = 145;
pub const XLF_GET_CHART_ITEM: i32 = 160;
pub const XLF_DIALOG_BOX: i32 = 161;
pub const XLF_GET_BAR: i32 = 182;
pub const XLF_GET_WINDOW: i32 = 187;
pub const XLF_GET_DOCUMENT: i32 = 188;
pub const XLF_GET_NOTE: i32 = 191;
pub const XLF_GET_LINK_INFO: i32 = 242;
pub const XLF_GET_OBJECT: i32 = 246;
pub const XLF_GET_TOOLBAR: i32 = 258;
pub const XLF_GET_TOOL: i32 = 259;
pub const XLF_GET_WORKBOOK: i32 = 268;
pub const XLF_FORMULA_CONVERT: i32 = 241;
pub const XLF_GET_MOVIE: i32 = 335;
pub const XLF_GET_PIVOT_TABLE: i32 = 339;
pub const XLF_GET_PIVOT_FIELD: i32 = 340;
pub const XLF_GET_PIVOT_ITEM: i32 = 341;
pub const XLF_RTD: i32 = 379;
pub const XLC_MESSAGE: i32 = XL_COMMAND | 122;
pub const XL_UDF: i32 = 255;
pub const XL_FREE_FN: i32 = 16384;
pub const XL_STACK: i32 = 16385;
pub const XL_COERCE: i32 = 16386;
pub const XL_SET: i32 = 16387;
pub const XL_SHEET_ID: i32 = 16388;
pub const XL_SHEET_NM: i32 = 16389;
pub const XL_ABORT: i32 = 16390;
pub const XL_GET_INST: i32 = 16391;
pub const XL_GET_HWND: i32 = 16392;
/// xlDisableXLMsgs and xlEnableXLMsgs: a dialog box of an add-in's own keeps Excel from working while it shows.
pub const XL_DISABLE_MESSAGES: i32 = 16394;
pub const XL_ENABLE_MESSAGES: i32 = 16395;
pub const XL_GET_NAME: i32 = 16393;
pub const XL_GET_FMLA_INFO: i32 = 16398;
pub const XL_ASYNC_RETURN: i32 = 16400;
pub const XL_EVENT_REGISTER: i32 = 16401;
pub const XL_RUNNING_ON_CLUSTER: i32 = 16402;
pub const XL_GET_INST_PTR: i32 = 16403;
/// DNA Calc's own: one call on the object model. Excel answers it as it does every unknown function.
pub const XL_DNA_OBJECT: i32 = 16384 | 0x0d4e;
/// DNA Calc's own: a form in a task pane, and what the person did in it ([`crate::MacroWorkbook::pane`]).
pub const XL_DNA_PANE: i32 = 16384 | 0x0d4f;
/// DNA Calc's own: a ribbon, and what the person did on it ([`crate::AddinRibbon::call`]).
pub const XL_DNA_RIBBON: i32 = 16384 | 0x0d50;
