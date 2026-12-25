// The two calls of combaseapi.h that xlOil's RTD code uses, for the names of its topics.
#pragma once
#include "win32_linux.h"
#include <sys/random.h>
#include <cstdio>

inline long CoCreateGuid(GUID* guid)
{
  return getrandom(guid, sizeof(GUID), 0) == sizeof(GUID) ? 0 : -1;
}

inline int StringFromGUID2(const GUID& guid, wchar_t* text, int size)
{
  char narrow[40];
  const int length = std::snprintf(narrow, sizeof(narrow), "{%08X-%04X-%04X-%02X%02X-%02X%02X%02X%02X%02X%02X}",
    guid.Data1, guid.Data2, guid.Data3, guid.Data4[0], guid.Data4[1], guid.Data4[2], guid.Data4[3],
    guid.Data4[4], guid.Data4[5], guid.Data4[6], guid.Data4[7]) + 1;
  if (length > size) return 0;
  for (int i = 0; i < length; ++i) text[i] = (unsigned char)narrow[i];
  return length;
}
