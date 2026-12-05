#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "workspace_view.h"

#include "loopback_origin.h"

#include <objbase.h>
#include <WebView2.h>
#include <WebView2EnvironmentOptions.h>
#include <wrl.h>

#include <utility>

namespace nxa::desktop {
namespace {

using Microsoft::WRL::Callback;
using Microsoft::WRL::ComPtr;
using Microsoft::WRL::Make;

bool HasWebViewOverride() {
    // Refuse inherited overrides rather than silently honoring settings that
    // can change the profile, runtime, browser arguments, or debugger.
    for (const wchar_t* name : {
             L"WEBVIEW2_BROWSER_EXECUTABLE_FOLDER",
             L"WEBVIEW2_USER_DATA_FOLDER",
             L"WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
             L"WEBVIEW2_RELEASE_CHANNEL_PREFERENCE",
             L"WEBVIEW2_CHANNEL_SEARCH_KIND",
             L"WEBVIEW2_RELEASE_CHANNELS",
             L"WEBVIEW2_WAIT_FOR_SCRIPT_DEBUGGER",
             L"WEBVIEW2_PIPE_FOR_SCRIPT_DEBUGGER",
         }) {
        SetLastError(ERROR_SUCCESS);
        if (GetEnvironmentVariableW(name, nullptr, 0) != 0 ||
            GetLastError() != ERROR_ENVVAR_NOT_FOUND) {
            return true;
        }
    }
    return false;
}

HRESULT StableOptions(ComPtr<ICoreWebView2EnvironmentOptions>& options) {
    if (HasWebViewOverride()) {
        return HRESULT_FROM_WIN32(ERROR_INVALID_ENVIRONMENT);
    }
    auto implementation = Make<CoreWebView2EnvironmentOptions>();
    if (!implementation) {
        return E_OUTOFMEMORY;
    }
    ComPtr<ICoreWebView2EnvironmentOptions7> channels;
    HRESULT hr = implementation.As(&channels);
    if (FAILED(hr) ||
        FAILED(hr = channels->put_ReleaseChannels(COREWEBVIEW2_RELEASE_CHANNELS_STABLE))) {
        return hr;
    }
    return implementation.As(&options);
}

bool InstalledRuntimeVersion(const wchar_t* version) {
    // Edge preview channel strings have a nonnumeric channel suffix.
    if (!version || !*version) {
        return false;
    }
    for (; *version; ++version) {
        if ((*version < L'0' || *version > L'9') && *version != L'.') {
            return false;
        }
    }
    return true;
}

HRESULT CheckEnvironment(ICoreWebView2Environment* environment, const std::wstring& profile) {
    LPWSTR version = nullptr;
    HRESULT hr = environment->get_BrowserVersionString(&version);
    const bool stable = SUCCEEDED(hr) && InstalledRuntimeVersion(version);
    CoTaskMemFree(version);
    if (!stable) {
        return HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED);
    }
    ComPtr<ICoreWebView2Environment7> with_profile;
    hr = environment->QueryInterface(IID_PPV_ARGS(&with_profile));
    if (FAILED(hr)) {
        return hr;
    }
    LPWSTR reported = nullptr;
    hr = with_profile->get_UserDataFolder(&reported);
    const bool matches = SUCCEEDED(hr) && reported &&
        CompareStringOrdinal(reported, -1, profile.c_str(), -1, TRUE) == CSTR_EQUAL;
    CoTaskMemFree(reported);
    return matches ? S_OK : E_ACCESSDENIED;
}

void PublishWindowState(ICoreWebView2* view, HWND parent) {
    view->PostWebMessageAsString(IsZoomed(parent) ? L"nxa-window:maximized" : L"nxa-window:restored");
}

HRESULT RestrictWorkspace(ICoreWebView2* view, const std::wstring& origin, HWND parent) {
    ComPtr<ICoreWebView2Settings> settings;
    HRESULT hr = view->get_Settings(&settings);
    if (FAILED(hr) ||
        FAILED(hr = settings->put_AreHostObjectsAllowed(FALSE)) ||
        FAILED(hr = settings->put_IsWebMessageEnabled(TRUE)) ||
        FAILED(hr = settings->put_AreDevToolsEnabled(FALSE)) ||
        FAILED(hr = settings->put_AreDefaultContextMenusEnabled(FALSE))) {
        return hr;
    }
    ComPtr<ICoreWebView2Settings4> form_storage;
    hr = settings.As(&form_storage);
    if (FAILED(hr) ||
        FAILED(hr = form_storage->put_IsPasswordAutosaveEnabled(FALSE)) ||
        FAILED(hr = form_storage->put_IsGeneralAutofillEnabled(FALSE))) {
        return hr;
    }
    ComPtr<ICoreWebView2Settings9> chrome;
    hr = settings.As(&chrome);
    if (FAILED(hr) || FAILED(hr = chrome->put_IsNonClientRegionSupportEnabled(TRUE))) {
        return hr;
    }

    EventRegistrationToken token{};
    hr = view->add_WebMessageReceived(
        Callback<ICoreWebView2WebMessageReceivedEventHandler>(
            [origin, parent](ICoreWebView2* sender, ICoreWebView2WebMessageReceivedEventArgs* args) {
                LPWSTR source = nullptr;
                const HRESULT result = args->get_Source(&source);
                const bool local = SUCCEEDED(result) && source && IsWorkspaceNavigation(source, origin);
                CoTaskMemFree(source);
                if (!local) return S_OK;
                LPWSTR raw = nullptr;
                if (SUCCEEDED(args->TryGetWebMessageAsString(&raw)) && raw) {
                    const std::wstring_view action(raw);
                    if (action == L"nxa-window:minimize") PostMessageW(parent, WM_SYSCOMMAND, SC_MINIMIZE, 0);
                    else if (action == L"nxa-window:toggle-maximize") {
                        PostMessageW(parent, WM_SYSCOMMAND, IsZoomed(parent) ? SC_RESTORE : SC_MAXIMIZE, 0);
                    } else if (action == L"nxa-window:close") PostMessageW(parent, WM_CLOSE, 0, 0);
                    else if (action == L"nxa-window:state") PublishWindowState(sender, parent);
                }
                CoTaskMemFree(raw);
                return S_OK;
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    hr = view->add_NavigationStarting(
        Callback<ICoreWebView2NavigationStartingEventHandler>(
            [origin](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* args) {
                LPWSTR url = nullptr;
                const HRESULT result = args->get_Uri(&url);
                const bool allowed = SUCCEEDED(result) && url && IsWorkspaceNavigation(url, origin);
                CoTaskMemFree(url);
                return allowed ? S_OK : args->put_Cancel(TRUE);
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    hr = view->add_FrameNavigationStarting(
        Callback<ICoreWebView2NavigationStartingEventHandler>(
            [](ICoreWebView2*, ICoreWebView2NavigationStartingEventArgs* args) {
                return args->put_Cancel(TRUE);
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    hr = view->add_NewWindowRequested(
        Callback<ICoreWebView2NewWindowRequestedEventHandler>(
            [](ICoreWebView2*, ICoreWebView2NewWindowRequestedEventArgs* args) {
                return args->put_Handled(TRUE);
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    hr = view->add_PermissionRequested(
        Callback<ICoreWebView2PermissionRequestedEventHandler>(
            [](ICoreWebView2*, ICoreWebView2PermissionRequestedEventArgs* args) {
                return args->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    ComPtr<ICoreWebView2_4> downloads;
    hr = view->QueryInterface(IID_PPV_ARGS(&downloads));
    if (FAILED(hr)) {
        return hr;
    }
    hr = downloads->add_DownloadStarting(
        Callback<ICoreWebView2DownloadStartingEventHandler>(
            [](ICoreWebView2*, ICoreWebView2DownloadStartingEventArgs* args) {
                return args->put_Cancel(TRUE);
            }).Get(),
        &token);
    if (FAILED(hr)) {
        return hr;
    }
    ComPtr<ICoreWebView2_18> external;
    hr = view->QueryInterface(IID_PPV_ARGS(&external));
    if (FAILED(hr)) {
        return hr;
    }
    return external->add_LaunchingExternalUriScheme(
        Callback<ICoreWebView2LaunchingExternalUriSchemeEventHandler>(
            [](ICoreWebView2*, ICoreWebView2LaunchingExternalUriSchemeEventArgs* args) {
                return args->put_Cancel(TRUE);
            }).Get(),
        &token);
}

}  // namespace

struct WorkspaceView::State {
    HWND parent;
    std::wstring origin;
    std::wstring profile;
    std::function<void(HRESULT)> ready;
    ComPtr<ICoreWebView2Controller> controller;
    ComPtr<ICoreWebView2> view;

    void Close() {
        if (controller) {
            controller->Close();
            view.Reset();
            controller.Reset();
        }
    }

    void Complete(HRESULT hr) {
        if (FAILED(hr)) {
            Close();
        }
        if (auto callback = std::exchange(ready, nullptr)) {
            callback(hr);
        }
    }

    HRESULT Attach(ICoreWebView2Controller* created) {
        controller = created;
        HRESULT hr = controller->get_CoreWebView2(&view);
        if (FAILED(hr) || FAILED(hr = RestrictWorkspace(view.Get(), origin, parent))) {
            return hr;
        }
        RECT bounds{};
        if (!GetClientRect(parent, &bounds)) {
            return E_FAIL;
        }
        hr = controller->put_Bounds(bounds);
        return FAILED(hr) ? hr : controller->put_IsVisible(TRUE);
    }
};

WorkspaceView::~WorkspaceView() {
    Close();
}

HRESULT WorkspaceView::CheckRuntime() {
    ComPtr<ICoreWebView2EnvironmentOptions> options;
    HRESULT hr = StableOptions(options);
    if (FAILED(hr)) {
        return hr;
    }
    LPWSTR version = nullptr;
    hr = GetAvailableCoreWebView2BrowserVersionStringWithOptions(nullptr, options.Get(), &version);
    const bool stable = SUCCEEDED(hr) && InstalledRuntimeVersion(version);
    CoTaskMemFree(version);
    if (FAILED(hr)) {
        return hr;
    }
    return stable ? S_OK : HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND);
}

HRESULT WorkspaceView::Open(HWND parent, const wchar_t* profile, std::uint16_t port,
                            std::function<void(HRESULT)> ready) {
    if (state_ || !IsWindow(parent) || !profile || !*profile || !port || !ready) {
        return E_INVALIDARG;
    }
    ComPtr<ICoreWebView2EnvironmentOptions> options;
    HRESULT hr = StableOptions(options);
    if (FAILED(hr)) {
        return hr;
    }
    state_ = std::make_shared<State>(State{
        parent, LoopbackOrigin(port), profile, std::move(ready), {}, {}});
    std::weak_ptr<State> weak = state_;
    hr = CreateCoreWebView2EnvironmentWithOptions(
        nullptr, state_->profile.c_str(), options.Get(),
        Callback<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
            [weak](HRESULT result, ICoreWebView2Environment* environment) -> HRESULT {
                auto state = weak.lock();
                if (!state) {
                    return S_OK;
                }
                if (FAILED(result) || !environment) {
                    state->Complete(FAILED(result) ? result : E_UNEXPECTED);
                    return S_OK;
                }
                result = CheckEnvironment(environment, state->profile);
                if (FAILED(result)) {
                    state->Complete(result);
                    return S_OK;
                }
                result = environment->CreateCoreWebView2Controller(
                    state->parent,
                    Callback<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                        [weak](HRESULT status, ICoreWebView2Controller* controller) -> HRESULT {
                            if (auto current = weak.lock()) {
                                if (SUCCEEDED(status)) {
                                    status = controller ? current->Attach(controller) : E_UNEXPECTED;
                                }
                                current->Complete(status);
                            } else if (controller) {
                                controller->Close();
                            }
                            return S_OK;
                        }).Get());
                if (FAILED(result)) {
                    state->Complete(result);
                }
                return S_OK;
            }).Get());
    if (FAILED(hr)) {
        Close();
    }
    return hr;
}

HRESULT WorkspaceView::Navigate(const wchar_t* url) const {
    if (!state_ || !state_->view || !url || !IsWorkspaceNavigation(url, state_->origin)) {
        return E_ACCESSDENIED;
    }
    return state_->view->Navigate(url);
}

void WorkspaceView::Resize() const {
    RECT bounds{};
    if (state_ && state_->controller && GetClientRect(state_->parent, &bounds)) {
        state_->controller->put_Bounds(bounds);
        if (state_->view) PublishWindowState(state_->view.Get(), state_->parent);
    }
}

void WorkspaceView::Close() {
    if (auto state = std::exchange(state_, nullptr)) {
        state->ready = nullptr;
        state->Close();
    }
}

}  // namespace nxa::desktop
