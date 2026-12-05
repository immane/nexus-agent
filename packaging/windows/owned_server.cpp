#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include "owned_server.h"

#include "loopback_origin.h"
#include "server_ready.h"
#include "windows_argument.h"

#include <bcrypt.h>
#include <winhttp.h>

#include <algorithm>
#include <array>
#include <cstddef>
#include <string_view>
#include <utility>
#include <vector>

namespace nxa::desktop {
namespace {

constexpr ULONGLONG kStartupTimeoutMs = 60'000;
constexpr wchar_t kHandoff[] = L"NXA_WINDOWS_DESKTOP_HANDOFF";

HRESULT LastFailure() {
    const DWORD error = GetLastError();
    return error ? HRESULT_FROM_WIN32(error) : E_FAIL;
}

struct CloseWindowsHandle {
    void operator()(void* handle) const { CloseHandle(handle); }
};
struct CloseWebHandle {
    void operator()(void* handle) const { WinHttpCloseHandle(handle); }
};
struct FreeEnvironment {
    void operator()(wchar_t* block) const { FreeEnvironmentStringsW(block); }
};
using Handle = std::unique_ptr<void, CloseWindowsHandle>;
using WebHandle = std::unique_ptr<void, CloseWebHandle>;

Handle OpenFile(const std::wstring& path, DWORD access, DWORD share, DWORD flags,
                SECURITY_ATTRIBUTES* security = nullptr) {
    const auto handle = CreateFileW(path.c_str(), access, share, security, OPEN_EXISTING, flags, nullptr);
    return Handle(handle == INVALID_HANDLE_VALUE ? nullptr : handle);
}

bool PlainEntry(HANDLE handle, bool directory) {
    BY_HANDLE_FILE_INFORMATION metadata{};
    return handle && GetFileType(handle) == FILE_TYPE_DISK &&
           GetFileInformationByHandle(handle, &metadata) &&
           !(metadata.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT) &&
           bool(metadata.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) == directory &&
           (directory || metadata.nNumberOfLinks == 1);
}

// A trusted extracted package is the trust root. Pin its visible directory
// chain and the sibling image through CreateProcessW, refusing reparse points
// and write/delete sharing on the image. This is not a publisher check.
HRESULT BindSibling(std::wstring& directory, std::wstring& executable, std::vector<Handle>& held) {
    std::wstring path(32'768, L'\0');
    const DWORD length = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (!length || length >= path.size()) {
        return LastFailure();
    }
    path.resize(length);
    if (path.size() < 4 || path.substr(1, 2) != L":\\" ||
        GetDriveTypeW(path.substr(0, 3).c_str()) != DRIVE_FIXED) {
        return HRESULT_FROM_WIN32(ERROR_BAD_PATHNAME);
    }
    const auto last = path.find_last_of(L'\\');
    directory = path.substr(0, last == 2 ? 3 : last);
    // Keep the package in a non-root directory, separate from system files.
    if (directory.size() <= 3) {
        return HRESULT_FROM_WIN32(ERROR_BAD_PATHNAME);
    }
    for (auto offset = path.find(L'\\', 3); offset != std::wstring::npos;
         offset = path.find(L'\\', offset + 1)) {
        auto handle = OpenFile(path.substr(0, offset), FILE_READ_ATTRIBUTES,
                               FILE_SHARE_READ | FILE_SHARE_WRITE,
                               FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS);
        if (!PlainEntry(handle.get(), true)) {
            return HRESULT_FROM_WIN32(ERROR_BAD_PATHNAME);
        }
        held.push_back(std::move(handle));
    }
    executable = directory + L"\\nxa-server.exe";
    auto file = OpenFile(executable, GENERIC_READ, FILE_SHARE_READ, FILE_FLAG_OPEN_REPARSE_POINT);
    if (!PlainEntry(file.get(), false)) {
        return HRESULT_FROM_WIN32(ERROR_BAD_EXE_FORMAT);
    }
    held.push_back(std::move(file));
    return S_OK;
}

bool Pipe(Handle& read, Handle& write, bool child_reads) {
    SECURITY_ATTRIBUTES flags{sizeof(flags), nullptr, TRUE};
    HANDLE reader = nullptr;
    HANDLE writer = nullptr;
    if (!CreatePipe(&reader, &writer, &flags, 4096)) {
        return false;
    }
    read.reset(reader);
    write.reset(writer);
    return SetHandleInformation(child_reads ? writer : reader, HANDLE_FLAG_INHERIT, 0) != FALSE;
}

class Attributes {
public:
    bool Init() {
        SIZE_T size = 0;
        InitializeProcThreadAttributeList(nullptr, 2, 0, &size);
        if (!size) {
            return false;
        }
        // HeapAlloc provides alignment suitable for the opaque Windows type.
        list_ = static_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(HeapAlloc(GetProcessHeap(), 0, size));
        if (!list_) {
            SetLastError(ERROR_NOT_ENOUGH_MEMORY);
            return false;
        }
        initialized_ = InitializeProcThreadAttributeList(list_, 2, 0, &size) != FALSE;
        return initialized_;
    }

    ~Attributes() {
        if (initialized_) {
            DeleteProcThreadAttributeList(list_);
        }
        if (list_) {
            HeapFree(GetProcessHeap(), 0, list_);
        }
    }

    LPPROC_THREAD_ATTRIBUTE_LIST get() const { return list_; }

private:
    LPPROC_THREAD_ATTRIBUTE_LIST list_ = nullptr;
    bool initialized_ = false;
};

HRESULT DesktopEnvironment(std::wstring& block) {
    std::unique_ptr<wchar_t, FreeEnvironment> inherited(GetEnvironmentStringsW());
    if (!inherited) {
        return LastFailure();
    }
    std::vector<std::wstring_view> variables;
    for (auto* cursor = inherited.get(); *cursor;) {
        const std::wstring_view entry(cursor);
        const auto key = entry.substr(0, entry.find(L'=', 1));
        if (CompareStringOrdinal(key.data(), static_cast<int>(key.size()), kHandoff, -1, TRUE)
            != CSTR_EQUAL) {
            variables.push_back(entry);
        }
        cursor += entry.size() + 1;
    }
    variables.push_back(L"NXA_WINDOWS_DESKTOP_HANDOFF=2");
    std::sort(variables.begin(), variables.end(), [](auto left, auto right) {
        return CompareStringOrdinal(left.data(), static_cast<int>(left.size()),
                                    right.data(), static_cast<int>(right.size()), TRUE)
               == CSTR_LESS_THAN;
    });
    for (const auto variable : variables) {
        block.append(variable);
        block.push_back(L'\0');
    }
    // std::wstring supplies the second terminal NUL.
    return S_OK;
}

struct Credential {
    std::array<char, 64> text{};

    HRESULT Generate() {
        std::array<UCHAR, 32> entropy{};
        if (BCryptGenRandom(nullptr, entropy.data(), static_cast<ULONG>(entropy.size()),
                            BCRYPT_USE_SYSTEM_PREFERRED_RNG) != 0) {
            return E_FAIL;
        }
        constexpr std::string_view hex = "0123456789abcdef";
        for (std::size_t i = 0; i < entropy.size(); ++i) {
            text[2 * i] = hex[entropy[i] >> 4];
            text[2 * i + 1] = hex[entropy[i] & 0xf];
        }
        SecureZeroMemory(entropy.data(), entropy.size());
        return S_OK;
    }

    ~Credential() { SecureZeroMemory(text.data(), text.size()); }
};

}  // namespace

struct OwnedServer::State {
    Handle process;
    Handle job;
    Handle output;
    Credential token;
    std::array<char, kMaxProfileBytes + 64> readiness{};
    std::size_t received = 0;
    DesktopReady ready;
    ULONGLONG deadline = 0;

    bool Running() const { return WaitForSingleObject(process.get(), 0) == WAIT_TIMEOUT; }
};

OwnedServer::OwnedServer() = default;
OwnedServer::~OwnedServer() = default;

HRESULT OwnedServer::Start(std::span<const std::wstring> arguments) {
    if (state_) {
        return HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS);
    }
    std::wstring directory, executable;
    std::vector<Handle> installation;
    HRESULT hr = BindSibling(directory, executable, installation);
    if (FAILED(hr)) {
        return hr;
    }
    std::wstring command = QuoteArgument(executable) + L" --port 0";
    for (const auto& argument : arguments) {
        if (argument == L"--port" || argument == L"--auth-token-env" ||
            argument.find(L'\0') != std::wstring::npos) {
            return E_INVALIDARG;
        }
        command += L" " + QuoteArgument(argument);
    }
    if (command.size() >= 32'767) {
        return E_INVALIDARG;
    }
    std::wstring environment;
    hr = DesktopEnvironment(environment);
    if (FAILED(hr)) {
        return hr;
    }
    auto server = std::make_unique<State>();
    if (FAILED(hr = server->token.Generate())) {
        return hr;
    }
    server->job.reset(CreateJobObjectW(nullptr, nullptr));
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if (!server->job || !SetInformationJobObject(server->job.get(),
            JobObjectExtendedLimitInformation, &limits, sizeof(limits))) {
        return LastFailure();
    }

    Handle token_read, token_write, stdout_write;
    if (!Pipe(token_read, token_write, true) || !Pipe(server->output, stdout_write, false)) {
        return LastFailure();
    }
    SECURITY_ATTRIBUTES inherit{sizeof(inherit), nullptr, TRUE};
    auto diagnostics = OpenFile(L"NUL", GENERIC_WRITE, FILE_SHARE_WRITE, 0, &inherit);
    if (!diagnostics) {
        return LastFailure();
    }
    const auto& token = server->token.text;
    DWORD written = 0;
    // A single bounded record fits in the new pipe's buffer before launch.
    if (!WriteFile(token_write.get(), token.data(), static_cast<DWORD>(token.size()), &written, nullptr)
        || written != token.size()) {
        return E_FAIL;
    }
    token_write.reset();

    HANDLE child_handles[] = {token_read.get(), stdout_write.get(), diagnostics.get()};
    HANDLE jobs[] = {server->job.get()};
    Attributes attributes;
    if (!attributes.Init() ||
        !UpdateProcThreadAttribute(attributes.get(), 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                                   child_handles, sizeof(child_handles), nullptr, nullptr) ||
        !UpdateProcThreadAttribute(attributes.get(), 0, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                                   jobs, sizeof(jobs), nullptr, nullptr)) {
        return LastFailure();
    }
    STARTUPINFOEXW startup{};
    startup.StartupInfo.cb = sizeof(startup);
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = token_read.get();
    startup.StartupInfo.hStdOutput = stdout_write.get();
    startup.StartupInfo.hStdError = diagnostics.get();
    startup.lpAttributeList = attributes.get();
    PROCESS_INFORMATION created{};
    if (!CreateProcessW(executable.c_str(), command.data(), nullptr, nullptr, TRUE,
                        EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                        environment.data(), directory.c_str(), &startup.StartupInfo, &created)) {
        return LastFailure();
    }
    CloseHandle(created.hThread);
    server->process.reset(created.hProcess);
    server->deadline = GetTickCount64() + kStartupTimeoutMs;
    state_ = std::move(server);
    return S_OK;
}

HRESULT OwnedServer::Poll(DesktopReady& ready) {
    ready = {};
    const HRESULT result = [&]() -> HRESULT {
        if (!state_ || !state_->job || !state_->Running()) {
            return HRESULT_FROM_WIN32(ERROR_PROCESS_ABORTED);
        }
        auto& server = *state_;
        if (server.ready.port) {
            ready = server.ready;
            return S_OK;
        }
        if (GetTickCount64() >= server.deadline) {
            return HRESULT_FROM_WIN32(ERROR_TIMEOUT);
        }
        DWORD waiting = 0;
        if (!PeekNamedPipe(server.output.get(), nullptr, 0, nullptr, &waiting, nullptr)) {
            return LastFailure();
        }
        if (!waiting) {
            return S_FALSE;
        }
        if (waiting > server.readiness.size() - server.received) {
            return HRESULT_FROM_WIN32(ERROR_INVALID_DATA);
        }
        DWORD read = 0;
        if (!ReadFile(server.output.get(), server.readiness.data() + server.received,
                      waiting, &read, nullptr) || read != waiting) {
            return E_FAIL;
        }
        server.received += read;
        const std::string_view record(server.readiness.data(), server.received);
        const auto newline = record.find('\n');
        if ((newline == std::string_view::npos || record.find('\n', newline + 1) == std::string_view::npos)
            && server.received < server.readiness.size()) {
            return S_FALSE;
        }
        const auto parsed = ParseDesktopReady(record);
        if (!parsed) {
            return HRESULT_FROM_WIN32(ERROR_INVALID_DATA);
        }
        const auto bytes = static_cast<int>(parsed->profile.size());
        const int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS,
                                               parsed->profile.data(), bytes, nullptr, 0);
        if (length <= 0) {
            return LastFailure();
        }
        std::wstring profile(length, L'\0');
        if (MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, parsed->profile.data(), bytes,
                                profile.data(), length) != length) {
            return LastFailure();
        }
        ready = server.ready = DesktopReady{parsed->port, std::move(profile)};
        server.output.reset();
        return S_OK;
    }();
    if (FAILED(result) && state_) {
        state_->job.reset();
        state_->output.reset();
    }
    return result;
}

HRESULT OwnedServer::IssueLoginUrl(std::wstring& url) const {
    url.clear();
    if (!state_ || !state_->job || !state_->ready.port || !state_->Running()) {
        return HRESULT_FROM_WIN32(ERROR_PROCESS_ABORTED);
    }
    const auto port = state_->ready.port;
    Credential code;
    HRESULT hr = code.Generate();
    if (FAILED(hr)) {
        return hr;
    }
    WebHandle session(WinHttpOpen(L"nxa", WINHTTP_ACCESS_TYPE_NO_PROXY, nullptr, nullptr, 0));
    if (!session || !WinHttpSetTimeouts(session.get(), 1000, 2000, 2000, 2000)) {
        return LastFailure();
    }
    WebHandle connection(WinHttpConnect(session.get(), L"127.0.0.1", port, 0));
    if (!connection) {
        return LastFailure();
    }
    WebHandle request(WinHttpOpenRequest(connection.get(), L"POST", L"/desktop-login/issue",
                                         nullptr, nullptr, nullptr, 0));
    DWORD disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    if (!request || !WinHttpSetOption(request.get(), WINHTTP_OPTION_DISABLE_FEATURE, &disabled, sizeof(disabled))) {
        return LastFailure();
    }
    std::wstring headers = L"Content-Type: application/json\r\nAuthorization: Bearer ";
    headers.append(state_->token.text.begin(), state_->token.text.end());
    headers += L"\r\n";
    std::string body = "{\"code\":\"";
    body.append(code.text.begin(), code.text.end());
    body += "\"}";
    const DWORD bytes = static_cast<DWORD>(body.size());
    const BOOL sent = WinHttpSendRequest(request.get(), headers.c_str(), static_cast<DWORD>(headers.size()),
                                         body.data(), bytes, bytes, 0);
    const BOOL received = sent && WinHttpReceiveResponse(request.get(), nullptr);
    const HRESULT response = received ? S_OK : LastFailure();
    if (FAILED(response)) {
        request.reset();
    }
    SecureZeroMemory(headers.data(), headers.size() * sizeof(wchar_t));
    SecureZeroMemory(body.data(), body.size());
    if (FAILED(response)) {
        return response;
    }
    DWORD status = 0, size = sizeof(status);
    if (!WinHttpQueryHeaders(request.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                             nullptr, &status, &size, nullptr)) {
        return LastFailure();
    }
    if (status != 204 || !state_->Running()) {
        return E_ACCESSDENIED;
    }
    url = LoopbackOrigin(port) + L"?desktop=app&window=windows#nxa-login=";
    url.append(code.text.begin(), code.text.end());
    return S_OK;
}

HRESULT OwnedServer::Stop() {
    if (!state_) {
        return S_OK;
    }
    // Closing the only job handle terminates this tree. Confirm the Server
    // exited but do not claim graceful cancellation or request cleanup.
    state_->job.reset();
    state_->output.reset();
    switch (WaitForSingleObject(state_->process.get(), 5000)) {
    case WAIT_OBJECT_0:
        state_.reset();
        return S_OK;
    case WAIT_TIMEOUT:
        return HRESULT_FROM_WIN32(ERROR_TIMEOUT);
    default:
        return LastFailure();
    }
}

}  // namespace nxa::desktop
