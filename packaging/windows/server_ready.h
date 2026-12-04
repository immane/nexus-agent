#pragma once

#include <charconv>
#include <cstdint>
#include <optional>
#include <string_view>

namespace nxa::desktop {

// Parse one record from the stdout pipe of the process we spawned.
// This is not a listener scan, a log parser, or an authentication token.
inline std::optional<std::uint16_t> ParseServerReady(
    std::string_view record, std::string_view prefix = "NXA_DESKTOP_READY_V1 ") {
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

constexpr std::size_t kMaxProfileBytes = 4096;

struct DesktopReadyRecord {
    std::uint16_t port;
    std::string_view profile;
};

inline std::optional<DesktopReadyRecord> ParseDesktopReady(std::string_view record) {
    const auto first = record.find('\n');
    if (first == std::string_view::npos || first + 1 == record.size() || !record.ends_with('\n')) {
        return std::nullopt;
    }
    const auto port = ParseServerReady(record.substr(0, first + 1), "NXA_DESKTOP_READY_V2 ");
    const auto profile = record.substr(first + 1, record.size() - first - 2);
    if (!port || profile.size() < 4 || profile.size() > kMaxProfileBytes ||
        !((profile[0] >= 'A' && profile[0] <= 'Z') || (profile[0] >= 'a' && profile[0] <= 'z')) ||
        profile.substr(1, 2) != ":\\") {
        return std::nullopt;
    }
    for (const unsigned char byte : profile) {
        if (byte < 32 || byte == 127) {
            return std::nullopt;
        }
    }
    return DesktopReadyRecord{*port, profile};
}

}  // namespace nxa::desktop
