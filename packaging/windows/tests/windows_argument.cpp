#include "../windows_argument.h"

#include <cstdio>
#include <initializer_list>
#include <utility>

int main() {
    for (const auto& [input, expected] : {
             std::pair{L"", L"\"\""},
             std::pair{L"--strict-tools", L"\"--strict-tools\""},
             std::pair{L"C:\\Work Space\\", L"\"C:\\Work Space\\\\\""},
             std::pair{L"literal\"quote", L"\"literal\\\"quote\""},
             std::pair{L"a\\\"b", L"\"a\\\\\\\"b\""},
         }) {
        if (nxa::desktop::QuoteArgument(input) != expected) {
            std::fputs("unexpected CRT argument encoding\n", stderr);
            return 1;
        }
    }
}
