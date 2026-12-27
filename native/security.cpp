#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <objbase.h>
#include <wincrypt.h>
#include <wincred.h>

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

// Read-only lookup of a Windows Credential Manager generic entry in memory.
// Returns: 1 = found, 0 = not found, -1 = read error or oversized blob.
extern "C" int fm_read_generic_credential(PCWSTR target, BYTE *dest, DWORD cap, DWORD *used) noexcept
{
    if (!target || !*target || !dest || !cap || !used)
        return -1;
    *used = 0;
    PCREDENTIALW cred = nullptr;
    if (!CredReadW(target, CRED_TYPE_GENERIC, 0, &cred)) {
        return GetLastError() == ERROR_NOT_FOUND ? 0 : -1;
    }
    int rc = -1;
    if (cred) {
        if (cred->CredentialBlob && cred->CredentialBlobSize > 0 && cred->CredentialBlobSize <= cap) {
            memcpy(dest, cred->CredentialBlob, cred->CredentialBlobSize);
            *used = cred->CredentialBlobSize;
            rc = 1;
        }
        if (cred->CredentialBlob && cred->CredentialBlobSize > 0) {
            SecureZeroMemory(cred->CredentialBlob, cred->CredentialBlobSize);
        }
        CredFree(cred);
    }
    return rc;
}

extern "C" int fm_binding_id(GUID *out) noexcept
{
    return SUCCEEDED(CoCreateGuid(out));
}
