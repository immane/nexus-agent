#pragma once

#include <windows.h>

#include <cstdint>
#include <memory>
#include <span>
#include <string>

namespace nxa::desktop {

struct DesktopReady {
    std::uint16_t port = 0;
    std::wstring profile;
};

// Serialized by the desktop owner; not callable by Web content. Start
// accepts only launcher-selected Server arguments. Poll and Stop never
// discover or act on another listener or process.
class OwnedServer {
public:
    OwnedServer();
    ~OwnedServer();
    OwnedServer(const OwnedServer&) = delete;
    OwnedServer& operator=(const OwnedServer&) = delete;

    HRESULT Start(std::span<const std::wstring> arguments);
    // S_FALSE while starting, S_OK once ready. On failure the job is closed;
    // call Stop to confirm the Server exit before attempting a restart.
    HRESULT Poll(DesktopReady& ready);
    // Synchronous, direct loopback only. Call off the window's UI thread.
    HRESULT IssueLoginUrl(std::wstring& url) const;
    // Waits at most five seconds for the owned Server, not its descendants'
    // cleanup receipts. Call off the window's UI thread.
    HRESULT Stop();

private:
    struct State;
    std::unique_ptr<State> state_;
};

}  // namespace nxa::desktop
