#pragma once

#include <cstdint>
#include <string>
#include <string_view>

namespace nxa::desktop {

inline std::wstring LoopbackOrigin(std::uint16_t port) {
    return L"http://127.0.0.1:" + std::to_wstring(port) + L"/";
}

// The origin is constructed by the launcher, never taken from Web content.
// Requiring the slash after the exact authority also excludes port prefixes,
// credentials, and alternate address spellings. Reject parser-normalized
// separators and whitespace rather than letting WebView reinterpret them.
inline bool IsWorkspaceNavigation(std::wstring_view url, std::wstring_view origin) {
    if (!url.starts_with(origin)) {
        return false;
    }
    for (wchar_t character : url) {
        if (character <= L' ' || character == L'\x7f' || character == L'\\') {
            return false;
        }
    }
    return true;
}

}  // namespace nxa::desktop
