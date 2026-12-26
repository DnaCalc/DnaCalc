// xlOil's own functions (src/xlOil-Funcs: xloRef, xloVal, xloHelp, xloVersion, xloLog) as a library that is loaded as a plugin.
// On Windows they are in xlOil.dll itself. Here that is a library that add-ins in C++ link to, and they don't want them.
#include <xloil/Plugin.h>

XLO_PLUGIN_INIT(xloil::AddinContext*, const xloil::PluginContext&) { return 0; }

XLO_DEFINE_FREE_CALLBACK()
