#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <objbase.h>
#include <wincrypt.h>

// Current user only. Never display a credential prompt or expose an OS diagnostic.
extern "C" DWORD fm_protect(int seal, const BYTE *bytes, DWORD len, BYTE *dest, DWORD cap) noexcept
{
    DATA_BLOB input{len, const_cast<BYTE *>(bytes)}, output{};
    BOOL ok = seal ? CryptProtectData(&input, nullptr, nullptr, nullptr, nullptr, CRYPTPROTECT_UI_FORBIDDEN,
                                      &output)
                   : CryptUnprotectData(&input, nullptr, nullptr, nullptr, nullptr, CRYPTPROTECT_UI_FORBIDDEN,
                                        &output);
    if (!ok)
        return 0;
    DWORD size = output.cbData <= cap ? output.cbData : 0;
    if (size)
        memcpy(dest, output.pbData, size);
    SecureZeroMemory(output.pbData, output.cbData);
    LocalFree(output.pbData);
    return size;
}

extern "C" int fm_binding_id(GUID *out) noexcept
{
    return SUCCEEDED(CoCreateGuid(out));
}
