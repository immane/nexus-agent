#include "../owned_server.h"
#include "../tray.h"

int main() {
    nxa::desktop::OwnedServer server;
    nxa::desktop::Tray tray;
    std::uint16_t port = 8471;
    std::wstring url = L"not a login URL";
    // An unowned endpoint must never be consulted, even if the output
    // buffers contain a value that could be mistaken for a prior session.
    return !tray.Available() && FAILED(server.Poll(port)) && !port &&
           FAILED(server.IssueLoginUrl(url)) && url.empty() &&
           SUCCEEDED(server.Stop()) ? 0 : 1;
}
