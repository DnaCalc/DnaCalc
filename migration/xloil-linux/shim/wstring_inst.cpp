// dc-vengg: -fshort-wchar makes std::wstring a 16-bit string; libstdc++.so only has the 32-bit one.
// Instantiate it here so the core links to its own copy.
#include <string>
template class std::basic_string<wchar_t>;
