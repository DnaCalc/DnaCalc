/*
 * dc-xiqbe.3: the Excel 2010 SDK / Excel-DNA entry point. The add-in exports SetExcel12EntryPt
 * and not DnaCalcBindMdCallBack12 (the build renames that one to a private name), the way an
 * unmodified Excel-DNA host does.
 */
#include "xlcall.h"

EXPORT void SetExcel12EntryPt(DnaCalcMdCallBack12 callback) { DnaCalcBindMdCallBack12(callback); }
