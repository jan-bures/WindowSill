#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include <algorithm>
#include <cstdint>
#include <propsys.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <propkey.h>
#include <span>
#include <string>
#include <vector>
#include <wrl/client.h>

using namespace Microsoft::WRL;
using Text = std::wstring;
using Bytes = std::span<const BYTE>;

// Explorer's reflected AppID CRC, UTF-16LE, no terminator or final xor.
extern "C" uint64_t tb_app_hash(const wchar_t *text) noexcept {
  uint64_t crc = UINT64_MAX;
  for (; *text; ++text) {
    crc ^= *text;
    for (int i = 0; i < 16; ++i)
      crc = (crc >> 1) ^ ((crc & 1) ? 0x92c64265d32139a4ULL : 0);
  }
  return crc;
}
namespace {
constexpr size_t limit = 16 * 1024 * 1024;
struct Invalid {};
struct Cursor {
  Bytes data;
  Bytes take(size_t n) {
    if (n > data.size())
      throw Invalid{};
    auto field = data.first(n);
    data = data.subspan(n);
    return field;
  }
  template <class T> T get() {
    T v;
    memcpy(&v, take(sizeof(v)).data(), sizeof(v));
    return v;
  }
  DWORD word() { return get<DWORD>(); }
  // Walk the variable-length MS-SHLLINK sections before handing a bounded
  // stream to IPersistStream. Do not search for signatures inside user data.
  Bytes link() {
    auto before = data;
    if (word() != 76 || get<GUID>() != CLSID_ShellLink)
      throw Invalid{};
    auto flags = word();
    take(52);
    if (flags & 1)
      take(get<WORD>());
    if (flags & 2) {
      auto n = word();
      if (n < 28)
        throw Invalid{};
      take(n - 4);
    }
    for (unsigned bit = 4; bit <= 64; bit <<= 1)
      if (flags & bit)
        take(get<WORD>() * ((flags & 128) ? 2 : 1));
    for (unsigned blocks = 0;; ++blocks) {
      auto n = word();
      if (!n)
        break;
      if (n < 8 || blocks >= 256)
        throw Invalid{};
      take(n - 4);
    }
    auto size = before.size() - data.size();
    if (size > 1024 * 1024)
      throw Invalid{};
    return before.first(size);
  }
};
struct Entry {
  DWORD id, pin;
};
std::vector<Entry> destinations(Bytes bytes) {
  Cursor c{bytes};
  auto version = c.word(), count = c.word();
  if (version < 1 || version > 4 || count > 8192)
    throw Invalid{};
  c.take(24);
  std::vector<Entry> result;
  while (count--) {
    c.take(88);
    auto id = c.word();
    c.take(16);
    auto pin = c.word();
    if (version > 1)
      c.take(16);
    c.take(2 * c.get<WORD>());
    if (version > 1)
      c.take(c.word());
    result.push_back({id, pin});
  }
  std::stable_sort(result.begin(), result.end(),
                   [](auto a, auto b) { return a.pin < b.pin; });
  return result;
}
struct Record {
  Text category;
  Bytes bytes;
  bool task;
};
std::vector<Record> custom(Bytes bytes) {
  Cursor c{bytes};
  if (c.word() != 2)
    throw Invalid{};
  auto groups = c.word();
  if (groups > 128)
    throw Invalid{};
  c.take(4);
  std::vector<Record> records;
  while (groups--) {
    auto type = c.word();
    Text category = L"Tasks";
    if (!type) {
      auto n = c.get<WORD>();
      if (n > 512)
        throw Invalid{};
      category.resize(n);
      if (n)
        memcpy(category.data(), c.take(n * 2).data(), n * 2);
    }
    auto count = c.word();
    if (type > 2 || count > 1024)
      throw Invalid{};
    if (type != 1)
      while (count--) {
        if (c.get<GUID>() != CLSID_ShellLink || records.size() >= 1024)
          throw Invalid{};
        records.push_back(
            {category, c.link(),
             type == 2 || category == L"Tasks" || category == L"Úlohy"});
      }
    if (c.word() != 0xbabffbab)
      throw Invalid{};
  }
  if (!c.data.empty())
    throw Invalid{};
  return records;
}
using Emit = void (*)(void *, PCWSTR, PCWSTR, PCWSTR, PCWSTR, PCWSTR, PCWSTR,
                      int);
struct Reader {
  Emit emit;
  void *ctx;
  int recent = 0, tasks = 0;
  void item(const Text &group, Bytes link, bool task) {
    if (task ? tasks >= 5 : recent >= 8)
      return;
    ComPtr<IShellLinkW> shell;
    ComPtr<IPersistStream> persist;
    ComPtr<IStream> memory;
    memory.Attach(
        SHCreateMemStream(link.data(), static_cast<UINT>(link.size())));
    if (!memory ||
        FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER,
                                IID_PPV_ARGS(&shell))) ||
        FAILED(shell.As(&persist)) || FAILED(persist->Load(memory.Get())))
      return;
    wchar_t file[4096]{}, args[8192]{}, dir[4096]{}, icon[4096]{}, desc[512]{};
    int index = 0;
    if (FAILED(shell->GetPath(file, ARRAYSIZE(file), nullptr, SLGP_RAWPATH)) ||
        !*file)
      return;
    shell->GetArguments(args, ARRAYSIZE(args));
    shell->GetWorkingDirectory(dir, ARRAYSIZE(dir));
    shell->GetIconLocation(icon, ARRAYSIZE(icon), &index);
    shell->GetDescription(desc, ARRAYSIZE(desc));
    Text title;
    ComPtr<IPropertyStore> props;
    PROPVARIANT value{};
    if (SUCCEEDED(shell.As(&props)) &&
        SUCCEEDED(props->GetValue(PKEY_Title, &value)) &&
        value.vt == VT_LPWSTR && value.pwszVal)
      title.assign(value.pwszVal, wcsnlen(value.pwszVal, 512));
    PropVariantClear(&value);
    if (title.empty())
      title = *desc ? desc : PathFindFileNameW(file);
    if (title.empty())
      return;
    emit(ctx, group.c_str(), title.c_str(), file, args, dir, icon, index);
    ++(task ? tasks : recent);
  }
  std::vector<BYTE> stream(IStorage *store, PCWSTR name, ULONG cap) {
    ComPtr<IStream> s;
    STATSTG stat{};
    if (FAILED(store->OpenStream(name, nullptr,
                                 STGM_READ | STGM_SHARE_EXCLUSIVE, 0, &s)) ||
        FAILED(s->Stat(&stat, STATFLAG_NONAME)) || stat.cbSize.QuadPart > cap)
      throw Invalid{};
    std::vector<BYTE> bytes(stat.cbSize.LowPart);
    ULONG n = 0;
    if (FAILED(s->Read(bytes.data(), stat.cbSize.LowPart, &n)) ||
        n != bytes.size())
      throw Invalid{};
    return bytes;
  }
  void automatic(IStorage *store) {
    int attempts = 0;
    for (auto e : destinations(stream(store, L"DestList", limit))) {
      if (recent >= 8 || ++attempts > 64)
        break;
      wchar_t key[17];
      swprintf_s(key, L"%lx", e.id);
      try {
        auto bytes = stream(store, key, 1024 * 1024);
        item(e.pin == MAXDWORD ? L"Recent" : L"Pinned", Cursor{bytes}.link(),
             false);
      } catch (Invalid &) {
      }
    }
  }
  bool load(const Text &file, bool compound) {
    WIN32_FILE_ATTRIBUTE_DATA a{};
    if (!GetFileAttributesExW(file.c_str(), GetFileExInfoStandard, &a) ||
        a.dwFileAttributes &
            (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) ||
        a.nFileSizeHigh || !a.nFileSizeLow || a.nFileSizeLow > limit)
      return false;
    if (compound) {
      ComPtr<IStorage> store;
      if (FAILED(StgOpenStorage(file.c_str(), nullptr,
                                STGM_READ | STGM_SHARE_DENY_WRITE, nullptr, 0,
                                &store)))
        return false;
      automatic(store.Get());
    } else {
      std::vector<BYTE> bytes(a.nFileSizeLow);
      HANDLE h = CreateFileW(file.c_str(), GENERIC_READ,
                             FILE_SHARE_READ | FILE_SHARE_DELETE, nullptr,
                             OPEN_EXISTING, 0, nullptr);
      if (h == INVALID_HANDLE_VALUE)
        return false;
      DWORD n = 0;
      bool ok = ReadFile(h, bytes.data(), a.nFileSizeLow, &n, nullptr) != 0;
      CloseHandle(h);
      if (!ok || n != bytes.size())
        return false;
      for (auto &r : custom(bytes))
        item(r.category, r.bytes, r.task);
    }
    return true;
  }
};
Text folder(REFKNOWNFOLDERID id) {
  PWSTR p = nullptr;
  if (FAILED(SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, nullptr, &p)))
    return {};
  Text result = p;
  CoTaskMemFree(p);
  return result;
}
} // namespace
extern "C" void tb_jump_list(PCWSTR app, PCWSTR exe, Emit emit,
                             void *ctx) noexcept try {
  auto base = folder(FOLDERID_Recent);
  if (base.empty())
    return;
  std::vector<Text> keys{app, exe};
  if (*exe)
    for (auto id :
         {FOLDERID_System, FOLDERID_SystemX86, FOLDERID_Windows,
          FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86,
          FOLDERID_LocalAppData, FOLDERID_RoamingAppData, FOLDERID_Profile}) {
      auto path = folder(id);
      wchar_t guid[40];
      if (!path.empty() && !_wcsnicmp(exe, path.c_str(), path.size()) &&
          exe[path.size()] == '\\' && StringFromGUID2(id, guid, 40))
        keys.push_back(Text(guid) + (exe + path.size()));
    }
  Reader reader{emit, ctx};
  bool automatic = false, customized = false;
  for (auto &key : keys) {
    if (key.empty() || key.size() > 32767)
      continue;
    std::replace(key.begin(), key.end(), L'/', L'\\');
    CharUpperBuffW(key.data(), static_cast<DWORD>(key.size()));
    auto hash = tb_app_hash(key.c_str());
    for (auto fmt : {L"%016llx", L"%llx"}) {
      wchar_t name[17];
      swprintf_s(name, fmt, hash);
      if (!customized)
        try {
          customized = reader.load(base + L"\\CustomDestinations\\" + name +
                                       L".customDestinations-ms",
                                   false);
        } catch (Invalid &) {
        }
      if (!automatic)
        try {
          automatic = reader.load(base + L"\\AutomaticDestinations\\" + name +
                                      L".automaticDestinations-ms",
                                  true);
        } catch (Invalid &) {
        }
      if (automatic && customized)
        return;
      if (hash >= 0x1000000000000000ULL)
        break;
    }
  }
} catch (...) {
}
extern "C" void tb_jump_open(PCWSTR file, PCWSTR args, PCWSTR dir) noexcept {
  SHELLEXECUTEINFOW info{sizeof(info)};
  info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
  info.lpFile = file;
  info.lpParameters = *args ? args : nullptr;
  info.lpDirectory = *dir ? dir : nullptr;
  info.nShow = SW_SHOWNORMAL;
  ShellExecuteExW(&info);
}
// Parser-only entry point: never opens a file or activates a link.
extern "C" int tb_jump_parse(const BYTE *p, size_t n, bool compound) noexcept
    try {
  if (n > limit)
    return -1;
  Bytes bytes{p, n};
  return static_cast<int>(compound ? destinations(bytes).size()
                                   : custom(bytes).size());
} catch (...) {
  return -1;
}

// Exercise OLE and the real link decoder entirely in memory. This fixture has
// no access to the profile lookup or activation functions.
extern "C" bool tb_jump_fixture(Emit emit, void *ctx) noexcept try {
  ComPtr<ILockBytes> memory;
  ComPtr<IStorage> storage;
  constexpr auto mode = STGM_SHARE_EXCLUSIVE | STGM_CREATE | STGM_READWRITE;
  if (FAILED(CreateILockBytesOnHGlobal(nullptr, TRUE, &memory)) ||
      FAILED(StgCreateDocfileOnILockBytes(memory.Get(), mode, 0, &storage)))
    return false;
  ComPtr<IStream> stream;
  BYTE dest[32 + 130 + 4]{};
  dest[0] = 3;
  dest[4] = 1;
  dest[32 + 88] = 0x1a;
  if (FAILED(storage->CreateStream(L"DestList", mode, 0, 0, &stream)) ||
      FAILED(stream->Write(dest, sizeof(dest), nullptr)))
    return false;
  stream.Reset();
  ComPtr<IShellLinkW> link;
  ComPtr<IPersistStream> persist;
  if (FAILED(storage->CreateStream(L"1a", mode, 0, 0, &stream)) ||
      FAILED(CoCreateInstance(CLSID_ShellLink, nullptr, CLSCTX_INPROC_SERVER,
                              IID_PPV_ARGS(&link))) ||
      FAILED(link->SetPath(L"C:\\Fixture\\Sample.exe")) ||
      FAILED(link->SetDescription(L"Meeting")) ||
      FAILED(link->SetArguments(L"--fixture")) ||
      FAILED(link->SetWorkingDirectory(L"C:\\Fixture")) ||
      FAILED(link->SetIconLocation(L"C:\\Fixture\\Sample.exe", 7)) ||
      FAILED(link.As(&persist)) || FAILED(persist->Save(stream.Get(), TRUE)))
    return false;
  stream.Reset();
  Reader reader{emit, ctx};
  reader.automatic(storage.Get());
  return reader.recent == 1;
} catch (...) {
  return false;
}
