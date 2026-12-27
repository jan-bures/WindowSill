// Narrow Windows SDK boundary. COM objects, PIDLs and bitmaps stay in this apartment.
// The Rust callbacks synchronously copy borrowed strings and pixels.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <dwmapi.h>
#pragma comment(lib, "dwmapi.lib")

extern "C" DWORD fm_accent() noexcept {
    DWORD color;
    BOOL opaque;
    return SUCCEEDED(DwmGetColorizationColor(&color, &opaque)) ? color & 0xffffff : 0x0067c0;
}
// Explorer stores eight RGBA shades, lightest first. WinUI fills with Dark1 in
// light mode and Light2 in dark mode. The caller's defaults stay when absent.
extern "C" void fm_accents(DWORD *shades) noexcept {
    BYTE p[32];
    DWORD bytes = sizeof(p);
    if (RegGetValueW(HKEY_CURRENT_USER,
                     L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent",
                     L"AccentPalette", RRF_RT_REG_BINARY, nullptr, p, &bytes) != ERROR_SUCCESS ||
        bytes != sizeof(p))
        return;
    auto shade = [&](int i) { return RGB(p[i * 4 + 2], p[i * 4 + 1], p[i * 4]); };
    shades[0] = shade(4);
    shades[1] = shade(1);
}
#include <commctrl.h>
#include <cmath>
#include <cstdint>
#define SECURITY_WIN32
#include <security.h>
#include <sddl.h>
#include <powrprof.h>
#include <wincodec.h>
#include <shellapi.h>
#include <winsvc.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <shlwapi.h>
#include <propkey.h>
#include <appmodel.h>
#include <msi.h>
#include <wrl/client.h>
#include <searchapi.h>
#include <oledb.h>
#include <msdasc.h>
#include <algorithm>
#include <memory>
#include <string>
#include <set>
#include <vector>
#include <sstream>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.System.h>

using Microsoft::WRL::ComPtr;
using std::wstring;
using Row = void (*)(void*,int,const wchar_t*,const wchar_t*,const wchar_t*);
struct Apartment {
    HRESULT hr=CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED|COINIT_DISABLE_OLE1DDE);
    ~Apartment(){if(SUCCEEDED(hr)) CoUninitialize();}
};
// Keep shell caches alive across icon lookups on the same worker.
extern "C" int fm_begin() noexcept {
    return SUCCEEDED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED|COINIT_DISABLE_OLE1DDE));
}
extern "C" void fm_end() noexcept {CoUninitialize();}
struct Mem {
    PWSTR p=nullptr;
    ~Mem(){CoTaskMemFree(p);}
};
static wstring known(REFKNOWNFOLDERID id){
    Mem path;
    return SUCCEEDED(SHGetKnownFolderPath(id,KF_FLAG_DONT_VERIFY,nullptr,&path.p))?path.p:L"";
}
static bool fixed(const wstring& path){
    if(path.size()<3||!iswalpha(path[0])||path[1]!=L':'||path[2]!=L'\\'||path.find(L':',2)!=wstring::npos||
       path.find(L'/')!=wstring::npos||path.find(L"\\..")!=wstring::npos||path.find(L"\\.\\")!=wstring::npos) return false;
    return GetDriveTypeW(path.substr(0,3).c_str())==DRIVE_FIXED;
}
// Never traverse a share, mount point, symlink, junction or cloud placeholder.
static DWORD local(const wstring& path){
    if(!fixed(path)) return INVALID_FILE_ATTRIBUTES;
    DWORD attrs=INVALID_FILE_ATTRIBUTES;
    for(size_t i=3;i<path.size();){
        auto end=path.find(L'\\',i);
        attrs=GetFileAttributesW(path.substr(0,end).c_str());
        if(attrs==INVALID_FILE_ATTRIBUTES || (attrs&(FILE_ATTRIBUTE_REPARSE_POINT|FILE_ATTRIBUTE_OFFLINE|FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS|FILE_ATTRIBUTE_RECALL_ON_OPEN))) return INVALID_FILE_ATTRIBUTES;
        if(end==wstring::npos) break;
        i=end+1;
    }
    return attrs;
}
static bool under(const wstring& path,const wstring& root){
    return !root.empty() && path.size()>root.size()+1 && path[root.size()]=='\\' &&
        CompareStringOrdinal(path.data(),(int)root.size(),root.data(),(int)root.size(),TRUE)==CSTR_EQUAL;
}
static bool in_profile(const wstring& path){
    return under(path,known(FOLDERID_Profile))||under(path,known(FOLDERID_Documents))||
           under(path,known(FOLDERID_Desktop))||under(path,known(FOLDERID_Downloads));
}
static bool shell_app(const wstring& id){
    return !_wcsicmp(id.c_str(),L"Microsoft.Windows.Explorer");
}
static bool package(const wstring& id){
    auto sep=id.find(L'!');
    if(sep==wstring::npos || sep==0 || sep+1>=id.size() || id.find_first_of(L"/\\: \"")!=wstring::npos) return false;
    UINT32 count=0,len=0;
    return GetPackagesByPackageFamily(id.substr(0,sep).c_str(),&count,nullptr,&len,nullptr)==ERROR_INSUFFICIENT_BUFFER && count>0;
}
static wstring display(IShellItem* item,SIGDN kind){
    Mem p;
    return SUCCEEDED(item->GetDisplayName(kind,&p.p)) && p.p ? p.p:L"";
}
static bool local_file(const wstring& path){
    return !(local(path)&FILE_ATTRIBUTE_DIRECTORY); // also rejects INVALID_FILE_ATTRIBUTES
}
static bool executable(const wchar_t* path){
    if(_wcsicmp(PathFindExtensionW(path),L".exe"))return false;
    if(local_file(path))return true;
    // Only the final executable leaf can be an execution alias. Check every
    // ancestor separately, and inspect the tag without following the link.
    const wstring file(path),root=known(FOLDERID_LocalAppData)+L"\\Microsoft\\WindowsApps";
    if(!fixed(file)||!under(file,root)||file.find_first_of(L"*?")!=wstring::npos||
       local(file.substr(0,file.rfind(L'\\')))==INVALID_FILE_ATTRIBUTES)return false;
    WIN32_FIND_DATAW data{};
    auto h=FindFirstFileW(path,&data);
    if(h==INVALID_HANDLE_VALUE)return false;
    FindClose(h);
    return (data.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT)&&
        !(data.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_OFFLINE|FILE_ATTRIBUTE_RECALL_ON_OPEN|FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))&&
        data.dwReserved0==IO_REPARSE_TAG_APPEXECLINK;
}
static bool advertised_target(const wchar_t* path,wchar_t* out){
    wchar_t product[39]{},feature[256]{},component[39]{};
    DWORD length=32768;
    return MsiGetShortcutTargetW(path,product,feature,component)==ERROR_SUCCESS &&
           MsiGetComponentPathW(product,component,out,&length)==INSTALLSTATE_LOCAL &&
           executable(out);
}
struct InternetLink {
    wstring icon;
    int index=0;
    HANDLE file=INVALID_HANDLE_VALUE;
    ~InternetLink(){if(file!=INVALID_HANDLE_VALUE)CloseHandle(file);}
};
static bool link_info(const wstring& path,wstring& identity,bool* advertised=nullptr,InternetLink* art=nullptr){
    if(!local_file(path)||_wcsicmp(PathFindExtensionW(path.c_str()),L".lnk")) return false;
    ComPtr<IShellLinkW> link;
    ComPtr<IPersistFile> file;
    if(FAILED(CoCreateInstance(CLSID_ShellLink,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&link)))||
       FAILED(link.As(&file))||FAILED(file->Load(path.c_str(),STGM_READ))) return false;
    wchar_t target[32768]={},expanded[32768]={},args[32768]={},icon[32768]={};
    int number=0;
    auto length=SUCCEEDED(link->GetPath(target,32768,nullptr,SLGP_RAWPATH)) && target[0]
        ? ExpandEnvironmentStringsW(target,expanded,32768) : 0;
    if(!length||length>32768||!executable(expanded)){
        // Query the installed component only. Never resolve, repair or install a product.
        if(!advertised_target(path.c_str(),expanded))return false;
        if(advertised)*advertised=true;
    }
    if(SUCCEEDED(link->GetIconLocation(icon,32768,&number)) && icon[0]){
        wchar_t source[32768]={};
        auto n=ExpandEnvironmentStringsW(icon,source,32768);
        if(!n||n>32768||PathIsUNCW(source)||(!PathIsRelativeW(source)&&!fixed(source))) return false;
        if(art && local_file(source)){
            art->icon=source;
            art->index=number;
        }
    }
    if(FAILED(link->GetArguments(args,32768))) return false;
    // The opaque argument string only distinguishes shortcuts. It is never executed or logged.
    identity=wstring(expanded)+L"\n"+args;
    return true;
}
static bool launcher_url(const wstring& url){
    auto sep=url.find(L':');
    if(sep==wstring::npos||sep+1>=url.size()||url.find_first_of(L"\"<>\\")!=wstring::npos)return false;
    for(auto ch:url){
        WORD flags=0;
        if(!GetStringTypeW(CT_CTYPE1,&ch,1,&flags)||(flags&(C1_SPACE|C1_CNTRL|C1_BLANK)))return false;
    }
    auto scheme=url.substr(0,sep);
    for(auto allowed:{L"steam",L"com.epicgames.launcher",L"uplay",L"battlenet",L"xbox",L"ea",L"gog",L"itch"})
        if(!_wcsicmp(scheme.c_str(),allowed))return true;
    return false;
}
static bool icon_source(const wstring& path,InternetLink& link){
    if(!fixed(path)||path.find_first_of(L"\"<>|*?")!=wstring::npos)return false;
    if(local_file(path)){
        link.icon=path;
        return true;
    }
    // Uninstalled artwork can leave a stale filename. Permit just an absent leaf
    // in a verified local directory. Never pass it to ExtractIconEx.
    auto parent=path.substr(0,path.rfind(L'\\'));
    auto attrs=local(parent);
    return attrs!=INVALID_FILE_ATTRIBUTES && (attrs&FILE_ATTRIBUTE_DIRECTORY) &&
        GetFileAttributesW(path.c_str())==INVALID_FILE_ATTRIBUTES && GetLastError()==ERROR_FILE_NOT_FOUND;
}
static bool parse_internet(const wstring& text,wstring& identity,InternetLink& link);
// Reject ambiguous or truncated INI data. Keep the read handle through PIDL activation.
static bool internet_info(const wstring& path,wstring& identity,InternetLink& link){
    if(!local_file(path))return false;
    link.file=CreateFileW(path.c_str(),GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,
                          FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    LARGE_INTEGER size{};
    if(link.file==INVALID_HANDLE_VALUE||!GetFileSizeEx(link.file,&size)||size.QuadPart<=0||size.QuadPart>65536)return false;
    std::string raw(size.LowPart,0);
    DWORD read=0;
    if(!ReadFile(link.file,raw.data(),size.LowPart,&read,nullptr)||read!=size.LowPart)return false;
    wstring text;
    if(raw.starts_with("\xff\xfe")){
        if(read%2)return false;
        text.resize(read/2-1);
        memcpy(text.data(),raw.data()+2,read-2);
    }else{
        bool bom=raw.starts_with("\xef\xbb\xbf");
        if(bom)raw.erase(0,3);
        text.resize(raw.size());
        int n=MultiByteToWideChar(bom?CP_UTF8:CP_ACP,MB_ERR_INVALID_CHARS,raw.data(),(int)raw.size(),text.data(),(int)text.size());
        if(!n)return false;
        text.resize(n);
    }
    return parse_internet(text,identity,link);
}
static bool parse_internet(const wstring& text,wstring& identity,InternetLink& link){
    if(text.find(L'\0')!=wstring::npos)return false;
    std::wistringstream lines(text);
    wstring line,url;
    bool section=false,seen=false,index=false,icon_seen=false;
    while(std::getline(lines,line)){
        if(!line.empty()&&line.back()==L'\r')line.pop_back();
        if(line.find(L'\r')!=wstring::npos)return false;
        if(line.empty()||line[0]==L';')continue;
        if(line[0]==L'['){
            if(line.back()!=L']')return false;
            section=!_wcsicmp(line.c_str(),L"[InternetShortcut]");
            if(section&&seen)return false;
            seen|=section;
            continue;
        }
        auto pos=line.find(L'=');
        if(!pos||pos==wstring::npos||iswspace(line.front())||iswspace(line[pos-1]))return false;
        auto key=line.substr(0,pos),value=line.substr(pos+1);
        if(!_wcsicmp(key.c_str(),L"URL")){
            if(!section||!url.empty()||!launcher_url(value))return false;
            url=value;
        }else if(!_wcsicmp(key.c_str(),L"IconFile")){
            wchar_t icon[32768]{};
            auto n=ExpandEnvironmentStringsW(value.c_str(),icon,32768);
            if(!section||icon_seen||!n||n>32768||!icon_source(icon,link))return false;
            icon_seen=true;
        }else if(!_wcsicmp(key.c_str(),L"IconIndex")){
            wchar_t* end=nullptr;
            errno=0;
            auto number=wcstol(value.c_str(),&end,10);
            if(!section||index||value.empty()||*end||errno==ERANGE)return false;
            index=true;
            link.index=number;
        }
    }
    if(url.empty())return false;
    identity=L"url:"+url;
    return true;
}
extern "C" int fm_check_internet(const wchar_t* text,const wchar_t* expected) noexcept try{
    InternetLink link;
    wstring identity;
    return parse_internet(text,identity,link)&&identity==expected;
}catch(...){return 0;}
static bool shortcut_info(const wstring& path,wstring& identity,InternetLink& link,bool* advertised=nullptr){
    auto ext=PathFindExtensionW(path.c_str());
    if(!_wcsicmp(ext,L".url"))return internet_info(path,identity,link);
    return !_wcsicmp(ext,L".lnk")&&link_info(path,identity,advertised,&link);
}
static bool start_path(int kind,const wstring& path){
    return (kind==0||kind==1)&&under(path,known(kind?FOLDERID_CommonStartMenu:FOLDERID_StartMenu));
}
static void shortcuts(const wstring& root,int kind,Row emit,void* context,int depth=0){
    if(depth>24||local(root)==INVALID_FILE_ATTRIBUTES) return;
    WIN32_FIND_DATAW entry;
    auto handle=FindFirstFileW((root+L"\\*").c_str(),&entry);
    if(handle==INVALID_HANDLE_VALUE) return;
    do{
        if(entry.cFileName[0]=='.'||(entry.dwFileAttributes&(FILE_ATTRIBUTE_HIDDEN|FILE_ATTRIBUTE_REPARSE_POINT|FILE_ATTRIBUTE_OFFLINE))) continue;
        auto path=root+L"\\"+entry.cFileName;
        if(entry.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY){shortcuts(path,kind,emit,context,depth+1);continue;}
        InternetLink link;
        wstring identity;
        if(!shortcut_info(path,identity,link)) continue;
        wstring name=entry.cFileName;
        name.resize(name.size()-4);
        emit(context,kind,name.c_str(),path.c_str(),identity.c_str());
    }while(FindNextFileW(handle,&entry));
    FindClose(handle);
}
extern "C" int fm_link_aumid(const wchar_t* path,wchar_t* out,int cap) noexcept try{
    if(!path||!out||cap<=1)return 0;
    out[0]=0;
    if(!local_file(path)||_wcsicmp(PathFindExtensionW(path),L".lnk"))return 0;
    ComPtr<IShellLinkW> link;
    ComPtr<IPersistFile> file;
    ComPtr<IPropertyStore> store;
    if(FAILED(CoCreateInstance(CLSID_ShellLink,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&link)))||
       FAILED(link.As(&file))||FAILED(file->Load(path,STGM_READ))||FAILED(link.As(&store)))return 0;
    PROPVARIANT v{};
    bool ok=SUCCEEDED(store->GetValue(PKEY_AppUserModel_ID,&v))&&v.vt==VT_LPWSTR&&v.pwszVal&&v.pwszVal[0];
    if(ok)wcsncpy_s(out,static_cast<size_t>(cap),v.pwszVal,_TRUNCATE);
    PropVariantClear(&v);
    return ok?1:0;
}catch(...){return 0;}
extern "C" int fm_catalog(Row emit,void* context) noexcept try{
    Apartment com;
    if(FAILED(com.hr)) return -1;
    shortcuts(known(FOLDERID_StartMenu),0,emit,context);
    shortcuts(known(FOLDERID_CommonStartMenu),1,emit,context);
    ComPtr<IShellItem> folder;
    ComPtr<IEnumShellItems> items;
    if(FAILED(SHGetKnownFolderItem(FOLDERID_AppsFolder,KF_FLAG_DEFAULT,nullptr,IID_PPV_ARGS(&folder)))||
       FAILED(folder->BindToHandler(nullptr,BHID_EnumItems,IID_PPV_ARGS(&items)))) return 1;
    for(;;){
        ComPtr<IShellItem> item;
        if(items->Next(1,&item,nullptr)!=S_OK) break;
        auto id=display(item.Get(),SIGDN_PARENTRELATIVEPARSING);
        if(!package(id)&&!shell_app(id)) continue;
        auto name=display(item.Get(),SIGDN_NORMALDISPLAY);
        if(!name.empty()) emit(context,2,name.c_str(),id.c_str(),id.c_str());
    }
    return 0;
}catch(...){return -1;}

namespace {
struct CatalogWatch {
    HANDLE handles[3]{INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, nullptr};
    bool is_dir[3]{false, false, false};
    DWORD count = 0;
    HKEY packages_key = nullptr;
    HANDLE packages_event = nullptr;

    void add_dir(const wstring& path) noexcept {
        if (count >= 3 || path.empty()) return;
        HANDLE h = FindFirstChangeNotificationW(
            path.c_str(), TRUE,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE);
        if (h != INVALID_HANDLE_VALUE) {
            handles[count] = h;
            is_dir[count] = true;
            ++count;
        }
    }

    void add_packages() noexcept {
        if (count >= 3) return;
        if (RegOpenKeyExW(
                HKEY_CURRENT_USER,
                L"Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages",
                0, KEY_NOTIFY, &packages_key) != ERROR_SUCCESS) {
            packages_key = nullptr;
            return;
        }
        packages_event = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        if (!packages_event ||
            RegNotifyChangeKeyValue(packages_key, FALSE, REG_NOTIFY_CHANGE_NAME, packages_event, TRUE) != ERROR_SUCCESS) {
            if (packages_event) {
                CloseHandle(packages_event);
                packages_event = nullptr;
            }
            RegCloseKey(packages_key);
            packages_key = nullptr;
            return;
        }
        handles[count] = packages_event;
        is_dir[count] = false;
        ++count;
    }

    void remove(DWORD idx) noexcept {
        for (DWORD i = idx + 1; i < count; ++i) {
            handles[i - 1] = handles[i];
            is_dir[i - 1] = is_dir[i];
        }
        --count;
    }

    void rearm(DWORD idx) noexcept {
        if (idx >= count) return;
        if (is_dir[idx]) {
            if (!FindNextChangeNotification(handles[idx])) {
                FindCloseChangeNotification(handles[idx]);
                remove(idx);
            }
        } else if (packages_key && packages_event) {
            if (RegNotifyChangeKeyValue(packages_key, FALSE, REG_NOTIFY_CHANGE_NAME, packages_event, TRUE) != ERROR_SUCCESS) {
                CloseHandle(packages_event);
                packages_event = nullptr;
                RegCloseKey(packages_key);
                packages_key = nullptr;
                remove(idx);
            }
        }
    }

    ~CatalogWatch() noexcept {
        for (DWORD i = 0; i < count; ++i) {
            if (is_dir[i] && handles[i] != INVALID_HANDLE_VALUE) {
                FindCloseChangeNotification(handles[i]);
            }
        }
        if (packages_event) CloseHandle(packages_event);
        if (packages_key) RegCloseKey(packages_key);
    }
};
} // namespace

extern "C" CatalogWatch* fm_catalog_watch_open() noexcept try {
    auto* w = new CatalogWatch();
    w->add_dir(known(FOLDERID_StartMenu));
    w->add_dir(known(FOLDERID_CommonStartMenu));
    w->add_packages();
    if (w->count == 0) {
        delete w;
        return nullptr;
    }
    return w;
} catch (...) {
    return nullptr;
}

extern "C" int fm_catalog_watch_wait(CatalogWatch* w, DWORD debounce_ms, DWORD max_wait_ms) noexcept {
    if (!w || w->count == 0) return 0;
    // Block passively at 0% CPU until a Start Menu folder or AppModel package changes.
    DWORD r = WaitForMultipleObjects(w->count, w->handles, FALSE, INFINITE);
    if (r < WAIT_OBJECT_0 || r >= WAIT_OBJECT_0 + w->count) return 0;
    w->rearm(r - WAIT_OBJECT_0);
    if (debounce_ms == 0 || w->count == 0) return 1;
    // Coalesce installer bursts before rescanning.
    ULONGLONG start = GetTickCount64();
    for (;;) {
        if (w->count == 0) return 1;
        ULONGLONG elapsed = GetTickCount64() - start;
        if (max_wait_ms > 0 && elapsed >= max_wait_ms) return 1;
        DWORD slice = debounce_ms;
        if (max_wait_ms > 0) {
            ULONGLONG remaining = max_wait_ms - elapsed;
            if (remaining < slice) slice = static_cast<DWORD>(remaining);
        }
        DWORD next = WaitForMultipleObjects(w->count, w->handles, FALSE, slice);
        if (next == WAIT_TIMEOUT) return 1;
        if (next < WAIT_OBJECT_0 || next >= WAIT_OBJECT_0 + w->count) return 1;
        w->rearm(next - WAIT_OBJECT_0);
    }
}

extern "C" void fm_catalog_watch_close(CatalogWatch* w) noexcept {
    delete w;
}

static bool shell_item(int kind,const wstring& path,IShellItem** item){
    const wstring parsed=kind==2?L"shell:AppsFolder\\"+path:path;
    return SUCCEEDED(SHCreateItemFromParsingName(parsed.c_str(),nullptr,IID_PPV_ARGS(item)));
}
static HBITMAP icon_bitmap(HICON icon){
    if(!icon)return nullptr;
    ICONINFO ii{};
    const BOOL ok=GetIconInfo(icon,&ii);
    DestroyIcon(icon);
    if(ii.hbmMask)DeleteObject(ii.hbmMask);
    return ok?ii.hbmColor:nullptr;
}
static int bitmap_pixels(HBITMAP image,BYTE* rgba,int capacity){
    if(!image)return 0;
    BITMAP bm{};
    GetObjectW(image,sizeof(bm),&bm);
    int w=bm.bmWidth,h=bm.bmHeight;
    if(w<=0||h<=0||w>256||h>256||w*h*4>capacity){DeleteObject(image);return 0;}
    BITMAPINFO info{};
    info.bmiHeader.biSize=sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth=w;info.bmiHeader.biHeight=-h;
    info.bmiHeader.biPlanes=1;info.bmiHeader.biBitCount=32;info.bmiHeader.biCompression=BI_RGB;
    auto dc=CreateCompatibleDC(nullptr);
    auto lines=GetDIBits(dc,image,0,h,rgba,&info,DIB_RGB_COLORS);
    DeleteDC(dc);
    DeleteObject(image);
    if(lines!=h) return 0;
    // Shell bitmaps use premultiplied BGRA. Rune accepts straight RGBA.
    bool any=false;
    for(int i=0;i<w*h*4;i+=4){
        int a=rgba[i+3];
        if(!a)continue;
        any=true;
        std::swap(rgba[i],rgba[i+2]);
        if(a!=255) for(int j=0;j<3;j++)rgba[i+j]=(unsigned char)std::min(255,(rgba[i+j]*255+a/2)/a);
    }
    return any?(w<<16)|h:0;
}

static int wic_pixels(IWICImagingFactory* factory,IWICBitmapSource* source,BYTE* rgba,int capacity){
    UINT w=0,h=0;
    if(FAILED(source->GetSize(&w,&h))||!w||!h||w>4096||h>4096)return 0;
    ComPtr<IWICBitmapScaler> scaler;
    if(std::max(w,h)>256){
        UINT longest=std::max(w,h);
        w=std::max(1u,w*256/longest);
        h=std::max(1u,h*256/longest);
        if(FAILED(factory->CreateBitmapScaler(&scaler))||
           FAILED(scaler->Initialize(source,w,h,WICBitmapInterpolationModeFant)))return 0;
        source=scaler.Get();
    }
    ComPtr<IWICFormatConverter> convert;
    if(int(w*h*4)>capacity || FAILED(factory->CreateFormatConverter(&convert))||
       FAILED(convert->Initialize(source,GUID_WICPixelFormat32bppRGBA,WICBitmapDitherTypeNone,
                                  nullptr,0,WICBitmapPaletteTypeCustom))||
       FAILED(convert->CopyPixels(nullptr,w*4,w*h*4,rgba)))return 0;
    for(UINT i=3;i<w*h*4;i+=4)if(rgba[i])return (w<<16)|h;
    return 0;
}

static int direct_icon(IWICImagingFactory* factory,const wstring& path,int index,BYTE* rgba,int capacity){
    if(!factory || path.empty() || !local_file(path))return 0;
    auto ext=PathFindExtensionW(path.c_str());
    if(!_wcsicmp(ext,L".ico")||!_wcsicmp(ext,L".png")){
        ComPtr<IWICBitmapDecoder> decoder;
        UINT count=0;
        if(FAILED(factory->CreateDecoderFromFilename(path.c_str(),&GUID_VendorMicrosoft,GENERIC_READ,
                   WICDecodeMetadataCacheOnDemand,&decoder))||FAILED(decoder->GetFrameCount(&count))||count>256)return 0;
        struct Frame { UINT area,bpp; ComPtr<IWICBitmapFrameDecode> source; };
        std::vector<Frame> frames;
        for(UINT i=0;i<count;++i){
            ComPtr<IWICBitmapFrameDecode> frame;
            UINT w=0,h=0,bpp=0;
            if(FAILED(decoder->GetFrame(i,&frame))||FAILED(frame->GetSize(&w,&h))||!w||!h||w>4096||h>4096)continue;
            WICPixelFormatGUID format{};
            ComPtr<IWICComponentInfo> component;
            ComPtr<IWICPixelFormatInfo> info;
            if(SUCCEEDED(frame->GetPixelFormat(&format))&&SUCCEEDED(factory->CreateComponentInfo(format,&component))&&
               SUCCEEDED(component.As(&info)))info->GetBitsPerPixel(&bpp);
            frames.push_back({w*h,bpp,frame});
        }
        std::stable_sort(frames.begin(),frames.end(),[](auto& a,auto& b){
            return a.area==b.area?a.bpp>b.bpp:a.area>b.area;
        });
        for(auto& f:frames)if(int result=wic_pixels(factory,f.source.Get(),rgba,capacity))return result;
    }else if(!_wcsicmp(ext,L".exe")||!_wcsicmp(ext,L".dll")){
        for(int edge:{128,64,48,32}){
            HICON icon=nullptr;
            PrivateExtractIconsW(path.c_str(),index,edge,edge,&icon,nullptr,1,LR_DEFAULTCOLOR);
            if(!icon)continue;
            ComPtr<IWICBitmap> bitmap;
            HRESULT hr=factory->CreateBitmapFromHICON(icon,&bitmap);
            DestroyIcon(icon);
            if(SUCCEEDED(hr))if(int result=wic_pixels(factory,bitmap.Get(),rgba,capacity))return result;
        }
    }
    return 0;
}

// Only shell bitmaps reach this guard. Ignore a neutral one-pixel frame
// separated from the artwork by a wide transparent moat. Preserve intentional
// margins on normal icons and never crop user-provided ICO or PNG artwork.
static int tight_shell(BYTE* pixels,int size){
    int w=size>>16,h=size&65535;
    if(w!=h || w<48)return size;
    auto at=[&](int x,int y){return pixels+4*(y*w+x);};
    auto grey=[](BYTE* p){return p[3]>=8 && std::abs(p[0]-p[1])<=12 && std::abs(p[1]-p[2])<=12;};
    int left=w,top=h,right=-1,bottom=-1;
    for(int y=0;y<h;++y)for(int x=0;x<w;++x){
        auto p=at(x,y);
        if(p[3]<8)continue;
        if((x==0||x==w-1||y==0||y==h-1)&&grey(p))continue;
        left=std::min(left,x);right=std::max(right,x);
        top=std::min(top,y);bottom=std::max(bottom,y);
    }
    int side=std::max(right-left+1,bottom-top+1);
    if(side<=0 || side*5>3*w || std::abs(left+right+1-w)>w/4 || std::abs(top+bottom+1-h)>h/4)return size;
    int x=(left+right+1-side)/2,y=(top+bottom+1-side)/2;
    for(int row=0;row<side;++row)memmove(pixels+4*row*side,at(x,row+y),4*side);
    return (side<<16)|side;
}
extern "C" int fm_check_art(PCWSTR path) noexcept try{
    Apartment com;
    ComPtr<IWICImagingFactory> factory;
    std::vector<BYTE> data(256*256*4);
    if(FAILED(com.hr)||FAILED(CoCreateInstance(CLSID_WICImagingFactory,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&factory))))return 0;
    for(int frame:{0,1}){
        for(int y=0;y<192;++y)for(int x=0;x<192;++x){
            BYTE* p=data.data()+(y*192+x)*4;
            bool border=frame&&(x==0||x==191||y==0||y==191);
            p[0]=p[1]=p[2]=border?128:0;
            p[3]=border||(x>=80&&x<112&&y>=80&&y<112)?255:0;
        }
        if(tight_shell(data.data(),(192<<16)|192)!=((32<<16)|32)||data[0]||data[3]!=255)return 0;
    }
    int size=direct_icon(factory.Get(),path,0,data.data(),int(data.size()));
    return size==((48<<16)|48)&&data[0]==230&&data[3]==255&&data[48*48*4-4]==230;
}catch(...){return 0;}
extern "C" int fm_icon(int kind,const wchar_t* path,BYTE* rgba,int capacity,int* advertised) noexcept try{
    Apartment com;
    if(FAILED(com.hr))return 0;
    if(kind>=1000){
        SHSTOCKICONINFO stock{sizeof(stock)};
        if(FAILED(SHGetStockIconInfo(static_cast<SHSTOCKICONID>(kind-1000),SHGSI_ICON|SHGSI_LARGEICON,&stock)))return 0;
        return bitmap_pixels(icon_bitmap(stock.hIcon),rgba,capacity);
    }
    InternetLink link;
    wstring identity;
    bool msi=false;
    if(kind!=2){
        if(!start_path(kind,path)||!shortcut_info(path,identity,link,&msi))return 0;
        *advertised=msi;
        ComPtr<IWICImagingFactory> factory;
        if(SUCCEEDED(CoCreateInstance(CLSID_WICImagingFactory,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&factory)))){
            if(int size=direct_icon(factory.Get(),link.icon,link.index,rgba,capacity))return size;
            if(auto split=identity.find(L'\n');split!=wstring::npos)
                if(int size=direct_icon(factory.Get(),identity.substr(0,split),0,rgba,capacity))return size;
        }
    }
    ComPtr<IShellItem> item;
    ComPtr<IShellItemImageFactory> factory;
    if(!shell_item(kind,path,&item)||FAILED(item.As(&factory)))return 0;
    std::vector<BYTE> best;
    int chosen=0;
    for(int edge:{192,64,48}){
        HBITMAP image=nullptr;
        if(FAILED(factory->GetImage({edge,edge},SIIGBF_ICONONLY,&image)))continue;
        int size=bitmap_pixels(image,rgba,capacity);
        if(!size)continue;
        int tight=tight_shell(rgba,size);
        if(tight==size && !chosen)return size;
        if(tight>chosen){
            chosen=tight;
            best.assign(rgba,rgba+4*(tight>>16)*(tight&65535));
        }
    }
    if(chosen)memcpy(rgba,best.data(),best.size());
    return chosen;
}catch(...){return 0;}

static bool interactive=false;
static bool execute(int kind,const wstring& path,bool probe=false,bool admin=false){
    ComPtr<IShellItem> item;
    if(!shell_item(kind,path,&item))return false;
    PIDLIST_ABSOLUTE pidl=nullptr;
    if(FAILED(SHGetIDListFromObject(item.Get(),&pidl)))return false;
    SHELLEXECUTEINFOW se{sizeof(se)};
    se.fMask=SEE_MASK_IDLIST|SEE_MASK_NOASYNC|SEE_MASK_FLAG_NO_UI;
    if(probe)se.fMask|=SEE_MASK_NOCLOSEPROCESS;
    se.lpVerb=admin?L"runas":L"open";
    se.lpIDList=pidl;
    se.nShow=probe?SW_HIDE:SW_SHOWNORMAL;
    bool ok=ShellExecuteExW(&se)!=FALSE;
    CoTaskMemFree(pidl);
    if(probe){
        if(!ok||!se.hProcess)return false;
        DWORD code=0;
        ok=WaitForSingleObject(se.hProcess,10000)==WAIT_OBJECT_0 && GetExitCodeProcess(se.hProcess,&code) && code==43;
        CloseHandle(se.hProcess);
    }
    return ok;
}
static bool open_literal(PCWSTR value);
extern "C" int fm_launch(int kind,const wchar_t* value,const wchar_t* expected,int admin) noexcept try{
    if(admin && !interactive)return 0;
    Apartment com;
    if(FAILED(com.hr))return 0;
    wstring path=value;
    if(kind==2){
        if(path!=expected)return 0;
        if(admin)return package(path) && execute(kind,path,false,true);
        if(shell_app(path))return open_literal((known(FOLDERID_Windows)+L"\\explorer.exe").c_str());
        if(!package(path))return 0;
        ComPtr<IApplicationActivationManager> manager;
        if(FAILED(CoCreateInstance(CLSID_ApplicationActivationManager,nullptr,CLSCTX_LOCAL_SERVER,IID_PPV_ARGS(&manager))))return 0;
        DWORD pid=0;
        return SUCCEEDED(manager->ActivateApplication(value,nullptr,AO_NONE,&pid));
    }
    InternetLink link;
    wstring current;
    if(!start_path(kind,path)||!shortcut_info(path,current,link)||current!=expected)return 0;
    if(admin && _wcsicmp(PathFindExtensionW(path.c_str()),L".lnk"))return 0;
    return execute(kind,path,false,admin!=0);
}catch(...){return 0;}

extern "C" int fm_launch_aumid(const wchar_t* value) noexcept try{
    if(!value || !*value)return 0;
    Apartment com;
    if(FAILED(com.hr))return 0;
    wstring id=value;
    if(id.find(L"..")!=wstring::npos || id.find(L'"')!=wstring::npos)return 0;
    if(shell_app(id))return open_literal((known(FOLDERID_Windows)+L"\\explorer.exe").c_str());
    if(package(id)){
        ComPtr<IApplicationActivationManager> manager;
        if(SUCCEEDED(CoCreateInstance(CLSID_ApplicationActivationManager,nullptr,CLSCTX_LOCAL_SERVER,IID_PPV_ARGS(&manager)))){
            DWORD pid=0;
            if(SUCCEEDED(manager->ActivateApplication(id.c_str(),nullptr,AO_NONE,&pid)))return 1;
        }
    }
    wstring parse=L"shell:AppsFolder\\"+id;
    ComPtr<IShellItem> item;
    if(FAILED(SHCreateItemFromParsingName(parse.c_str(),nullptr,IID_PPV_ARGS(&item))))return 0;
    PIDLIST_ABSOLUTE pidl=nullptr;
    if(FAILED(SHGetIDListFromObject(item.Get(),&pidl)))return 0;
    SHELLEXECUTEINFOW se{sizeof(se)};
    se.fMask=SEE_MASK_IDLIST|SEE_MASK_NOASYNC|SEE_MASK_FLAG_NO_UI;
    se.lpVerb=L"open";
    se.lpIDList=pidl;
    se.nShow=SW_SHOWNORMAL;
    bool ok=ShellExecuteExW(&se)!=FALSE;
    CoTaskMemFree(pidl);
    return ok;
}catch(...){return 0;}

extern "C" int fm_aumid_info(const wchar_t* value,wchar_t* name,int name_cap,BYTE* rgba,int capacity) noexcept try{
    if(!value || !*value)return 0;
    Apartment com;
    if(FAILED(com.hr))return 0;
    wstring id=value;
    if(id.find(L"..")!=wstring::npos || id.find(L'"')!=wstring::npos || id.find(L'/')!=wstring::npos || id.find(L'\\')!=wstring::npos)return 0;
    wstring parse=L"shell:AppsFolder\\"+id;
    ComPtr<IShellItem> item;
    if(FAILED(SHCreateItemFromParsingName(parse.c_str(),nullptr,IID_PPV_ARGS(&item))))return 0;
    if(name && name_cap>0){
        wstring label=display(item.Get(),SIGDN_NORMALDISPLAY);
        wcsncpy_s(name,static_cast<size_t>(name_cap),label.c_str(),_TRUNCATE);
    }
    if(!rgba || capacity<=0)return -1;
    ComPtr<IShellItemImageFactory> factory;
    if(FAILED(item.As(&factory)))return -1;
    std::vector<BYTE> best;
    int chosen=0;
    for(int edge:{192,64,48}){
        HBITMAP image=nullptr;
        if(FAILED(factory->GetImage({edge,edge},SIIGBF_ICONONLY,&image)) &&
           FAILED(factory->GetImage({edge,edge},SIIGBF_RESIZETOFIT,&image)))continue;
        int size=bitmap_pixels(image,rgba,capacity);
        if(!size)continue;
        int tight=tight_shell(rgba,size);
        if(tight==size && !chosen)return size;
        if(tight>chosen){
            chosen=tight;
            best.assign(rgba,rgba+4*(tight>>16)*(tight&65535));
        }
    }
    if(chosen){
        memcpy(rgba,best.data(),best.size());
        return chosen;
    }
    return -1;
}catch(...){return 0;}

// Verification uses an isolated shortcut to this same GUI-subsystem executable.
// No installed application, real Start directory or terminal window is touched.
extern "C" int fm_probe(const wchar_t* folder) noexcept try{
    Apartment com;
    wchar_t exe[32768]={};
    if(FAILED(com.hr)||!GetModuleFileNameW(nullptr,exe,32768))return 0;
    auto path=wstring(folder)+L"\\Activation.lnk";
    if(local(folder)==INVALID_FILE_ATTRIBUTES||GetFileAttributesW(path.c_str())!=INVALID_FILE_ATTRIBUTES)return 0;
    ComPtr<IShellLinkW> link;
    ComPtr<IPersistFile> persist;
    if(FAILED(CoCreateInstance(CLSID_ShellLink,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&link)))||
       FAILED(link->SetPath(exe))||FAILED(link->SetArguments(L"--activation-check"))||
       FAILED(link->SetShowCmd(SW_HIDE))||FAILED(link.As(&persist))||FAILED(persist->Save(path.c_str(),TRUE)))return 0;
    wstring id;
    bool ok=link_info(path,id)&&execute(0,path,true);
    return DeleteFileW(path.c_str()) && ok;
}catch(...){return 0;}
static bool reveal(const wstring& path){
    PIDLIST_ABSOLUTE pidl=nullptr;
    if(FAILED(SHParseDisplayName(path.c_str(),nullptr,&pidl,0,nullptr)))return false;
    PCUITEMID_CHILD leaf=ILFindLastID(pidl);
    auto parent=ILCloneFull(pidl);
    bool ok=parent&&ILRemoveLastID(parent)&&SUCCEEDED(SHOpenFolderAndSelectItems(parent,1,&leaf,0));
    CoTaskMemFree(parent);
    CoTaskMemFree(pidl);
    return ok;
}
extern "C" int fm_reveal(int kind,const wchar_t* path,const wchar_t* expected) noexcept try{
    Apartment com;
    InternetLink link;
    wstring current;
    return SUCCEEDED(com.hr)&&start_path(kind,path)&&shortcut_info(path,current,link)&&current==expected&&reveal(path);
}catch(...){return 0;}
#include "index.inl"

extern "C" void fm_background() noexcept {
    SetThreadPriority(GetCurrentThread(),THREAD_PRIORITY_BELOW_NORMAL);
}
static bool avatar(const wstring& path,BYTE* rgba){
    if(!local_file(path))return false;
    ComPtr<IWICImagingFactory> factory;
    ComPtr<IWICBitmapDecoder> decoder;
    ComPtr<IWICBitmapFrameDecode> frame;
    ComPtr<IWICBitmapScaler> scaler;
    ComPtr<IWICFormatConverter> converter;
    UINT w=0,h=0;
    return SUCCEEDED(CoCreateInstance(CLSID_WICImagingFactory,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&factory)))&&
        SUCCEEDED(factory->CreateDecoderFromFilename(path.c_str(),nullptr,GENERIC_READ,WICDecodeMetadataCacheOnDemand,&decoder))&&
        SUCCEEDED(decoder->GetFrame(0,&frame))&&SUCCEEDED(frame->GetSize(&w,&h))&&w&&h&&w<=4096&&h<=4096&&
        SUCCEEDED(factory->CreateBitmapScaler(&scaler))&&SUCCEEDED(scaler->Initialize(frame.Get(),64,64,WICBitmapInterpolationModeFant))&&
        SUCCEEDED(factory->CreateFormatConverter(&converter))&&
        SUCCEEDED(converter->Initialize(scaler.Get(),GUID_WICPixelFormat32bppRGBA,WICBitmapDitherTypeNone,nullptr,0,WICBitmapPaletteTypeCustom))&&
        SUCCEEDED(converter->CopyPixels(nullptr,256,64*256,rgba));
}
// Windows can prefix each ImageNN.jpg with an opaque account-picture ID.
static bool avatar_from_dir(const wstring& dir,BYTE* rgba){
    if(local(dir)==INVALID_FILE_ATTRIBUTES)return 0;
    WIN32_FIND_DATAW file{};
    FILETIME latest{};
    wstring choice;
    auto h=FindFirstFileW((dir+L"\\*").c_str(),&file);
    if(h==INVALID_HANDLE_VALUE)return 0;
    do{
        auto ext=PathFindExtensionW(file.cFileName);
        if((!_wcsicmp(ext,L".png")||!_wcsicmp(ext,L".jpg")||!_wcsicmp(ext,L".jpeg"))&&
           CompareFileTime(&file.ftLastWriteTime,&latest)>0){
            choice=dir+L"\\"+file.cFileName;latest=file.ftLastWriteTime;
        }
    }while(FindNextFileW(h,&file));
    FindClose(h);
    return !choice.empty()&&avatar(choice,rgba);
}
extern "C" int fm_user_info(wchar_t* name,ULONG cap,BYTE* rgba) noexcept try{
    ULONG n=cap;
    if(!GetUserNameExW(NameDisplay,name,&n)||!name[0]){
        n=cap;
        if(!GetUserNameW(name,&n))name[0]=0;
    }
    Apartment com;
    if(FAILED(com.hr))return 0;
    alignas(TOKEN_USER) BYTE storage[1024]{};
    DWORD length=0;
    LPWSTR sid=nullptr;
    if(GetTokenInformation(GetCurrentProcessToken(),TokenUser,storage,sizeof(storage),&length)&&
       ConvertSidToStringSidW(reinterpret_cast<TOKEN_USER*>(storage)->User.Sid,&sid)){
        auto dir=known(FOLDERID_Public)+L"\\AccountPictures\\"+sid;
        LocalFree(sid);
        if(avatar_from_dir(dir,rgba))return 1;
    }
    auto dir=known(FOLDERID_RoamingAppData)+L"\\Microsoft\\Windows\\AccountPictures";
    return avatar_from_dir(dir,rgba);
}catch(...){return 0;}

static bool open_literal(PCWSTR value){
    SHELLEXECUTEINFOW info{sizeof(info)};
    info.fMask=SEE_MASK_FLAG_NO_UI|SEE_MASK_NOASYNC;
    info.lpFile=value;info.lpVerb=L"open";info.nShow=SW_SHOWNORMAL;
    return ShellExecuteExW(&info)!=FALSE;
}
// Limit both the URI and its target package. A registered handler can
// decline an empty invocation, in which case return to the normal app.
static bool phone_uri(PCWSTR literal, PCWSTR family) noexcept try {
    using namespace winrt::Windows::System;
    winrt::Windows::Foundation::Uri uri(literal);
    if(Launcher::QueryUriSupportAsync(uri, LaunchQuerySupportType::Uri, family).get()
        != LaunchQuerySupportStatus::Available) return false;
    LauncherOptions options;
    options.TargetApplicationPackageFamilyName(family);
    return Launcher::LaunchUriAsync(uri,options).get();
} catch (...) { return false; }
extern "C" int fm_phone_action(int action) noexcept {
    if(action<0 || action>3 || FAILED(RoInitialize(RO_INIT_MULTITHREADED))) return 0;
    constexpr auto cross=L"MicrosoftWindows.CrossDevice_cw5n1h2txyewy";
    constexpr auto app=L"Microsoft.YourPhone_8wekyb3d8bbwe!App";
    bool ok=false;
    switch(action){
    case 1:ok=phone_uri(L"ms-crossdevice-files:",cross);break;
    case 2:ok=phone_uri(L"ms-crossdevice-share:",cross);break;
    case 3:ok=phone_uri(L"ms-crossdevice-settings:",cross) || open_literal(L"ms-settings:mobile-devices");break;
    }
    if(!ok && action!=3)ok=phone_uri(L"ms-phone:",L"Microsoft.YourPhone_8wekyb3d8bbwe");
    RoUninitialize();
    return ok || (action!=3 && fm_launch(2,app,app,0));
}
extern "C" int fm_open_settings(int uri) noexcept{
    Apartment com;
    switch(uri){
    case 0:return open_literal(L"ms-settings:");
    case 1:return open_literal(L"ms-settings:yourinfo");
    case 2:return open_literal(L"ms-settings:mobile-devices");
    default:return 0;
    }
}
extern "C" int fm_open_known_folder(int id) noexcept try{
    Apartment com;
    if(FAILED(com.hr))return 0;
    switch(id){
    case 1:return open_literal((known(FOLDERID_Windows)+L"\\explorer.exe").c_str());
    case 2:return execute(3,known(FOLDERID_Documents));
    case 3:return execute(3,known(FOLDERID_Downloads));
    case 4:return execute(3,known(FOLDERID_Music));
    case 5:return execute(3,known(FOLDERID_Pictures));
    case 6:return execute(3,known(FOLDERID_Videos));
    case 7:return open_literal(L"shell:NetworkPlacesFolder");
    case 8:return execute(3,known(FOLDERID_Profile));
    default:return 0;
    }
}catch(...){return 0;}

// Only the no-argument desktop entry point opts in. No test or verification
// runtime enables this second guard, even if an event is delivered by mistake.
extern "C" void fm_desktop_session() noexcept {interactive=true;}
extern "C" int fm_open_companion_uri(PCWSTR uri) noexcept {
    if(!interactive || !uri || wcsnlen_s(uri,2049)>2048 ||
       (_wcsnicmp(uri,L"ms-phone:",9) && _wcsnicmp(uri,L"ms-settings:",12))) return 0;
    for(auto p=uri; *p; ++p) {
        WORD kind=0;
        if(!GetStringTypeW(CT_CTYPE1,p,1,&kind) || (kind & (C1_SPACE | C1_CNTRL)) ||
           (*p>=0x7f && *p<=0x9f) || *p==0xa0 || *p==0x1680 ||
           (*p>=0x2000 && *p<=0x200a) || *p==0x2028 || *p==0x2029 ||
           *p==0x202f || *p==0x205f || *p==0x3000) return 0;
    }
    Apartment com;
    return SUCCEEDED(com.hr) &&
        INT_PTR(ShellExecuteW(nullptr,L"open",uri,nullptr,nullptr,SW_SHOWNORMAL))>32;
}

static bool safe_uri_chars(PCWSTR uri) {
    if (!uri || !*uri || wcsnlen_s(uri, 2049) > 2048) return false;
    for (auto p = uri; *p; ++p) {
        WORD kind = 0;
        if (!GetStringTypeW(CT_CTYPE1, p, 1, &kind) || (kind & (C1_SPACE | C1_CNTRL)) ||
            (*p >= 0x7f && *p <= 0x9f) || *p == 0xa0 || *p == 0x1680 ||
            (*p >= 0x2000 && *p <= 0x200a) || *p == 0x2028 || *p == 0x2029 ||
            *p == 0x202f || *p == 0x205f || *p == 0x3000) return false;
    }
    return true;
}

static wstring expand_env_str(PCWSTR text) {
    if (!text || !*text) return {};
    DWORD needed = ExpandEnvironmentStringsW(text, nullptr, 0);
    if (!needed || needed > 32768) return text;
    wstring out(needed, L'\0');
    DWORD written = ExpandEnvironmentStringsW(text, out.data(), needed);
    if (!written || written > needed) return text;
    out.resize(written - 1);
    return out;
}

static void enum_app_paths_root(HKEY root, Row emit, void *ctx) {
    HKEY key = nullptr;
    if (RegOpenKeyExW(root, L"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths",
                      0, KEY_READ, &key) != ERROR_SUCCESS)
        return;
    for (DWORD i = 0; i < 4096; ++i) {
        wchar_t sub[260]{};
        DWORD sub_len = ARRAYSIZE(sub);
        if (RegEnumKeyExW(key, i, sub, &sub_len, nullptr, nullptr, nullptr, nullptr) != ERROR_SUCCESS)
            break;
        wchar_t val[4096]{};
        DWORD bytes = sizeof(val);
        if (RegGetValueW(key, sub, nullptr, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                         nullptr, val, &bytes) == ERROR_SUCCESS && val[0]) {
            emit(ctx, 0, sub, val, L"");
        }
    }
    RegCloseKey(key);
}

extern "C" void fm_app_paths(Row emit, void *ctx) noexcept try {
    if (!emit) return;
    enum_app_paths_root(HKEY_CURRENT_USER, emit, ctx);
    enum_app_paths_root(HKEY_LOCAL_MACHINE, emit, ctx);
} catch (...) {}

extern "C" int fm_open_settings_uri(PCWSTR uri) noexcept try {
    if (!interactive || !safe_uri_chars(uri) ||
        (_wcsnicmp(uri, L"ms-settings:", 12) && _wcsnicmp(uri, L"ms-screenclip:", 14)))
        return 0;
    Apartment com;
    return SUCCEEDED(com.hr) && open_literal(uri);
} catch (...) { return 0; }

static bool shell_exec_with_dir(PCWSTR verb, PCWSTR file, PCWSTR args, const wstring &dir) {
    SHELLEXECUTEINFOW info{sizeof(info)};
    info.fMask = SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC;
    info.lpVerb = verb;
    info.lpFile = file;
    info.lpParameters = (args && *args) ? args : nullptr;
    info.lpDirectory = dir.empty() ? nullptr : dir.c_str();
    info.nShow = SW_SHOWNORMAL;
    return ShellExecuteExW(&info) != FALSE;
}

static bool launch_in_terminal(const wstring &cmdline, const wstring &dir) {
    wstring params = L"/k ";
    params += cmdline;
    return shell_exec_with_dir(L"open", L"cmd.exe", params.c_str(), dir);
}

extern "C" int fm_run_command(PCWSTR file, PCWSTR args, int mode) noexcept try {
    if (!interactive || !file || !*file || wcsnlen_s(file, 4097) > 4096) return 0;
    if (file[0] == L'\\' && file[1] == L'\\') return 0;
    Apartment com;
    if (FAILED(com.hr)) return 0;
    wstring path = file;
    if (mode == 1) {
        return local(path) != INVALID_FILE_ATTRIBUTES && reveal(path);
    }
    wstring dir = known(FOLDERID_Profile);
    if (mode == 3) {
        wstring full = L"\"" + path + L"\"";
        if (args && *args) {
            full += L" ";
            full += args;
        }
        return launch_in_terminal(full, dir);
    }
    PCWSTR verb = (mode == 2) ? L"runas" : L"open";
    return shell_exec_with_dir(verb, path.c_str(), args, dir);
} catch (...) { return 0; }

extern "C" int fm_run_raw(PCWSTR raw, int mode) noexcept try {
    if (!interactive || !raw || !*raw || wcsnlen_s(raw, 4097) > 4096) return 0;
    Apartment com;
    if (FAILED(com.hr)) return 0;
    wstring expanded = expand_env_str(raw);
    while (!expanded.empty() && iswspace(expanded.front())) expanded.erase(expanded.begin());
    while (!expanded.empty() && iswspace(expanded.back())) expanded.pop_back();
    if (expanded.empty()) return 0;
    wstring dir = known(FOLDERID_Profile);
    if (mode == 3) {
        return launch_in_terminal(expanded, dir);
    }
    PCWSTR verb = (mode == 2) ? L"runas" : L"open";
    // First try direct execution as a single path/URI if it exists as a local file/dir or starts with a scheme.
    if (expanded.find(L"://") != wstring::npos ||
        !_wcsnicmp(expanded.c_str(), L"ms-settings:", 12) ||
        !_wcsnicmp(expanded.c_str(), L"shell:", 6)) {
        return shell_exec_with_dir(verb, expanded.c_str(), nullptr, dir);
    }
    wstring target, args;
    if (expanded.front() == L'"') {
        auto end = expanded.find(L'"', 1);
        if (end != wstring::npos) {
            target = expanded.substr(1, end - 1);
            args = expanded.substr(end + 1);
        } else {
            target = expanded.substr(1);
        }
    } else if (GetFileAttributesW(expanded.c_str()) != INVALID_FILE_ATTRIBUTES) {
        target = expanded;
    } else {
        auto sp = expanded.find_first_of(L" \t");
        if (sp != wstring::npos) {
            target = expanded.substr(0, sp);
            args = expanded.substr(sp + 1);
        } else {
            target = expanded;
        }
    }
    while (!args.empty() && iswspace(args.front())) args.erase(args.begin());
    if (target.empty()) return 0;
    return shell_exec_with_dir(verb, target.c_str(), args.c_str(), dir);
} catch (...) { return 0; }

extern "C" int fm_open_local_path(PCWSTR path, int mode) noexcept try {
    if (!interactive || !path || !*path || wcsnlen_s(path, 4097) > 4096) return 0;
    if (path[0] == L'\\' && path[1] == L'\\') return 0;
    Apartment com;
    if (FAILED(com.hr)) return 0;
    wstring p = path;
    if (local(p) == INVALID_FILE_ATTRIBUTES) return 0;
    if (mode == 1) return reveal(p);
    return shell_exec_with_dir(L"open", p.c_str(), nullptr, L"");
} catch (...) { return 0; }

extern "C" int fm_copy_text(PCWSTR text) noexcept {
    if (!interactive || !text) return 0;
    size_t len = wcsnlen_s(text, 65536);
    if (!OpenClipboard(nullptr)) return 0;
    bool ok = false;
    if (EmptyClipboard()) {
        HGLOBAL mem = GlobalAlloc(GMEM_MOVEABLE, (len + 1) * sizeof(wchar_t));
        if (mem) {
            if (auto *dst = static_cast<wchar_t *>(GlobalLock(mem))) {
                memcpy(dst, text, len * sizeof(wchar_t));
                dst[len] = L'\0';
                GlobalUnlock(mem);
                ok = SetClipboardData(CF_UNICODETEXT, mem) != nullptr;
            }
            if (!ok) GlobalFree(mem);
        }
    }
    CloseClipboard();
    return ok ? 1 : 0;
}
extern "C" int fm_power_action(int kind) noexcept{
    if(!interactive||kind<0||kind>3)return 0;
    if(kind==0)return LockWorkStation()!=FALSE;
    HANDLE token=nullptr;
    if(!OpenProcessToken(GetCurrentProcess(),TOKEN_ADJUST_PRIVILEGES|TOKEN_QUERY,&token))return 0;
    TOKEN_PRIVILEGES enable{},old{};
    enable.PrivilegeCount=1;
    enable.Privileges[0].Attributes=SE_PRIVILEGE_ENABLED;
    DWORD size=sizeof(old);
    bool ok=LookupPrivilegeValueW(nullptr,SE_SHUTDOWN_NAME,&enable.Privileges[0].Luid)&&
        AdjustTokenPrivileges(token,FALSE,&enable,sizeof(old),&old,&size)&&GetLastError()==ERROR_SUCCESS;
    if(ok){
        ok=kind==1?SetSuspendState(FALSE,FALSE,FALSE)!=FALSE:
            ExitWindowsEx(kind==2?EWX_POWEROFF:EWX_REBOOT,SHTDN_REASON_MAJOR_OTHER|SHTDN_REASON_MINOR_OTHER|SHTDN_REASON_FLAG_PLANNED)!=FALSE;
        AdjustTokenPrivileges(token,FALSE,&old,0,nullptr,nullptr);
    }
    CloseHandle(token);
    return ok;
}



extern "C" int fm_default_locale_info(wchar_t *country, wchar_t *zone) noexcept
{
    DYNAMIC_TIME_ZONE_INFORMATION info{};
    if (GetDynamicTimeZoneInformation(&info) != TIME_ZONE_ID_INVALID)
        wcscpy_s(zone, 128, info.TimeZoneKeyName);
    GetGeoInfoW(GetUserGeoID(GEOCLASS_NATION), GEO_ISO2, country, 4, 0);
    wchar_t measure[4]{};
    return GetLocaleInfoEx(LOCALE_NAME_USER_DEFAULT, LOCALE_IMEASURE, measure, 4) &&
           measure[0] == L'1';
}

extern "C" int fm_local_date() noexcept
{
    SYSTEMTIME t{};
    GetLocalTime(&t);
    return t.wYear * 10000 + t.wMonth * 100 + t.wDay;
}

extern "C" int fm_pictures(wchar_t *path) noexcept
{
    PWSTR raw = nullptr;
    auto hr = SHGetKnownFolderPath(FOLDERID_Pictures, KF_FLAG_DONT_VERIFY, nullptr, &raw);
    bool ok = SUCCEEDED(hr) && raw && wcslen(raw) < 32768;
    if (ok)
        wcscpy_s(path, 32768, raw);
    CoTaskMemFree(raw);
    return ok;
}

// The geometry kernel has no HWND dependency. Rust tests exercise this same
// code with synthetic work areas, non-client metrics and drag rectangles.
namespace resize {
struct Limits {
    LONG work_w, work_h, nc_w, nc_h;
    UINT dpi;
    int first, last;
    LONG min_h;
    bool phone;

    LONG pixels(double dip) const { return std::lround(dip * dpi / 96.); }
    double logical(LONG px) const { return px * 96. / dpi; }
    // Two 58-DIP steps per column, minus the trailing gap, plus launcher chrome.
    LONG width(int k) const { return nc_w + pixels(116. * k + 78. + (phone ? 270. : 0.)); }
    int nearest(LONG outer) const {
        return std::clamp(int(std::round((logical(outer - nc_w) - 78. - (phone ? 270. : 0.)) / 116.)), first, last);
    }
    void initialize(float minimum) {
        if (width(first) > work_w) phone = false;
        min_h = std::min(work_h, nc_h + pixels(minimum));
        // Compare whole rounded widths, never accumulate rounded step sizes.
        last = first;
        while (last < 32767 && width(last + 1) <= work_w) ++last;
    }
    LONG snapped(int k) const { return std::min(work_w, width(std::clamp(k, first, last))); }
    void size(RECT& r, WPARAM edge) const {
        LONG w = snapped(nearest(r.right - r.left));
        LONG h = std::clamp(r.bottom - r.top, min_h, work_h);
        if (edge == WMSZ_LEFT || edge == WMSZ_TOPLEFT || edge == WMSZ_BOTTOMLEFT)
            r.left = r.right - w;
        else r.right = r.left + w;
        if (edge == WMSZ_TOP || edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT)
            r.top = r.bottom - h;
        else r.bottom = r.top + h;
    }
};
struct Window {
    HWND hwnd{};
    int first{};
    float minimum{};
    bool phone{};
    bool dragging{};
};
static thread_local Window active;
static bool metrics(HWND hwnd, Limits& m, RECT& work) {
    MONITORINFO mi{sizeof(mi)};
    if (!GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mi)) return false;
    work = mi.rcWork;
    RECT nc{};
    UINT dpi = GetDpiForWindow(hwnd);
    if (!dpi || !AdjustWindowRectExForDpi(&nc, GetWindowLongW(hwnd, GWL_STYLE),
            GetMenu(hwnd) != nullptr, GetWindowLongW(hwnd, GWL_EXSTYLE), dpi)) return false;
    m = {work.right-work.left, work.bottom-work.top, nc.right-nc.left, nc.bottom-nc.top,
         dpi, active.first, active.first, 0, active.phone};
    m.initialize(active.minimum);
    return true;
}
static void fit(HWND hwnd, int columns = 0) {
    RECT work, r;
    Limits m;
    if (IsIconic(hwnd) || IsZoomed(hwnd) || !GetWindowRect(hwnd, &r) || !metrics(hwnd, m, work)) return;
    if (columns) r.right = r.left + m.snapped(columns);
    m.size(r, WMSZ_BOTTOMRIGHT);
    LONG w = r.right-r.left, h = r.bottom-r.top;
    SetWindowPos(hwnd, nullptr, std::clamp(r.left, work.left, work.right-w),
        std::clamp(r.top, work.top, work.bottom-h), w, h, SWP_NOZORDER | SWP_NOACTIVATE);
}
static LRESULT CALLBACK subclass(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp, UINT_PTR id, DWORD_PTR) {
    Limits m;
    RECT work;
    switch (msg) {
    case WM_GETMINMAXINFO: {
        auto result = DefSubclassProc(hwnd, msg, wp, lp);
        if (metrics(hwnd, m, work)) {
            auto& info = *reinterpret_cast<MINMAXINFO*>(lp);
            info.ptMinTrackSize = {m.snapped(m.first), m.min_h};
            info.ptMaxTrackSize = {m.snapped(m.last), m.work_h};
            info.ptMaxSize = info.ptMaxTrackSize;
            MONITORINFO mi{sizeof(mi)};
            if (GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mi))
                info.ptMaxPosition = {work.left-mi.rcMonitor.left, work.top-mi.rcMonitor.top};
        }
        return result;
    }
    case WM_SIZING:
        if (metrics(hwnd, m, work)) {
            m.size(*reinterpret_cast<RECT*>(lp), wp);
            return TRUE;
        }
        break;
    case WM_ENTERSIZEMOVE: active.dragging = true; break;
    case WM_EXITSIZEMOVE:
        active.dragging = false;
        fit(hwnd);
        break;
    case WM_DPICHANGED:
    case WM_DISPLAYCHANGE:
    case WM_SETTINGCHANGE: {
        auto result = DefSubclassProc(hwnd, msg, wp, lp);
        if (!active.dragging && (msg != WM_SETTINGCHANGE || wp == SPI_SETWORKAREA)) fit(hwnd);
        return result;
    }
    case WM_NCDESTROY:
        RemoveWindowSubclass(hwnd, subclass, id);
        active = {};
        break;
    }
    return DefSubclassProc(hwnd, msg, wp, lp);
}
static BOOL CALLBACK find_launcher(HWND hwnd, LPARAM) {
    DWORD pid{};
    wchar_t title[64]{};
    if (GetWindowThreadProcessId(hwnd, &pid) == GetCurrentThreadId() &&
        pid == GetCurrentProcessId() && !GetWindow(hwnd, GW_OWNER) &&
        (GetWindowLongW(hwnd, GWL_STYLE) & WS_THICKFRAME) &&
        GetWindowTextW(hwnd, title, 64) && wcscmp(title, L"WindowSill") == 0 &&
        SetWindowSubclass(hwnd, subclass, 1, 0)) {
        active.hwnd = hwnd;
        return FALSE;
    }
    return TRUE;
}
}
extern "C" int fm_install_resize_snap(uint32_t first, float minimum, int phone) noexcept {
    using namespace resize;
    if (active.hwnd) return 1;
    active = {nullptr, int(first), minimum, phone != 0};
    EnumThreadWindows(GetCurrentThreadId(), find_launcher, 0);
    if (!active.hwnd) return 0;
    // Rune created the client from the saved DIP dimensions.
    fit(active.hwnd);
    return 1;
}
extern "C" void fm_set_resize_phone(int phone, int adjust) noexcept {
    using namespace resize;
    auto hwnd = active.hwnd;
    if (!hwnd || active.phone == (phone != 0)) return;
    if (adjust && IsZoomed(hwnd)) ShowWindow(hwnd, SW_RESTORE);
    Limits m;
    RECT r, work;
    int columns = adjust && metrics(hwnd, m, work) && GetWindowRect(hwnd, &r)
        ? m.nearest(r.right-r.left) : 0;
    active.phone = phone != 0;
    if (columns) fit(hwnd, columns);
}
extern "C" int fm_current_window_size(float* w, float* h) noexcept {
    using namespace resize;
    auto hwnd = active.hwnd;
    RECT r;
    if (active.dragging) return -1;
    if (!hwnd || IsIconic(hwnd) || IsZoomed(hwnd) || !GetClientRect(hwnd, &r)) return 0;
    UINT dpi = GetDpiForWindow(hwnd);
    if (!dpi) return 0;
    *w = r.right * 96.f / dpi;
    *h = r.bottom * 96.f / dpi;
    return 1;
}
extern "C" void fm_snap_rect(RECT* r, UINT edge, UINT dpi, LONG work_w, LONG work_h,
                             LONG nc_w, LONG nc_h, int phone) noexcept {
    resize::Limits m{work_w, work_h, nc_w, nc_h, dpi, 3, 3, 0, phone != 0};
    m.initialize(440);
    m.size(*r, edge);
}
