#include "../owned_server.h"
#include "../tray.h"

int main() {
    nxa::desktop::OwnedServer server;
    nxa::desktop::Tray tray;
    nxa::desktop::DesktopReady ready{8471, L"wrong profile"};
    std::wstring url = L"not a login URL";
    // An unowned endpoint must never be consulted, even if the output
    // buffers contain a value that could be mistaken for a prior session.
    return !tray.Available() && FAILED(server.Poll(ready)) && !ready.port && ready.profile.empty() &&
           FAILED(server.IssueLoginUrl(url)) && url.empty() &&
           SUCCEEDED(server.Stop()) ? 0 : 1;
}
