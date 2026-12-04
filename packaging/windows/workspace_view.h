#pragma once

#include <windows.h>

#include <cstdint>
#include <functional>
#include <memory>

namespace nxa::desktop {

// STA-only. The caller owns the parent HWND and must close the view before
// destroying it. The UI layer supplies an already bound private profile path
// and the verified, owned Server's port, not browser or project input.
class WorkspaceView {
public:
    WorkspaceView() = default;
    ~WorkspaceView();
    WorkspaceView(const WorkspaceView&) = delete;
    WorkspaceView& operator=(const WorkspaceView&) = delete;

    static HRESULT CheckRuntime();

    // Setup failures are returned synchronously or delivered once to ready.
    // On successful completion, the launcher can start its one-use login.
    HRESULT Open(HWND parent, const wchar_t* profile, std::uint16_t port,
                 std::function<void(HRESULT)> ready);
    HRESULT Navigate(const wchar_t* url) const;
    void Resize() const;
    void Close();

private:
    struct State;
    std::shared_ptr<State> state_;
};

}  // namespace nxa::desktop
