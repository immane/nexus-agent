#include "../server_ready.h"

#include <cstdio>
#include <initializer_list>

int main() {
    if (nxa::desktop::ParseServerReady("NXA_DESKTOP_READY_V1 8471\n") != 8471 ||
        nxa::desktop::ParseServerReady("NXA_DESKTOP_READY_V1 65535\n") != 65535) {
        std::fputs("expected valid ephemeral port\n", stderr);
        return 1;
    }
    for (const auto* record : {
             "",
             "NXA_DESKTOP_READY_V1 \n",
             "NXA_DESKTOP_READY_V1 0\n",
             "NXA_DESKTOP_READY_V1 08471\n",
             "NXA_DESKTOP_READY_V1 65536\n",
             "NXA_DESKTOP_READY_V1 +8471\n",
             "NXA_DESKTOP_READY_V1 8471",
             "NXA_DESKTOP_READY_V1 8471\nmore\n",
             "NXA_DESKTOP_READY_V1 8471 extra\n",
             "nxa-server: embedded web client at http://127.0.0.1:8471/\n",
         }) {
        if (nxa::desktop::ParseServerReady(record)) {
            std::fputs("expected malformed readiness record to be denied\n", stderr);
            return 1;
        }
    }
    const auto ready =
        nxa::desktop::ParseDesktopReady("NXA_DESKTOP_READY_V2 8471\nC:\\Users\\Example\\webview\n");
    if (!ready || ready->port != 8471 || ready->profile != "C:\\Users\\Example\\webview") {
        return 1;
    }
    for (const auto* record : {
             "NXA_DESKTOP_READY_V2 8471\n",
             "NXA_DESKTOP_READY_V2 8471\n\n",
             "NXA_DESKTOP_READY_V2 8471\nrelative\\webview\n",
             "NXA_DESKTOP_READY_V2 8471\nC:\\webview\nextra\n",
             "NXA_DESKTOP_READY_V1 8471\n",
         }) {
        if (nxa::desktop::ParseDesktopReady(record)) {
            return 1;
        }
    }
}
