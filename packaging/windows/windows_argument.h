#pragma once

#include <string>
#include <string_view>

namespace nxa::desktop {

// Quote one literal Win32 CRT argument. No shell is involved.
inline std::wstring QuoteArgument(std::wstring_view value) {
    std::wstring result(1, L'"');
    std::size_t backslashes = 0;
    for (const wchar_t character : value) {
        if (character == L'\\') {
            ++backslashes;
            continue;
        }
        result.append(character == L'"' ? 2 * backslashes + 1 : backslashes, L'\\');
        result += character;
        backslashes = 0;
    }
    result.append(2 * backslashes, L'\\');
    result += L'"';
    return result;
}

}  // namespace nxa::desktop
