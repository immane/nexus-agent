#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "branding.h"
#include "owned_server.h"
#include "tray.h"
#include "workspace_view.h"

#include <objbase.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <shobjidl.h>
#include <windowsx.h>
#include <wrl/client.h>

#include <chrono>
#include <future>
#include <utility>
#include <vector>

namespace nxa::desktop {
namespace {

constexpr wchar_t kWindowClass[] = L"NXA.Workspace";
constexpr UINT_PTR kTickTimer = 1;
constexpr UINT kChooseProject = WM_APP + 2;
constexpr wchar_t kRuntimePage[] = L"https://developer.microsoft.com/microsoft-edge/webview2/";

enum class Phase { Idle, Spawn, Readiness, WebView, Login, Running, Stop };
enum class Intent { None, Restart, Quit };

struct TaskResult {
    HRESULT status;
    std::wstring login_url;
};

HRESULT PickProject(HWND owner, std::wstring& path) {
    Microsoft::WRL::ComPtr<IFileOpenDialog> picker;
    HRESULT hr = CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER,
                                  IID_PPV_ARGS(&picker));
    DWORD options = 0;
    if (FAILED(hr) || FAILED(hr = picker->GetOptions(&options)) ||
        FAILED(hr = picker->SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM |
                                       FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR)) ||
        FAILED(hr = picker->SetTitle(L"Choose an nxa project folder")) ||
        FAILED(hr = picker->Show(owner))) {
        return hr;
    }
    Microsoft::WRL::ComPtr<IShellItem> item;
    PWSTR selected = nullptr;
    hr = picker->GetResult(&item);
    if (SUCCEEDED(hr)) {
        hr = item->GetDisplayName(SIGDN_FILESYSPATH, &selected);
    }
    if (SUCCEEDED(hr) && selected) {
        path = selected;
    }
    CoTaskMemFree(selected);
    return path.empty() && SUCCEEDED(hr) ? E_UNEXPECTED : hr;
}

class Application {
public:
    int Run(HINSTANCE instance, int show) {
        WNDCLASSW type{};
        type.hInstance = instance;
        type.lpszClassName = kWindowClass;
        type.lpfnWndProc = WindowProc;
        type.hIcon = LoadIconW(instance, MAKEINTRESOURCEW(IDI_NXA));
        type.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        type.hbrBackground = GetSysColorBrush(COLOR_WINDOW);
        if (!RegisterClassW(&type)) {
            return 1;
        }
        HWND created = CreateWindowExW(0, kWindowClass, L"nxa", WS_OVERLAPPEDWINDOW,
                                        CW_USEDEFAULT, CW_USEDEFAULT, 1100, 780, nullptr,
                                        nullptr, instance, this);
        if (!created) {
            return 1;
        }
        const DWORD border = DWMWA_COLOR_NONE;
        DwmSetWindowAttribute(created, DWMWA_BORDER_COLOR, &border, sizeof(border));
        SetWindowPos(created, nullptr, 0, 0, 0, 0,
                     SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        status_ = CreateWindowExW(0, L"STATIC", L"Choose a project to start nxa.",
                                  WS_CHILD | WS_VISIBLE | SS_LEFT, 0, 0, 0, 0,
                                  window_, nullptr, instance, nullptr);
        if (!status_ || !SetTimer(window_, kTickTimer, 100, nullptr)) {
            DestroyWindow(window_);
            return 1;
        }
        SendMessageW(status_, WM_SETFONT, reinterpret_cast<WPARAM>(GetStockObject(DEFAULT_GUI_FONT)),
                     TRUE);
        tray_.Open(window_);
        Layout();
        ShowWindow(window_, show == SW_HIDE ? SW_SHOWNORMAL : show);
        UpdateTray();
        PostMessageW(window_, kChooseProject, 0, 0);

        MSG message{};
        while (GetMessageW(&message, nullptr, 0, 0) > 0) {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        return message.message == WM_QUIT ? static_cast<int>(message.wParam) : 1;
    }

private:
    static LRESULT CALLBACK WindowProc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
        auto* app = reinterpret_cast<Application*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
        if (message == WM_NCCREATE) {
            const auto* incoming = reinterpret_cast<CREATESTRUCTW*>(lparam);
            app = static_cast<Application*>(incoming->lpCreateParams);
            app->window_ = hwnd;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(app));
        }
        return app ? app->Dispatch(hwnd, message, wparam, lparam)
                   : DefWindowProcW(hwnd, message, wparam, lparam);
    }

    LRESULT Dispatch(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
        if (auto action = tray_.OnMessage(message, lparam)) {
            OnAction(*action);
            return 0;
        }
        switch (message) {
        case WM_NCCALCSIZE: {
            auto* bounds = wparam ? &reinterpret_cast<NCCALCSIZE_PARAMS*>(lparam)->rgrc[0]
                                  : reinterpret_cast<RECT*>(lparam);
            if (IsZoomed(hwnd)) {
                MONITORINFO monitor{sizeof(monitor)};
                if (GetMonitorInfoW(MonitorFromRect(bounds, MONITOR_DEFAULTTONEAREST), &monitor)) {
                    *bounds = monitor.rcWork;
                }
            }
            return 0;
        }
        case WM_NCHITTEST:
            return HitTest(hwnd, lparam);
        case WM_SIZE:
            Layout();
            return 0;
        case WM_TIMER:
            if (wparam == kTickTimer) Tick();
            return 0;
        case kChooseProject:
            OnAction(TrayAction::OpenProject);
            return 0;
        case WM_CLOSE:
            if (tray_.Available()) ShowWindow(window_, SW_HIDE);
            else RequestStop(Intent::Quit);
            return 0;
        case WM_DESTROY:
            view_.Close();
            tray_.Close();
            KillTimer(hwnd, kTickTimer);
            PostQuitMessage(0);
            return 0;
        }
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }

    static LRESULT HitTest(HWND hwnd, LPARAM screen) {
        RECT rect{};
        if (IsZoomed(hwnd) || !GetWindowRect(hwnd, &rect)) return HTCLIENT;
        const UINT dpi = GetDpiForWindow(hwnd);
        const int padding = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        const int width = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + padding;
        const int height = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + padding;
        const int x = GET_X_LPARAM(screen), y = GET_Y_LPARAM(screen);
        const bool left = x < rect.left + width, right = x >= rect.right - width;
        if (y < rect.top + height) return left ? HTTOPLEFT : right ? HTTOPRIGHT : HTTOP;
        if (y >= rect.bottom - height) return left ? HTBOTTOMLEFT : right ? HTBOTTOMRIGHT : HTBOTTOM;
        return left ? HTLEFT : right ? HTRIGHT : HTCLIENT;
    }

    void Layout() const {
        RECT bounds{};
        if (status_ && GetClientRect(window_, &bounds)) {
            MoveWindow(status_, 20, 20, bounds.right > 40 ? bounds.right - 40 : 0, 150, TRUE);
        }
        view_.Resize();
    }

    void Status(const wchar_t* text) {
        SetWindowTextW(status_, text);
        ShowWindow(status_, SW_SHOW);
    }

    void UpdateTray() {
        const bool active = phase_ != Phase::Idle && phase_ != Phase::Stop;
        tray_.Update({phase_ == Phase::Running ? TrayService::Running :
                      active ? TrayService::Starting : TrayService::Stopped,
                      intent_ == Intent::None && !dialog_, !project_.empty() && intent_ == Intent::None && !dialog_,
                      false});
    }

    void OnAction(TrayAction action) {
        if (dialog_ && action != TrayAction::Quit) return;
        switch (action) {
        case TrayAction::Open:
            ShowWindow(window_, IsIconic(window_) ? SW_RESTORE : SW_SHOW);
            SetForegroundWindow(window_);
            break;
        case TrayAction::OpenProject:
            Choose();
            break;
        case TrayAction::Restart:
            if (!project_.empty() && intent_ == Intent::None && ConfirmRestart()) {
                RequestStop(Intent::Restart);
            }
            break;
        case TrayAction::About:
            dialog_ = true;
            MessageBoxW(window_, L"nxa Windows Beta\nPath-based isolation has NTFS hard-link limits.",
                        L"About nxa", MB_OK | MB_ICONINFORMATION);
            dialog_ = false;
            break;
        case TrayAction::Quit:
            RequestStop(Intent::Quit);
            break;
        case TrayAction::ViewLog:
            break; // No service-log capture in this build.
        }
    }

    bool ConfirmRestart() {
        if (phase_ == Phase::Idle) return true;
        dialog_ = true;
        const int answer =
            MessageBoxW(window_, L"Restarting stops the current Server and may interrupt active work. Continue?",
                        L"nxa", MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING);
        dialog_ = false;
        return answer == IDYES && intent_ == Intent::None;
    }

    void Choose() {
        if (dialog_ || intent_ != Intent::None || phase_ == Phase::Stop) return;
        OnAction(TrayAction::Open);
        dialog_ = true;
        UpdateTray();
        std::wstring selected;
        const HRESULT status = PickProject(window_, selected);
        dialog_ = false;
        if (intent_ != Intent::None) return;
        UpdateTray();
        if (status == HRESULT_FROM_WIN32(ERROR_CANCELLED)) return;
        if (FAILED(status)) {
            MessageBoxW(window_, L"Could not choose a project folder.", L"nxa", MB_OK | MB_ICONERROR);
            return;
        }
        if (ConfirmRestart()) {
            project_ = std::move(selected);
            RequestStop(Intent::Restart);
        }
    }

    void Start() {
        const HRESULT runtime = WorkspaceView::CheckRuntime();
        if (FAILED(runtime)) {
            const bool missing = runtime == HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND);
            Status(missing ? L"Microsoft Edge WebView2 Evergreen Runtime is required. Install it, then choose Restart Service."
                           : L"WebView2 could not start with the required Evergreen settings.");
            if (missing) {
                dialog_ = true;
                const int answer =
                    MessageBoxW(window_, L"Open Microsoft's WebView2 download page in your default browser?",
                                L"WebView2 Runtime required", MB_YESNO | MB_ICONINFORMATION);
                dialog_ = false;
                if (answer == IDYES && intent_ == Intent::None) {
                    ShellExecuteW(window_, L"open", kRuntimePage, nullptr, nullptr, SW_SHOWNORMAL);
                }
            }
            return;
        }
        Status(L"Starting the Windows Beta Server…");
        phase_ = Phase::Spawn;
        // A Beta-capable Server must recognize this mode explicitly. Older
        // Servers fail on the flag instead of falling back to read/list.
        auto arguments = std::vector<std::wstring>{
            L"--windows-beta", L"--tools", L"real", L"--strict-tools", L"--tools-root", project_};
        worker_ = std::async(std::launch::async, [this, arguments = std::move(arguments)] {
            return TaskResult{server_.Start(arguments), {}};
        });
        UpdateTray();
    }

    void RequestStop(Intent intent) {
        if (intent_ != Intent::Quit) intent_ = intent;
        view_.Close();
        if (!worker_.valid() && !dialog_) BeginStop();
    }

    void BeginStop() {
        phase_ = Phase::Stop;
        SetTimer(window_, kTickTimer, 100, nullptr);
        UpdateTray();
        worker_ = std::async(std::launch::async, [this] {
            return TaskResult{server_.Stop(), {}};
        });
    }

    void Fail(const wchar_t* text) {
        view_.Close();
        Status(text);
        BeginStop();
    }

    void Tick() {
        if (worker_.valid()) {
            if (worker_.wait_for(std::chrono::milliseconds(0)) != std::future_status::ready) return;
            TaskResult result = worker_.get();
            if (phase_ == Phase::Stop) {
                if (dialog_) {
                    // A modal dialog can deliver timer messages. Leave
                    // the window alive until the dialog has returned.
                    phase_ = Phase::Idle;
                    return;
                }
                phase_ = Phase::Idle;
                SetTimer(window_, kTickTimer, 1000, nullptr);
                const Intent intent = std::exchange(intent_, Intent::None);
                if (FAILED(result.status)) {
                    Status(L"The Server exit could not be confirmed. Restart was not attempted.");
                }
                if (intent == Intent::Quit) {
                    DestroyWindow(window_);
                } else if (intent == Intent::Restart && SUCCEEDED(result.status)) {
                    Start();
                }
            } else if (intent_ != Intent::None) {
                BeginStop();
            } else if (phase_ == Phase::Spawn) {
                if (FAILED(result.status)) Fail(L"Could not start the bundled Windows Beta Server.");
                else phase_ = Phase::Readiness;
            } else if (phase_ == Phase::Login) {
                const HRESULT status = SUCCEEDED(result.status) ? view_.Navigate(result.login_url.c_str())
                                                                : result.status;
                if (!result.login_url.empty()) {
                    SecureZeroMemory(result.login_url.data(), result.login_url.size() * sizeof(wchar_t));
                }
                if (FAILED(status)) Fail(L"Could not sign in to the bundled Server.");
                else {
                    phase_ = Phase::Running;
                    SetTimer(window_, kTickTimer, 1000, nullptr);
                    ShowWindow(status_, SW_HIDE);
                }
            }
            UpdateTray();
            return;
        }
        if (intent_ != Intent::None) {
            if (!dialog_) BeginStop();
            return;
        }
        if (phase_ == Phase::Idle || phase_ == Phase::Stop) return;

        DesktopReady ready;
        const HRESULT status = server_.Poll(ready);
        if (FAILED(status)) {
            Fail(phase_ == Phase::Readiness ?
                L"The bundled Server did not report Windows Beta readiness. Check that both executables match and that MXC is available."
                : L"The bundled Server stopped. Choose Restart Service to try again.");
            return;
        }
        if (status == S_FALSE) return;
        if (phase_ == Phase::Readiness) {
            phase_ = Phase::WebView;
            view_result_ = E_PENDING;
            view_deadline_ = GetTickCount64() + 30'000;
            Status(L"Opening the workspace…");
            const HRESULT open = view_.Open(window_, ready.profile.c_str(), ready.port,
                                            [this](HRESULT result) { view_result_ = result; });
            if (FAILED(open)) view_result_ = open;
        } else if (phase_ == Phase::WebView) {
            if (view_result_ == E_PENDING && GetTickCount64() < view_deadline_) return;
            if (FAILED(view_result_)) {
                Fail(L"Could not open the private WebView2 workspace.");
                return;
            }
            phase_ = Phase::Login;
            worker_ = std::async(std::launch::async, [this] {
                TaskResult result{};
                result.status = server_.IssueLoginUrl(result.login_url);
                return result;
            });
        }
    }

    HWND window_ = nullptr;
    HWND status_ = nullptr;
    WorkspaceView view_;
    Tray tray_;
    OwnedServer server_;
    std::future<TaskResult> worker_; // Destroyed before server_; joins pending work.
    std::wstring project_;
    Phase phase_ = Phase::Idle;
    Intent intent_ = Intent::None;
    HRESULT view_result_ = E_PENDING;
    ULONGLONG view_deadline_ = 0;
    bool dialog_ = false;
};

}  // namespace
}  // namespace nxa::desktop

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int show) {
    const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    if (FAILED(com)) {
        MessageBoxW(nullptr, L"Could not initialize the Windows desktop launcher.", L"nxa",
                    MB_OK | MB_ICONERROR);
        return 1;
    }
    int status;
    {
        nxa::desktop::Application app;
        status = app.Run(instance, show);
    }
    CoUninitialize();
    return status;
}
