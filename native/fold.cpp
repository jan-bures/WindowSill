// Mobile companion status. Use only the caller's own COM/WinRT identity.
// No load-from-path, private app data, account properties, active device requests or discovery.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <roapi.h>
#include <winstring.h>
#include <bluetoothapis.h>
#include <shlwapi.h>
#include <winrt/Windows.Foundation.Collections.h>
#include <winrt/Windows.System.Power.h>
#include <winrt/Windows.ApplicationModel.h>
#include <winrt/Windows.ApplicationModel.AppExtensions.h>

namespace
{
bool fold_model(PCWSTR name)
{
    return name && (StrStrIW(name, L"Fold7") || StrStrIW(name, L"Fold 7") || StrStrIW(name, L"SM-F966"));
}
constexpr GUID settingsClass{0xb9fc8025, 0xb6a4, 0x4b6a, {0xae, 0x91, 0x67, 0x16, 0x36, 0x07, 0xdf, 0xca}};
constexpr GUID settingsInterface{
    0x41f905ba, 0x97c9, 0x5f65, {0xaa, 0x4c, 0x47, 0xcd, 0xfb, 0x0c, 0xdc, 0xf6}};
} // namespace
// Classic Bluetooth is an independent OS signal. No inquiry, pairing, connection or GATT reads.
// Return a tri-state plus ambiguity/error. Only one authenticated Fold may supply the state.
extern "C" int fm_fold_bluetooth() noexcept
{
    BLUETOOTH_DEVICE_SEARCH_PARAMS opts{};
    opts.dwSize = sizeof(opts);
    opts.fReturnAuthenticated = TRUE;
    opts.fIssueInquiry = FALSE;
    BLUETOOTH_DEVICE_INFO info{};
    info.dwSize = sizeof(info);
    auto h = BluetoothFindFirstDevice(&opts, &info);
    if (!h)
        return GetLastError() == ERROR_NO_MORE_ITEMS ? -1 : -3;
    int state = -1;
    do
    {
        if (info.fAuthenticated && (fold_model(info.szName)))
        {
            state = state == -1 ? int(info.fConnected != FALSE) : -2;
        }
        info = {};
        info.dwSize = sizeof(info);
    } while (BluetoothFindNextDevice(h, &info));
    auto err = GetLastError();
    BluetoothFindDeviceClose(h);
    return err == ERROR_NO_MORE_ITEMS || err == ERROR_SUCCESS ? state : -3;
}

// Read-only subset of the installed CrossDevice 1.26102.73.0 WinRT metadata.
// The ABI order comes from Do_Abi_*_N in the installed projection. Require
// the declared IID at every interface boundary. No send, connect or write method is exposed.
namespace
{
struct StateReport
{
    int stage, result, battery, charging;
};
struct ReadOperation : IInspectable
{
    virtual HRESULT STDMETHODCALLTYPE reserved0() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved1() = 0;
    virtual HRESULT STDMETHODCALLTYPE GetResults(IInspectable **) = 0;
};
struct ReadView : IInspectable
{
    virtual HRESULT STDMETHODCALLTYPE GetAt(unsigned, IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE Size(unsigned *) = 0;
};
struct Settings : IInspectable
{
    virtual HRESULT STDMETHODCALLTYPE reserved0() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved1() = 0;
    virtual HRESULT STDMETHODCALLTYPE GetAccountsAsync(IInspectable **) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDevicesForAccountAsync(IInspectable *, IInspectable **) = 0;
};
struct Device : IInspectable
{
    virtual HRESULT STDMETHODCALLTYPE reserved0() = 0;
    virtual HRESULT STDMETHODCALLTYPE DisplayName(HSTRING *) = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved2() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved3() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved4() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved5() = 0;
    virtual HRESULT STDMETHODCALLTYPE Status(IInspectable **) = 0;
};
struct Battery : IInspectable
{
    virtual HRESULT STDMETHODCALLTYPE RemainingChargePercent(int *) = 0;
    virtual HRESULT STDMETHODCALLTYPE BatteryStatus(winrt::Windows::System::Power::BatteryStatus *) = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved2() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved3() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved4() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved5() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved6() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved7() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved8() = 0;
    virtual HRESULT STDMETHODCALLTYPE reserved9() = 0;
    virtual HRESULT STDMETHODCALLTYPE SupportedStatus(unsigned *) = 0;
};
struct HText
{
    HSTRING value = nullptr;
    ~HText()
    {
        WindowsDeleteString(value);
    }
    PCWSTR text() const
    {
        return WindowsGetStringRawBuffer(value, nullptr);
    }
};
using Object = winrt::com_ptr<IInspectable>;
template <class T> winrt::com_ptr<T> checked(const Object &obj, PCWSTR name)
{
    if (!obj)
        winrt::throw_hresult(E_POINTER);
    GUID iid{};
    winrt::check_hresult(IIDFromString(name, &iid));
    winrt::com_ptr<T> typed;
    winrt::check_hresult(obj->QueryInterface(iid, typed.put_void()));
    return typed;
}
Object wait_result(const Object &raw, PCWSTR iid)
{
    using namespace winrt::Windows::Foundation;
    auto op = checked<ReadOperation>(raw, iid);
    auto info = raw.as<IAsyncInfo>();
    auto until = GetTickCount64() + 6000;
    while (info.Status() == AsyncStatus::Started)
    {
        if (GetTickCount64() >= until)
            winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_TIMEOUT));
        Sleep(25);
    }
    if (info.Status() == AsyncStatus::Error)
        winrt::throw_hresult(info.ErrorCode());
    if (info.Status() != AsyncStatus::Completed)
        winrt::throw_hresult(E_ABORT);
    Object result;
    winrt::check_hresult(op->GetResults(result.put()));
    return result;
}
template <class T> winrt::com_ptr<T> instance(const GUID &cls, const GUID &iid)
{
    winrt::com_ptr<T> result;
    winrt::check_hresult(CoCreateInstance(cls, nullptr,
                                          CLSCTX_LOCAL_SERVER | CLSCTX_DISABLE_AAA | CLSCTX_NO_CODE_DOWNLOAD,
                                          iid, result.put_void()));
    return result;
}
unsigned count(const winrt::com_ptr<ReadView> &view)
{
    unsigned n = 0;
    winrt::check_hresult(view->Size(&n));
    if (n > 64)
        winrt::throw_hresult(E_BOUNDS);
    return n;
}
void read_status(StateReport &r)
{
    r.stage = 1;
    auto catalog = winrt::Windows::ApplicationModel::AppExtensions::AppExtensionCatalog::Open(
        L"com.microsoft.windows.extension.connecteddevicessettings");
    if (!catalog)
        winrt::throw_hresult(E_NOINTERFACE);
    bool matched = false;
    for (auto const &p : catalog.FindAllAsync().get())
    {
        if (p.Package().Id().FullName() == L"MicrosoftWindows.CrossDevice_1.26102.73.0_x64__cw5n1h2txyewy")
            matched = true;
    }
    if (!matched)
        winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_REVISION_MISMATCH));
    r.stage = 2;
    auto settings = instance<Settings>(settingsClass, settingsInterface);
    r.stage = 3;
    Object pending;
    winrt::check_hresult(settings->GetAccountsAsync(pending.put()));
    r.stage = 4;
    auto accounts = checked<ReadView>(wait_result(pending, L"{b7736db1-1fa9-57a0-9f2e-187fa9455329}"),
                                      L"{e61fe7fb-0a5e-539a-9feb-a0ba9abf7c31}");
    // No names, identifiers, credentials or WebAccount properties are read from accounts.
    // The existing opaque handle is passed back to the same broker.
    winrt::com_ptr<Device> fold;
    unsigned n = count(accounts);
    for (unsigned a = 0; a < n; ++a)
    {
        r.stage = 5;
        Object account, request;
        winrt::check_hresult(accounts->GetAt(a, account.put()));
        if (!account)
            winrt::throw_hresult(E_POINTER);
        winrt::check_hresult(settings->GetDevicesForAccountAsync(account.get(), request.put()));
        r.stage = 6;
        auto devices = checked<ReadView>(wait_result(request, L"{f64c90a5-a6a3-553a-b62e-d8d931ca34e5}"),
                                         L"{21e03c34-9734-5b99-81c8-9f961978c4a6}");
        unsigned size = count(devices);
        for (unsigned i = 0; i < size; ++i)
        {
            r.stage = 7;
            Object item;
            winrt::check_hresult(devices->GetAt(i, item.put()));
            auto device = checked<Device>(item, L"{4ac30bdf-6fc7-54d3-b923-e2088c34ab13}");
            HText name;
            winrt::check_hresult(device->DisplayName(&name.value));
            if (!fold_model(name.text()))
                continue;
            if (fold)
                winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_DUP_NAME));
            fold = device;
        }
    }
    r.stage = 8;
    if (!fold)
        winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_NOT_FOUND));
    r.stage = 9;
    Object status;
    winrt::check_hresult(fold->Status(status.put()));
    auto battery = checked<Battery>(status, L"{7d602e9b-bae9-5a4a-b11d-4071c3dfbac6}");
    unsigned flags = 0;
    winrt::check_hresult(battery->SupportedStatus(&flags));
    // ConnectedDeviceSupportedStatus.Battery == 1 in the pinned projection.
    if (!(flags & 1))
        winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED));
    int percent = -1;
    winrt::check_hresult(battery->RemainingChargePercent(&percent));
    if (percent < 0 || percent > 100)
        winrt::throw_hresult(HRESULT_FROM_WIN32(ERROR_INVALID_DATA));
    r.battery = percent;
    // Do_Abi_get_BatteryStatus_1, same status IID and Battery support bit.
    using State = winrt::Windows::System::Power::BatteryStatus;
    State state{};
    if (SUCCEEDED(battery->BatteryStatus(&state)) &&
        (state == State::Charging || state == State::Idle || state == State::Discharging))
        r.charging = state == State::Charging;
}
} // namespace
extern "C" void fm_fold_read(StateReport *r) noexcept
{
    r->result = RoInitialize(RO_INIT_MULTITHREADED);
    if (FAILED(r->result))
        return;
    try
    {
        read_status(*r);
        r->result = S_OK;
    }
    catch (...)
    {
        r->result = winrt::to_hresult();
    }
    RoUninitialize();
}
