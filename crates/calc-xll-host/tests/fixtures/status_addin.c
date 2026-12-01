/* dc-58e8s: sets the status bar through MESSAGE(TRUE, text) in xlAutoOpen and clears it
 * with MESSAGE(FALSE) in xlAutoClose. */
#include "xlcall.h"

static XLOPER12 flag(int on) {
    XLOPER12 o;
    o.xltype = xltypeBool;
    o.val.xbool = on;
    return o;
}
EXPORT int __stdcall xlAutoOpen(void) {
    static XCHAR text[] = {18, 's','t','a','t','u','s',' ','f','r','o','m',' ','a','d','d','-','i','n'};
    XLOPER12 on = flag(1), message, result;
    message.xltype = xltypeStr;
    message.val.str = text;
    Excel12(xlcMessage, &result, 2, &on, &message);
    return 1;
}
EXPORT int __stdcall xlAutoClose(void) {
    XLOPER12 off = flag(0), result;
    Excel12(xlcMessage, &result, 1, &off);
    return 1;
}
