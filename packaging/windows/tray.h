#pragma once

#include <windows.h>

#include <optional>

namespace nxa::desktop {

enum class TrayService { Stopped, Starting, Running };
enum class TrayAction { Open = 1, OpenProject, Restart, ViewLog, About, Quit };

struct TrayState {
    TrayService service = TrayService::Stopped;
    bool can_choose_project = false;
    bool can_restart = false;
    bool has_log = false;
};

// One icon bound to a top-level launcher window. Call Close before destroying
// the window. Only the launcher dispatches actions and owns the Server.
class Tray {
public:
    Tray() = default;
    ~Tray();
    Tray(const Tray&) = delete;
    Tray& operator=(const Tray&) = delete;

    bool Open(HWND window);
    void Update(TrayState state);
    bool Available() const { return installed_; }
    std::optional<TrayAction> OnMessage(UINT message, LPARAM event);
    void Close();

private:
    bool AddIcon();
    std::optional<TrayAction> ShowMenu();

    HWND window_ = nullptr;
    HICON icon_ = nullptr;
    UINT taskbar_created_ = 0;
    bool installed_ = false;
    TrayState state_{};
};

}  // namespace nxa::desktop
