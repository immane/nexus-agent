#define WIN32_LEAN_AND_MEAN
#include "tray.h"

#include "branding.h"

#include <shellapi.h>
#include <strsafe.h>

namespace nxa::desktop {
namespace {

constexpr UINT kIcon = 1;
constexpr UINT kTrayMessage = WM_APP + 1;

const wchar_t* Status(TrayService state) {
    switch (state) {
    case TrayService::Starting: return L"Service Starting";
    case TrayService::Running: return L"Service Running";
    case TrayService::Stopped: return L"Service Stopped";
    }
    return L"Service Stopped";
}

NOTIFYICONDATAW IconData(HWND window) {
    NOTIFYICONDATAW data{};
    data.cbSize = sizeof(data);
    data.hWnd = window;
    data.uID = kIcon;
    return data;
}

}  // namespace

Tray::~Tray() {
    Close();
}

bool Tray::Open(HWND window) {
    if (window_ || !IsWindow(window)) {
        return false;
    }
    window_ = window;
    taskbar_created_ = RegisterWindowMessageW(L"TaskbarCreated");
    icon_ = static_cast<HICON>(LoadImageW(GetModuleHandleW(nullptr),
        MAKEINTRESOURCEW(IDI_NXA), IMAGE_ICON, GetSystemMetrics(SM_CXSMICON),
        GetSystemMetrics(SM_CYSMICON), LR_DEFAULTCOLOR));
    if (!icon_ || !taskbar_created_ || !AddIcon()) {
        Close();
        return false;
    }
    return true;
}

bool Tray::AddIcon() {
    auto data = IconData(window_);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = kTrayMessage;
    data.hIcon = icon_;
    StringCchPrintfW(data.szTip, ARRAYSIZE(data.szTip), L"nxa — %ls", Status(state_.service));
    if (!Shell_NotifyIconW(NIM_ADD, &data)) {
        return false;
    }
    data.uVersion = NOTIFYICON_VERSION_4;
    if (!Shell_NotifyIconW(NIM_SETVERSION, &data)) {
        Shell_NotifyIconW(NIM_DELETE, &data);
        return false;
    }
    installed_ = true;
    return true;
}

void Tray::Update(TrayState state) {
    state_ = state;
    if (installed_) {
        auto data = IconData(window_);
        data.uFlags = NIF_TIP | NIF_SHOWTIP;
        StringCchPrintfW(data.szTip, ARRAYSIZE(data.szTip), L"nxa — %ls", Status(state_.service));
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

std::optional<TrayAction> Tray::OnMessage(UINT message, LPARAM event) {
    if (!window_) {
        return std::nullopt;
    }
    if (message == taskbar_created_) {
        installed_ = false;
        // Explorer has discarded its icons. If it can't restore ours, keep
        // the launcher reachable through its top-level window.
        if (!AddIcon() && !IsWindowVisible(window_)) {
            ShowWindow(window_, SW_SHOW);
        }
        return std::nullopt;
    }
    if (message != kTrayMessage || !installed_ || HIWORD(event) != kIcon) {
        return std::nullopt;
    }
    switch (LOWORD(event)) {
    case WM_LBUTTONUP:
    case NIN_SELECT:
    case NIN_KEYSELECT:
        return TrayAction::Open;
    case WM_CONTEXTMENU:
        return ShowMenu();
    default:
        return std::nullopt;
    }
}

std::optional<TrayAction> Tray::ShowMenu() {
    HMENU menu = CreatePopupMenu();
    if (!menu) {
        return std::nullopt;
    }
    auto item = [menu](TrayAction action, const wchar_t* text, bool enabled = true) {
        return AppendMenuW(menu, MF_STRING | (enabled ? MF_ENABLED : MF_GRAYED),
                           static_cast<UINT_PTR>(action), text) != FALSE;
    };
    if (!AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, Status(state_.service)) ||
        !AppendMenuW(menu, MF_SEPARATOR, 0, nullptr) ||
        !item(TrayAction::Open, L"Open nxa") ||
        !item(TrayAction::OpenProject, L"Open Project…", state_.can_choose_project) ||
        !item(TrayAction::Restart, L"Restart Service", state_.can_restart) ||
        !item(TrayAction::ViewLog, L"View Service Log", state_.has_log) ||
        !AppendMenuW(menu, MF_SEPARATOR, 0, nullptr) ||
        !item(TrayAction::About, L"About nxa") ||
        !item(TrayAction::Quit, L"Quit nxa")) {
        DestroyMenu(menu);
        return std::nullopt;
    }
    SetMenuDefaultItem(menu, static_cast<UINT>(TrayAction::Open), FALSE);

    NOTIFYICONIDENTIFIER identifier{};
    identifier.cbSize = sizeof(identifier);
    identifier.hWnd = window_;
    identifier.uID = kIcon;
    RECT rect{};
    POINT anchor{};
    if (SUCCEEDED(Shell_NotifyIconGetRect(&identifier, &rect))) {
        anchor = {rect.left, rect.top};
    } else if (!GetCursorPos(&anchor)) {
        DestroyMenu(menu);
        return std::nullopt;
    }
    SetForegroundWindow(window_);
    const UINT command = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                                           anchor.x, anchor.y, window_, nullptr);
    // Let the notification area regain focus when the menu is dismissed.
    PostMessageW(window_, WM_NULL, 0, 0);
    auto data = IconData(window_);
    Shell_NotifyIconW(NIM_SETFOCUS, &data);
    DestroyMenu(menu);
    if (command >= static_cast<UINT>(TrayAction::Open) &&
        command <= static_cast<UINT>(TrayAction::Quit)) {
        return static_cast<TrayAction>(command);
    }
    return std::nullopt;
}

void Tray::Close() {
    if (installed_) {
        auto data = IconData(window_);
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
    if (icon_) {
        DestroyIcon(icon_);
    }
    window_ = nullptr;
    icon_ = nullptr;
    installed_ = false;
    taskbar_created_ = 0;
}

}  // namespace nxa::desktop
