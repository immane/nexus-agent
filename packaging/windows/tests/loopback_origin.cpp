#include "../loopback_origin.h"

#include <cstdio>
#include <initializer_list>

int main() {
    const auto origin = nxa::desktop::LoopbackOrigin(8471);
    for (const auto* url : {
             L"http://127.0.0.1:8471/",
             L"http://127.0.0.1:8471/?desktop=app#nxa-login=synthetic",
             L"http://127.0.0.1:8471/projects",
         }) {
        if (!nxa::desktop::IsWorkspaceNavigation(url, origin)) {
            std::fputs("expected workspace navigation to be allowed\n", stderr);
            return 1;
        }
    }
    for (const auto* url : {
             L"http://127.0.0.1:84710/",
             L"http://127.0.0.1:8471@outside.invalid/",
             L"http://127.0.0.1:8471\\outside.invalid/",
             L"http://127.0.0.1:8471/\npath",
             L"http://localhost:8471/",
             L"http://[::1]:8471/",
             L"https://127.0.0.1:8471/",
             L"file:///test",
             L"javascript:void(0)",
         }) {
        if (nxa::desktop::IsWorkspaceNavigation(url, origin)) {
            std::fputs("expected non-workspace navigation to be denied\n", stderr);
            return 1;
        }
    }
}
