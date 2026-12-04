#pragma once

#include <charconv>
#include <cstdint>
#include <optional>
#include <string_view>

namespace nxa::desktop {

// Parse one record from the stdout pipe of the process we spawned.
// This is not a listener scan, a log parser, or an authentication token.
inline std::optional<std::uint16_t> ParseServerReady(std::string_view record) {
    constexpr std::string_view prefix = "NXA_DESKTOP_READY_V1 ";
    if (!record.starts_with(prefix) || !record.ends_with('\n')) {
        return std::nullopt;
    }
    record.remove_prefix(prefix.size());
    record.remove_suffix(1);
    if (record.empty() || record.size() > 5 || record.front() == '0') {
        return std::nullopt;
    }
    std::uint16_t port = 0;
    const auto* end = record.data() + record.size();
    const auto result = std::from_chars(record.data(), end, port);
    if (result.ec != std::errc{} || result.ptr != end || !port) {
        return std::nullopt;
    }
    return port;
}

}  // namespace nxa::desktop
