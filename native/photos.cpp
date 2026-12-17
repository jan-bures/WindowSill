#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <memory>
#include <shellapi.h>
#include <shobjidl.h>
#include <string>
#include <vector>
#include <wincodec.h>
#include <wrl/client.h>

using Microsoft::WRL::ComPtr;
using std::wstring;

static unsigned orientation(IWICBitmapFrameDecode *frame)
{
    ComPtr<IWICMetadataQueryReader> reader;
    if (SUCCEEDED(frame->GetMetadataQueryReader(&reader)))
    {
        for (auto query : {L"/app1/ifd/{ushort=274}", L"/ifd/{ushort=274}", L"/eXIf/ifd/{ushort=274}",
                           L"System.Photo.Orientation"})
        {
            PROPVARIANT value{};
            auto hr = reader->GetMetadataByName(query, &value);
            unsigned v = SUCCEEDED(hr) && value.vt == VT_UI2 ? value.uiVal : 0;
            PropVariantClear(&value);
            if (v >= 1 && v <= 8)
                return v;
        }
    }
    return 1;
}

// First frame only. WIC identifies the format from bytes, never the data URI.
static int decode(BYTE *bytes, DWORD count, BYTE *rgba, UINT capacity, UINT bound) noexcept
try
{
    ComPtr<IWICImagingFactory> factory;
    ComPtr<IWICStream> stream;
    ComPtr<IWICBitmapDecoder> decoder;
    ComPtr<IWICBitmapFrameDecode> frame;
    UINT w = 0, h = 0;
    if (!bytes || !rgba || !bound || bound > 1920 || !count ||
        FAILED(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(&factory))) ||
        FAILED(factory->CreateStream(&stream)) || FAILED(stream->InitializeFromMemory(bytes, count)) ||
        FAILED(factory->CreateDecoderFromStream(stream.Get(), nullptr, WICDecodeMetadataCacheOnDemand,
                                                &decoder)) ||
        FAILED(decoder->GetFrame(0, &frame)) || FAILED(frame->GetSize(&w, &h)) || !w || !h || w > 65535 ||
        h > 65535 || uint64_t(w) * h > 100000000)
        return 0;
    ComPtr<IWICBitmapSource> source = frame;
    UINT longest = std::max(w, h);
    if (longest > bound)
    {
        w = std::max(1u, (w * bound + longest / 2) / longest);
        h = std::max(1u, (h * bound + longest / 2) / longest);
        ComPtr<IWICBitmapScaler> scaler;
        if (FAILED(factory->CreateBitmapScaler(&scaler)) ||
            FAILED(scaler->Initialize(source.Get(), w, h, WICBitmapInterpolationModeFant)))
            return 0;
        source = scaler;
    }
    auto exif = orientation(frame.Get());
    if (exif != 1)
    {
        // WIC rotates clockwise before flipping.
        constexpr int transform[] = {0, 0, 8, 2, 16, 1 | 8, 1, 1 | 16, 3};
        ComPtr<IWICBitmapFlipRotator> rotated;
        if (FAILED(factory->CreateBitmapFlipRotator(&rotated)) ||
            FAILED(rotated->Initialize(source.Get(), WICBitmapTransformOptions(transform[exif]))) ||
            FAILED(rotated->GetSize(&w, &h)))
            return 0;
        source = rotated;
    }
    ComPtr<IWICFormatConverter> convert;
    if (w > bound || h > bound || 4 * w * h > capacity || FAILED(factory->CreateFormatConverter(&convert)) ||
        FAILED(convert->Initialize(source.Get(), GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone,
                                   nullptr, 0, WICBitmapPaletteTypeCustom)) ||
        FAILED(convert->CopyPixels(nullptr, 4 * w, 4 * w * h, rgba)))
        return 0;
    return (w << 16) | h;
}
catch (...)
{
    return 0;
}

extern "C" int fm_decode(BYTE *bytes, DWORD count, BYTE *rgba, UINT bound) noexcept
{
    if (bound > 512) return 0;
    return decode(bytes, count, rgba, 512 * 512 * 4, bound);
}

extern "C" int fm_decode_image_bytes(const unsigned char *data, int len, unsigned char *rgba,
                                     int capacity, int max_dim) noexcept
{
    if (len <= 0 || len > 2 * 1024 * 1024 || capacity <= 0 || max_dim <= 0 || max_dim > 512)
        return 0;
    // InitializeFromMemory takes BYTE* even for a decoder's read-only stream.
    return decode(const_cast<BYTE *>(data), len, rgba, capacity, max_dim);
}

namespace
{
struct Closer
{
    void operator()(HANDLE h) const { CloseHandle(h); }
};
using Handle = std::unique_ptr<void, Closer>;
struct FindCloser
{
    void operator()(HANDLE h) const { FindClose(h); }
};
struct Stamp
{
    DWORD volume, high, low, timeHigh, timeLow, size;
};
constexpr DWORD forbidden = FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE |
                            FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
bool safe(DWORD attrs, bool dir)
{
    return attrs != INVALID_FILE_ATTRIBUTES && !(attrs & forbidden) &&
           bool(attrs & FILE_ATTRIBUTE_DIRECTORY) == dir;
}
bool component(const wstring &s)
{
    return !s.empty() && s.find_first_of(L"/\\:<>\"|?*") == wstring::npos && s.back() != L'.' &&
           s.back() != L' ';
}
wstring final_name(HANDLE h)
{
    std::vector<wchar_t> buf(32768);
    auto n =
        GetFinalPathNameByHandleW(h, buf.data(), DWORD(buf.size()), FILE_NAME_NORMALIZED | VOLUME_NAME_DOS);
    return n && n < buf.size() ? wstring(buf.data(), n) : L"";
}
Handle checked(const wstring &path, bool dir, Stamp &stamp)
{
    if (!safe(GetFileAttributesW(path.c_str()), dir))
        return {};
    auto h = CreateFileW(path.c_str(), dir ? FILE_READ_ATTRIBUTES : GENERIC_READ,
                         dir ? FILE_SHARE_READ | FILE_SHARE_WRITE : FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                         FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL |
                             (dir ? FILE_FLAG_BACKUP_SEMANTICS : 0),
                         nullptr);
    if (h == INVALID_HANDLE_VALUE)
        return {};
    Handle held(h);
    BY_HANDLE_FILE_INFORMATION info{};
    if (GetFileType(h) != FILE_TYPE_DISK || !GetFileInformationByHandle(h, &info) ||
        !safe(info.dwFileAttributes, dir) ||
        (!dir && (info.nFileSizeHigh || !info.nFileSizeLow || info.nFileSizeLow > 64 * 1024 * 1024)))
        return {};
    stamp = {info.dwVolumeSerialNumber,
             info.nFileIndexHigh,
             info.nFileIndexLow,
             info.ftLastWriteTime.dwHighDateTime,
             info.ftLastWriteTime.dwLowDateTime,
             info.nFileSizeLow};
    return held;
}
// Hold every ancestor without FILE_SHARE_DELETE until enumeration/read/dispatch finishes.
struct Root
{
    std::vector<Handle> parents;
    wstring path, canonical;
    Stamp stamp{};
    bool open(wstring root, const Stamp *expected)
    {
        if (root.size() < 3 || !iswalpha(root[0]) || root[1] != L':' || root[2] != L'\\' ||
            GetDriveTypeW(root.substr(0, 3).c_str()) != DRIVE_FIXED)
            return false;
        if (root.size() > 3 && root.back() == L'\\')
            root.pop_back();
        size_t end = 3;
        for (;;)
        {
            auto part = root.substr(0, end);
            auto dir = checked(part, true, stamp);
            if (!dir)
                return false;
            parents.push_back(std::move(dir));
            if (end >= root.size())
                break;
            size_t start = end == 3 ? 3 : end + 1;
            end = root.find(L'\\', start);
            if (!component(root.substr(start, end - start)))
                return false;
        }
        canonical = final_name(parents.back().get());
        if (canonical.empty() || _wcsicmp(canonical.c_str(), (L"\\\\?\\" + root).c_str()))
            return false;
        if (expected &&
            (stamp.volume != expected->volume || stamp.high != expected->high || stamp.low != expected->low))
            return false;
        if (root.back() != L'\\')
        {
            root += L'\\';
            canonical += L'\\';
        }
        path = root;
        return true;
    }
};
bool supported(const wstring &name)
{
    if (!component(name))
        return false;
    auto dot = name.rfind(L'.');
    if (dot == wstring::npos)
        return false;
    for (auto ext : {L".png", L".jpg", L".jpeg", L".bmp", L".gif", L".tif", L".tiff", L".webp"})
        if (!_wcsicmp(name.c_str() + dot, ext))
            return true;
    return false;
}
bool launch(const wstring &path)
{
    SHELLEXECUTEINFOW se{sizeof(se)};
    se.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    se.lpVerb = L"open";
    se.lpFile = path.c_str();
    se.nShow = SW_SHOWNORMAL;
    return ShellExecuteExW(&se) != FALSE;
}
} // namespace
// Pin each ordinary directory during open, just as for Photos. No path or
// filename from the document is ever accepted by these entry points.
static bool companion_root(Root &root)
{
    std::vector<wchar_t> local(32768);
    auto n = GetEnvironmentVariableW(L"LOCALAPPDATA", local.data(), DWORD(local.size()));
    return n && n < local.size() &&
           root.open(wstring(local.data()) +
                     L"\\Packages\\Microsoft.YourPhone_8wekyb3d8bbwe\\LocalState\\StartMenu", nullptr);
}
extern "C" DWORD fm_read_companion(BYTE *dest, DWORD capacity) noexcept
try
{
    Root root;
    if (!dest || !companion_root(root))
        return 0;
    constexpr auto leaf = L"StartMenuCompanion.json";
    Stamp stamp{};
    auto file = checked(root.path + leaf, false, stamp);
    if (!file || stamp.size > 2 * 1024 * 1024 || stamp.size > capacity ||
        _wcsicmp(final_name(file.get()).c_str(), (root.canonical + leaf).c_str()))
        return 0;
    DWORD read = 0;
    return ReadFile(file.get(), dest, stamp.size, &read, nullptr) && read == stamp.size ? read : 0;
}
catch (...)
{
    return 0;
}
extern "C" HANDLE fm_watch_companion() noexcept
try
{
    Root root;
    if (!companion_root(root))
        return nullptr;
    auto h = FindFirstChangeNotificationW(root.path.c_str(), FALSE, FILE_NOTIFY_CHANGE_FILE_NAME |
                                          FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE);
    return h == INVALID_HANDLE_VALUE ? nullptr : h;
}
catch (...)
{
    return nullptr;
}
extern "C" int fm_photo_safe(DWORD attrs) noexcept
{
    return safe(attrs, false);
}
extern "C" int fm_photo_root(PCWSTR path, Stamp *out) noexcept
try
{
    Root root;
    if (!root.open(path, nullptr))
        return 0;
    *out = root.stamp;
    return 1;
}
catch (...)
{
    return 0;
}
extern "C" int fm_pick_photos(PWSTR path, Stamp *out) noexcept
try
{
    ComPtr<IFileOpenDialog> dialog;
    FILEOPENDIALOGOPTIONS flags{};
    ComPtr<IShellItem> item;
    PWSTR raw = nullptr;
    if (FAILED(
            CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&dialog))) ||
        FAILED(dialog->GetOptions(&flags)) ||
        FAILED(dialog->SetOptions(flags | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST |
                                  FOS_DONTADDTORECENT | FOS_NOCHANGEDIR | FOS_NODEREFERENCELINKS)) ||
        FAILED(dialog->SetTitle(L"Choose a local folder for the Photos tile")) ||
        FAILED(dialog->Show(nullptr)) || FAILED(dialog->GetResult(&item)) ||
        FAILED(item->GetDisplayName(SIGDN_FILESYSPATH, &raw)))
        return 0;
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> mem(raw, CoTaskMemFree);
    if (wcslen(raw) >= 32768 || !fm_photo_root(raw, out))
        return -1;
    auto question = wstring(L"Show photos directly in this folder on the tile?\n\n") + raw +
                    L"\n\nSubfolders are excluded. Disconnect at any time using Ctrl+K.";
    if (MessageBoxW(nullptr, question.c_str(), L"Confirm Photos access",
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION) != IDYES)
        return 0;
    wcscpy_s(path, 32768, raw);
    return 1;
}
catch (...)
{
    return -1;
}

// The summary reader shares the Photos path checks, never its launch or decode operations.
static int pick_local(PWSTR path, bool image) noexcept
try
{
    ComPtr<IFileOpenDialog> dialog;
    FILEOPENDIALOGOPTIONS flags{};
    ComPtr<IShellItem> item;
    PWSTR raw = nullptr;
    const COMDLG_FILTERSPEC filter = image
        ? COMDLG_FILTERSPEC{L"Pictures", L"*.png;*.jpg;*.jpeg;*.webp;*.bmp"}
        : COMDLG_FILTERSPEC{L"To Do summary (*.json)", L"*.json"};
    if (FAILED(CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(&dialog))) ||
        FAILED(dialog->GetOptions(&flags)) ||
        FAILED(dialog->SetOptions(flags | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST |
                                  FOS_DONTADDTORECENT | FOS_NOCHANGEDIR | FOS_NODEREFERENCELINKS)) ||
        FAILED(dialog->SetFileTypes(1, &filter)) ||
        FAILED(dialog->SetTitle(image ? L"Choose a tile background" : L"Choose a local JSON summary exported by To-do or not to do")))
        return -1;
    const auto hr = dialog->Show(nullptr);
    if (hr == HRESULT_FROM_WIN32(ERROR_CANCELLED))
        return 0;
    if (FAILED(hr) || FAILED(dialog->GetResult(&item)) ||
        FAILED(item->GetDisplayName(SIGDN_FILESYSPATH, &raw)))
        return -1;
    std::unique_ptr<wchar_t, decltype(&CoTaskMemFree)> mem(raw, CoTaskMemFree);
    if (wcslen(raw) >= 32768)
        return -1;
    wcscpy_s(path, 32768, raw);
    return 1;
}
catch (...)
{
    return -1;
}

extern "C" int fm_pick_todo(PWSTR path) noexcept { return pick_local(path, false); }
extern "C" int fm_pick_background(PWSTR path) noexcept { return pick_local(path, true); }

extern "C" int fm_decode_background(PCWSTR path, BYTE *dest, DWORD capacity) noexcept
try
{
    const wstring full(path);
    const auto slash = full.rfind(L'\\');
    if (slash == wstring::npos || slash < 2 || full.size() >= 32768)
        return 0;
    const auto leaf = full.substr(slash + 1);
    Root root;
    if (!supported(leaf) || !root.open(full.substr(0, slash + 1), nullptr) || root.path + leaf != full)
        return 0;
    Stamp stamp{};
    auto file = checked(full, false, stamp);
    if (!file || _wcsicmp(final_name(file.get()).c_str(), (root.canonical + leaf).c_str()))
        return 0;
    std::vector<BYTE> bytes(stamp.size);
    DWORD read = 0;
    if (!ReadFile(file.get(), bytes.data(), stamp.size, &read, nullptr) || read != stamp.size)
        return 0;
    return decode(bytes.data(), read, dest, capacity, 1920);
}
catch (...)
{
    return 0;
}

extern "C" DWORD fm_read_todo(PCWSTR path, BYTE *dest, DWORD capacity, DWORD *identity) noexcept
try
{
    const wstring full(path);
    const auto slash = full.rfind(L'\\');
    if (slash == wstring::npos || slash < 2 || full.size() >= 32768)
        return 0;
    const auto leaf = full.substr(slash + 1);
    Root root;
    if (!component(leaf) || leaf.size() <= 5 || _wcsicmp(leaf.c_str() + leaf.size() - 5, L".json") ||
        !root.open(full.substr(0, slash + 1), nullptr) || root.path + leaf != full)
        return 0;
    Stamp stamp{};
    auto file = checked(full, false, stamp);
    if (!file || stamp.size > 256 * 1024 || stamp.size > capacity ||
        _wcsicmp(final_name(file.get()).c_str(), (root.canonical + leaf).c_str()))
        return 0;
    DWORD read = 0;
    if (!ReadFile(file.get(), dest, stamp.size, &read, nullptr) || read != stamp.size)
        return 0;
    identity[0] = stamp.volume;
    identity[1] = stamp.high;
    identity[2] = stamp.low;
    return read;
}
catch (...)
{
    return 0;
}

using Emit = int (*)(void *, PCWSTR);
extern "C" int fm_photo_list(PCWSTR path, const Stamp *expected, Emit emit, void *ctx) noexcept
try
{
    Root root;
    if (!root.open(path, expected))
        return 0;
    WIN32_FIND_DATAW entry{};
    HANDLE h = FindFirstFileW((root.path + L"*").c_str(), &entry);
    if (h == INVALID_HANDLE_VALUE)
        return 0;
    std::unique_ptr<void, FindCloser> find(h);
    do
    {
        if (safe(entry.dwFileAttributes, false) && supported(entry.cFileName) && !emit(ctx, entry.cFileName))
            break;
    } while (FindNextFileW(h, &entry));
    return 1;
}
catch (...)
{
    return 0;
}

// 0 decode, 1 revalidate the displayed file, 2 open exactly that file, 3 open root.
extern "C" int fm_photo_file(PCWSTR path, const Stamp *expected, PCWSTR leaf, Stamp *current, int operation,
                             BYTE *rgba, UINT bound) noexcept
try
{
    Root root;
    if (!root.open(path, expected))
        return 0;
    if (operation == 3)
        return launch(root.path);
    if (!supported(leaf))
        return 0;
    Stamp actual{};
    auto file = checked(root.path + leaf, false, actual);
    if (!file || final_name(file.get()) != root.canonical + leaf)
        return 0;
    if (operation != 0)
    {
        if (memcmp(&actual, current, sizeof(actual)))
            return 0;
        return operation == 1 || (operation == 2 && launch(root.path + leaf));
    }
    *current = actual;
    std::vector<BYTE> bytes(actual.size);
    DWORD read = 0;
    if (!ReadFile(file.get(), bytes.data(), actual.size, &read, nullptr) || read != actual.size)
        return 0;
    return fm_decode(bytes.data(), read, rgba, bound);
}
catch (...)
{
    return 0;
}

extern "C" HANDLE fm_photo_watch(PCWSTR path, const Stamp *expected) noexcept
try
{
    Root root;
    if (!root.open(path, expected))
        return nullptr;
    auto h = FindFirstChangeNotificationW(root.path.c_str(), FALSE,
                                          FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_ATTRIBUTES |
                                              FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE |
                                              FILE_NOTIFY_CHANGE_SECURITY);
    return h == INVALID_HANDLE_VALUE ? nullptr : h;
}
catch (...)
{
    return nullptr;
}
extern "C" int fm_photo_changed(HANDLE h) noexcept
{
    if (!h || WaitForSingleObject(h, 0) == WAIT_TIMEOUT)
        return 0;
    FindNextChangeNotification(h);
    return 1;
}
extern "C" void fm_photo_unwatch(HANDLE h) noexcept
{
    if (h)
        FindCloseChangeNotification(h);
}

// Reuse the fixed-drive, non-reparse ancestor guard for SQLite. The main
// handle shares writes with the WAL owner. SQLite opens its own read handle.
extern "C" void *fm_hold_replica(PCWSTR path, DWORD *identity) noexcept
try
{
    auto root = std::make_unique<Root>();
    const wstring full(path);
    auto slash = full.rfind(L'\\');
    if (slash == wstring::npos || full.substr(slash + 1) != L"cache.sqlite" ||
        !root->open(full.substr(0, slash + 1), nullptr) || root->path + L"cache.sqlite" != full)
        return nullptr;
    for (auto suffix : {L"", L"-wal", L"-shm", L"-journal"})
    {
        auto file = full + suffix;
        DWORD attrs = GetFileAttributesW(file.c_str());
        if (attrs == INVALID_FILE_ATTRIBUTES && *suffix && GetLastError() == ERROR_FILE_NOT_FOUND)
            continue;
        if (!safe(attrs, false))
            return nullptr;
    }
    HANDLE h = CreateFileW(path, FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                           OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL, nullptr);
    if (h == INVALID_HANDLE_VALUE)
        return nullptr;
    Handle held(h);
    BY_HANDLE_FILE_INFORMATION info{};
    if (!GetFileInformationByHandle(h, &info) || !safe(info.dwFileAttributes, false) ||
        GetFileType(h) != FILE_TYPE_DISK || _wcsicmp(final_name(h).c_str(), (root->canonical + L"cache.sqlite").c_str()))
        return nullptr;
    identity[0] = info.dwVolumeSerialNumber;
    identity[1] = info.nFileIndexHigh;
    identity[2] = info.nFileIndexLow;
    root->parents.push_back(std::move(held));
    return root.release();
}
catch (...) { return nullptr; }
extern "C" void fm_release_replica(void *guard) noexcept { delete static_cast<Root *>(guard); }
