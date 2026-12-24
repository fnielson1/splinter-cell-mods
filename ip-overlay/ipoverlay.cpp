// IP overlay for Splinter Cell Chaos Theory.
// Built twice: as d3d9.dll for co-op/single player (System) and, with
// -DGAME_D3D8, as d3d8.dll for Versus (Versus\System). The DLL forwards to the
// real Direct3D and draws the IP addresses on top of each frame.
//
// Drawing uses only Clear() with a list of rectangles, so it needs no textures,
// fonts or render states on the game's device.

#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <winhttp.h>
#include <stdio.h>
#include <string>
#include <vector>
#include <map>
#include <set>

#pragma comment(lib, "ws2_32.lib")
#pragma comment(lib, "iphlpapi.lib")
#pragma comment(lib, "winhttp.lib")
#pragma comment(lib, "user32.lib")
#pragma comment(lib, "gdi32.lib")

#ifdef GAME_D3D8
enum { VT_CREATEDEVICE = 15, VT_RESET = 14, VT_PRESENT = 15, VT_CLEAR = 36, VT_SETVIEWPORT = 40, VT_GETVIEWPORT = 41 };
static const wchar_t* REAL_DLL = L"\\d3d8.dll";
#else
enum { VT_CREATEDEVICE = 16, VT_RESET = 16, VT_PRESENT = 17, VT_CLEAR = 43, VT_SETVIEWPORT = 47, VT_GETVIEWPORT = 48 };
static const wchar_t* REAL_DLL = L"\\d3d9.dll";
#endif

struct Viewport { DWORD x, y, w, h; float minZ, maxZ; };
struct Rect { LONG x1, y1, x2, y2; };

static HMODULE g_self;
static CRITICAL_SECTION g_lock;
static wchar_t g_dir[MAX_PATH];

// ---- settings and log ------------------------------------------------------

static int g_mode = 0;          // 0 = auto, 1 = always, 2 = hidden
static bool g_publicIpWanted = false;
static int g_hotkey = VK_F10;
static bool g_hideInMission = true;
static volatile bool g_inMission = false;
static int g_override = -1;     // set by the hotkey: -1 = none, 0 = hidden, 1 = shown

static void Log(const char* fmt, ...)
{
    wchar_t path[MAX_PATH];
    swprintf_s(path, L"%s\\ipoverlay.log", g_dir);
    FILE* f;
    if (_wfopen_s(&f, path, L"a") || !f) return;
    va_list a;
    va_start(a, fmt);
    vfprintf(f, fmt, a);
    va_end(a);
    fputc('\n', f);
    fclose(f);
}

static void LoadSettings()
{
    wchar_t ini[MAX_PATH];
    swprintf_s(ini, L"%s\\ipoverlay.ini", g_dir);
    wchar_t show[16];
    GetPrivateProfileStringW(L"overlay", L"Show", L"auto", show, 16, ini);
    g_mode = !_wcsicmp(show, L"always") ? 1 : !_wcsicmp(show, L"hidden") ? 2 : 0;
    g_publicIpWanted = GetPrivateProfileIntW(L"overlay", L"PublicIP", 0, ini) != 0;
    g_hotkey = GetPrivateProfileIntW(L"overlay", L"Hotkey", VK_F10, ini);
    g_hideInMission = GetPrivateProfileIntW(L"overlay", L"HideInMission", 1, ini) != 0;
}

// ---- network information ---------------------------------------------------

static std::map<std::pair<DWORD, WORD>, DWORD> g_peers;   // (ip, port) -> last send tick
static std::vector<std::wstring> g_lines;                 // text to display
static bool g_networkActive = false;
static unsigned g_version = 0;                            // bumps when g_lines changes
static std::wstring g_publicIp;

static std::wstring IpText(DWORD netOrder)
{
    const BYTE* b = (const BYTE*)&netOrder;
    wchar_t s[20];
    swprintf_s(s, L"%u.%u.%u.%u", b[0], b[1], b[2], b[3]);
    return s;
}

static volatile LONG g_calls[4];                       // indexed like VIA below
static const char* VIA[4] = { "sendto", "WSASendTo", "connect", "WSAConnect" };

static void NotePeer(const sockaddr* to, int via)
{
    InterlockedIncrement(&g_calls[via]);
    if (!to) return;
    DWORD ip;
    WORD port;
    if (to->sa_family == AF_INET) {
        ip = ((const sockaddr_in*)to)->sin_addr.s_addr;
        port = ntohs(((const sockaddr_in*)to)->sin_port);
    } else if (to->sa_family == AF_INET6 && IN6_IS_ADDR_V4MAPPED(&((const sockaddr_in6*)to)->sin6_addr)) {
        memcpy(&ip, ((const sockaddr_in6*)to)->sin6_addr.s6_addr + 12, 4);
        port = ntohs(((const sockaddr_in6*)to)->sin6_port);
    } else
        return;
    BYTE first = (BYTE)ip, last = (BYTE)(ip >> 24);
    // skip broadcast, multicast, loopback and empty destinations
    if (ip == 0 || first == 127 || first >= 224 || last == 255) return;
    EnterCriticalSection(&g_lock);
    bool isNew = !g_peers.count(std::make_pair(ip, port));
    g_peers[std::make_pair(ip, port)] = GetTickCount();
    LeaveCriticalSection(&g_lock);
    if (isNew) {
        DWORD error = WSAGetLastError();
        Log("peer %u.%u.%u.%u port %u (%s)", first, (BYTE)(ip >> 8), (BYTE)(ip >> 16), last, port, VIA[via]);
        WSASetLastError(error);
    }
}

typedef int (WSAAPI* SendToFn)(SOCKET, const char*, int, int, const sockaddr*, int);
typedef int (WSAAPI* WsaSendToFn)(SOCKET, LPWSABUF, DWORD, LPDWORD, DWORD, const sockaddr*, int,
                                  LPWSAOVERLAPPED, LPWSAOVERLAPPED_COMPLETION_ROUTINE);
typedef int (WSAAPI* ConnectFn)(SOCKET, const sockaddr*, int);
typedef int (WSAAPI* WsaConnectFn)(SOCKET, const sockaddr*, int, LPWSABUF, LPWSABUF, LPQOS, LPQOS);
static SendToFn g_sendto;
static WsaSendToFn g_wsaSendTo;
static ConnectFn g_connect;
static WsaConnectFn g_wsaConnect;

static int WSAAPI HookSendTo(SOCKET s, const char* buf, int len, int flags, const sockaddr* to, int tolen)
{
    NotePeer(to, 0);
    return g_sendto(s, buf, len, flags, to, tolen);
}

static int WSAAPI HookWsaSendTo(SOCKET s, LPWSABUF bufs, DWORD n, LPDWORD sent, DWORD flags, const sockaddr* to,
                                int tolen, LPWSAOVERLAPPED ov, LPWSAOVERLAPPED_COMPLETION_ROUTINE done)
{
    NotePeer(to, 1);
    return g_wsaSendTo(s, bufs, n, sent, flags, to, tolen, ov, done);
}

// send() on a connected socket has no address, so the address is taken at connect time.
static int WSAAPI HookConnect(SOCKET s, const sockaddr* to, int tolen)
{
    NotePeer(to, 2);
    return g_connect(s, to, tolen);
}

static int WSAAPI HookWsaConnect(SOCKET s, const sockaddr* to, int tolen, LPWSABUF in, LPWSABUF out, LPQOS sq, LPQOS gq)
{
    NotePeer(to, 3);
    return g_wsaConnect(s, to, tolen, in, out, sq, gq);
}

static bool PatchPointer(void** slot, void* value)
{
    DWORD old;
    if (!VirtualProtect(slot, sizeof(void*), PAGE_EXECUTE_READWRITE, &old)) return false;
    *slot = value;
    VirtualProtect(slot, sizeof(void*), old, &old);
    return true;
}

// Hooks a ws2_32 function at its entry point, so every caller goes through us
// however it got the address. 32-bit system functions start with a 5 byte
// "mov edi,edi; push ebp; mov ebp,esp", or a jmp if something else hooked first.
template <class T> static bool HookFunction(HMODULE dll, const char* name, void* hook, T& original)
{
    BYTE* f = (BYTE*)GetProcAddress(dll, name);
    static const BYTE prologue[5] = { 0x8B, 0xFF, 0x55, 0x8B, 0xEC };
    if (!f || (f[0] != 0xE9 && memcmp(f, prologue, 5))) return false;
    BYTE* tramp = (BYTE*)VirtualAlloc(NULL, 16, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE);
    if (!tramp) return false;
    if (f[0] == 0xE9) {                        // chain to the earlier hook
        tramp[0] = 0xE9;
        *(INT32*)(tramp + 1) = (INT32)(f + 5 + *(INT32*)(f + 1) - (tramp + 5));
    } else {
        memcpy(tramp, f, 5);
        tramp[5] = 0xE9;
        *(INT32*)(tramp + 6) = (INT32)(f + 5 - (tramp + 10));
    }
    original = (T)tramp;
    DWORD old;
    if (!VirtualProtect(f, 5, PAGE_EXECUTE_READWRITE, &old)) return false;
    INT32 rel = (INT32)((BYTE*)hook - (f + 5));
    f[0] = 0xE9;
    memcpy(f + 1, &rel, 4);
    VirtualProtect(f, 5, old, &old);
    FlushInstructionCache(GetCurrentProcess(), f, 5);
    return true;
}

// ---- mission detection -----------------------------------------------------

// The game opens a map file when it loads a level: .scl in co-op, .sdc in
// Versus. Anything but the menu maps means a mission is running.
static void NoteFile(const wchar_t* path)
{
    const wchar_t* dot = path ? wcsrchr(path, L'.') : NULL;
    if (!dot || (_wcsicmp(dot, L".scl") && _wcsicmp(dot, L".sdc"))) return;
    const wchar_t* name = path;
    for (const wchar_t* p = path; *p; p++)
        if (*p == L'\\' || *p == L'/') name = p + 1;
    bool menu = !_wcsicmp(name, L"menu.scl") || !_wcsicmp(name, L"Entry.sdc") || !_wcsicmp(name, L"Lobby.sdc");
    bool mission = !menu;
    DWORD error = GetLastError();
    static int logged = -1;
    bool changed = logged != (int)mission;
    logged = mission;
    if (mission != g_inMission) g_override = -1;
    g_inMission = mission;
    if (changed) Log("map %ls opened (%s)", name, mission ? "mission" : "menu");
    SetLastError(error);
}

typedef HANDLE (WINAPI* CreateFileWFn)(LPCWSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
typedef HANDLE (WINAPI* CreateFileAFn)(LPCSTR, DWORD, DWORD, LPSECURITY_ATTRIBUTES, DWORD, DWORD, HANDLE);
static CreateFileWFn g_createFileW;
static CreateFileAFn g_createFileA;

static HANDLE WINAPI HookCreateFileW(LPCWSTR path, DWORD access, DWORD share, LPSECURITY_ATTRIBUTES sa,
                                     DWORD disposition, DWORD flags, HANDLE templ)
{
    HANDLE h = g_createFileW(path, access, share, sa, disposition, flags, templ);
    if (h != INVALID_HANDLE_VALUE) NoteFile(path);
    return h;
}

static HANDLE WINAPI HookCreateFileA(LPCSTR path, DWORD access, DWORD share, LPSECURITY_ATTRIBUTES sa,
                                     DWORD disposition, DWORD flags, HANDLE templ)
{
    HANDLE h = g_createFileA(path, access, share, sa, disposition, flags, templ);
    wchar_t wide[MAX_PATH];
    if (h != INVALID_HANDLE_VALUE && path && MultiByteToWideChar(CP_ACP, 0, path, -1, wide, MAX_PATH)) {
        DWORD error = GetLastError();
        NoteFile(wide);
        SetLastError(error);
    }
    return h;
}

static void HookFiles()
{
    HMODULE k = GetModuleHandleW(L"kernelbase.dll");   // kernel32 only forwards
    bool a = HookFunction(k, "CreateFileW", (void*)HookCreateFileW, g_createFileW);
    bool b = HookFunction(k, "CreateFileA", (void*)HookCreateFileA, g_createFileA);
    Log("file hooks: CreateFileW %d, CreateFileA %d", a, b);
}

static bool Visible()
{
    if (g_override >= 0) return g_override == 1;
    if (g_mode == 1) return true;
    return g_mode == 0 && g_networkActive && !(g_hideInMission && g_inMission);
}

static void HookNetwork()
{
    HMODULE ws = LoadLibraryW(L"ws2_32.dll");
    if (!ws) return;
    bool a = HookFunction(ws, "sendto", (void*)HookSendTo, g_sendto);
    bool b = HookFunction(ws, "WSASendTo", (void*)HookWsaSendTo, g_wsaSendTo);
    bool c = HookFunction(ws, "connect", (void*)HookConnect, g_connect);
    bool d = HookFunction(ws, "WSAConnect", (void*)HookWsaConnect, g_wsaConnect);
    Log("network hooks: sendto %d, WSASendTo %d, connect %d, WSAConnect %d", a, b, c, d);
}

typedef std::set<std::pair<DWORD, WORD>> Sockets;          // (local ip, port)

// UDP sockets and listening TCP sockets that belong to this process.
static void OwnPorts(Sockets& udp, Sockets& tcp)
{
    DWORD pid = GetCurrentProcessId(), size = 0;
    GetExtendedUdpTable(NULL, &size, FALSE, AF_INET, UDP_TABLE_OWNER_PID, 0);
    std::vector<BYTE> buf(size + 4096);
    size = (DWORD)buf.size();
    if (GetExtendedUdpTable(buf.data(), &size, FALSE, AF_INET, UDP_TABLE_OWNER_PID, 0) == NO_ERROR) {
        MIB_UDPTABLE_OWNER_PID* t = (MIB_UDPTABLE_OWNER_PID*)buf.data();
        for (DWORD i = 0; i < t->dwNumEntries; i++)
            if (t->table[i].dwOwningPid == pid) udp.insert(std::make_pair(t->table[i].dwLocalAddr, ntohs((u_short)t->table[i].dwLocalPort)));
    }
    size = 0;
    GetExtendedTcpTable(NULL, &size, FALSE, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0);
    buf.resize(size + 4096);
    size = (DWORD)buf.size();
    if (GetExtendedTcpTable(buf.data(), &size, FALSE, AF_INET, TCP_TABLE_OWNER_PID_LISTENER, 0) == NO_ERROR) {
        MIB_TCPTABLE_OWNER_PID* t = (MIB_TCPTABLE_OWNER_PID*)buf.data();
        for (DWORD i = 0; i < t->dwNumEntries; i++)
            if (t->table[i].dwOwningPid == pid) tcp.insert(std::make_pair(t->table[i].dwLocalAddr, ntohs((u_short)t->table[i].dwLocalPort)));
    }
}

static void AddAdapterLines(std::vector<std::wstring>& out, std::map<DWORD, std::wstring>& names)
{
    ULONG size = 32768;
    std::vector<BYTE> buf(size);
    ULONG flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    ULONG r = GetAdaptersAddresses(AF_INET, flags, NULL, (IP_ADAPTER_ADDRESSES*)buf.data(), &size);
    if (r == ERROR_BUFFER_OVERFLOW) {
        buf.resize(size);
        r = GetAdaptersAddresses(AF_INET, flags, NULL, (IP_ADAPTER_ADDRESSES*)buf.data(), &size);
    }
    if (r != NO_ERROR) return;
    for (IP_ADAPTER_ADDRESSES* a = (IP_ADAPTER_ADDRESSES*)buf.data(); a; a = a->Next) {
        if (a->OperStatus != IfOperStatusUp || a->IfType == IF_TYPE_SOFTWARE_LOOPBACK) continue;
        for (IP_ADAPTER_UNICAST_ADDRESS* u = a->FirstUnicastAddress; u; u = u->Next) {
            DWORD ip = ((sockaddr_in*)u->Address.lpSockaddr)->sin_addr.s_addr;
            if ((BYTE)ip == 169 && (BYTE)(ip >> 8) == 254) continue;
            std::wstring name = a->FriendlyName;
            name = name.substr(0, name.find(L" ["));   // drops ZeroTier's network id
            if (name.size() > 28) name = name.substr(0, 27) + L"~";
            names[ip] = name;
            out.push_back(name + L":  " + IpText(ip));
        }
    }
}

// One line per socket, saying which network it is bound to.
static void AddSocketLines(std::vector<std::wstring>& out, const wchar_t* protocol, const Sockets& sockets,
                           const std::map<DWORD, std::wstring>& names)
{
    int n = 0;
    for (auto& s : sockets) {
        if (n++ == 6) { out.push_back(L"  ..."); break; }
        std::wstring where;
        auto name = names.find(s.first);
        if (s.first == 0) where = L"all networks";
        else if ((BYTE)s.first == 127) where = L"this PC only";
        else if (name != names.end()) where = name->second + L" only";
        else where = L"unknown adapter";
        out.push_back(std::wstring(L"  ") + protocol + L"  " + IpText(s.first) + L":" + std::to_wstring(s.second)
                      + L"  (" + where + L")");
    }
}

static std::wstring FetchPublicIp()
{
    std::wstring result;
    HINTERNET s = WinHttpOpen(L"ipoverlay", WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, NULL, NULL, 0);
    HINTERNET c = s ? WinHttpConnect(s, L"api.ipify.org", INTERNET_DEFAULT_HTTPS_PORT, 0) : NULL;
    HINTERNET q = c ? WinHttpOpenRequest(c, L"GET", L"/", NULL, NULL, NULL, WINHTTP_FLAG_SECURE) : NULL;
    if (q && WinHttpSendRequest(q, NULL, 0, NULL, 0, 0, 0) && WinHttpReceiveResponse(q, NULL)) {
        char body[64] = {};
        DWORD got = 0;
        if (WinHttpReadData(q, body, sizeof(body) - 1, &got))
            for (DWORD i = 0; i < got; i++)
                if (strchr("0123456789.", body[i])) result += (wchar_t)body[i];
    }
    if (q) WinHttpCloseHandle(q);
    if (c) WinHttpCloseHandle(c);
    if (s) WinHttpCloseHandle(s);
    return result;
}

static DWORD WINAPI InfoThread(LPVOID)
{
    WSADATA wsa;
    WSAStartup(MAKEWORD(2, 2), &wsa);
    bool hadNetwork = false, askedPublic = false;
    for (;;) {
        Sockets udp, tcp;
        OwnPorts(udp, tcp);

        std::vector<std::wstring> peers;
        DWORD now = GetTickCount();
        EnterCriticalSection(&g_lock);
        for (auto it = g_peers.begin(); it != g_peers.end();) {
            if (now - it->second > 30000) { it = g_peers.erase(it); continue; }
            if (peers.size() < 6)
                peers.push_back(L"  " + IpText(it->first.first) + L"  port " + std::to_wstring(it->first.second));
            ++it;
        }
        LeaveCriticalSection(&g_lock);

        bool active = !udp.empty() || !peers.empty();
        if (active && g_publicIpWanted && !askedPublic) {
            askedPublic = true;
            g_publicIp = FetchPublicIp();
        }

        std::vector<std::wstring> lines;
        lines.push_back(L"YOUR IP ADDRESS");
        std::map<DWORD, std::wstring> names;
        AddAdapterLines(lines, names);
        if (!g_publicIp.empty()) lines.push_back(L"Public (internet):  " + g_publicIp);
        if (!udp.empty() || !tcp.empty()) {
            lines.push_back(L"GAME IS LISTENING ON");
            AddSocketLines(lines, L"UDP", udp, names);
            AddSocketLines(lines, L"TCP", tcp, names);
        }
        if (!peers.empty()) {
            lines.push_back(L"CONNECTING / CONNECTED TO");
            lines.insert(lines.end(), peers.begin(), peers.end());
        }

        if (active != hadNetwork) {
            hadNetwork = active;
            Log("network %s (udp sockets %u, listening tcp %u, peers %u)", active ? "active" : "idle",
                (unsigned)udp.size(), (unsigned)tcp.size(), (unsigned)peers.size());
        }

        static int ticks = 0;
        if (active && ++ticks % 15 == 0)
            Log("calls so far: sendto %ld, WSASendTo %ld, connect %ld, WSAConnect %ld; peers on screen %u",
                g_calls[0], g_calls[1], g_calls[2], g_calls[3], (unsigned)peers.size());

        EnterCriticalSection(&g_lock);
        g_networkActive = active;
        if (lines != g_lines) { g_lines = lines; g_version++; }
        LeaveCriticalSection(&g_lock);
        Sleep(1000);
    }
}

// ---- drawing ---------------------------------------------------------------

// Renders the lines with GDI and converts the lit pixels into horizontal runs.
static void BuildRects(const std::vector<std::wstring>& lines, int screenW, int screenH,
                       Rect& box, std::vector<Rect>& text)
{
    text.clear();
    box = Rect{ 0, 0, 0, 0 };
    int fontH = screenH / 48;
    if (fontH < 14) fontH = 14;
    HDC dc = CreateCompatibleDC(NULL);
    HFONT font = CreateFontW(-fontH, 0, 0, 0, FW_BOLD, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                             NONANTIALIASED_QUALITY, 0, L"Consolas");
    HGDIOBJ oldFont = SelectObject(dc, font);
    int lineH = fontH + 3, pad = fontH / 2, w = 0;
    for (auto& l : lines) {
        SIZE s;
        GetTextExtentPoint32W(dc, l.c_str(), (int)l.size(), &s);
        if (s.cx > w) w = s.cx;
    }
    int h = lineH * (int)lines.size();
    if (w > screenW - 4 * pad) w = screenW - 4 * pad;
    if (h > screenH - 4 * pad) h = screenH - 4 * pad;

    BITMAPINFO bi = {};
    bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
    void* bits = NULL;
    HBITMAP bmp = w > 0 && h > 0 ? CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0) : NULL;
    if (bmp) {
        HGDIOBJ oldBmp = SelectObject(dc, bmp);
        SetTextColor(dc, RGB(255, 255, 255));
        SetBkColor(dc, RGB(0, 0, 0));
        for (size_t i = 0; i < lines.size(); i++)
            TextOutW(dc, 0, (int)i * lineH, lines[i].c_str(), (int)lines[i].size());
        GdiFlush();
        int left = screenW - w - 2 * pad, top = pad;     // top-right corner
        box = Rect{ left - pad, top - pad / 2, left + w + pad, top + h + pad / 2 };
        const DWORD* px = (const DWORD*)bits;
        for (int y = 0; y < h; y++)
            for (int x = 0; x < w;) {
                if (!(px[y * w + x] & 0xFF)) { x++; continue; }
                int start = x;
                while (x < w && (px[y * w + x] & 0xFF)) x++;
                text.push_back(Rect{ left + start, top + y, left + x, top + y + 1 });
            }
        SelectObject(dc, oldBmp);
        DeleteObject(bmp);
    }
    SelectObject(dc, oldFont);
    DeleteObject(font);
    DeleteDC(dc);
}

static UINT g_screenW, g_screenH;

static void Draw(void* dev)
{
    typedef HRESULT (WINAPI* ClearFn)(void*, DWORD, const Rect*, DWORD, DWORD, float, DWORD);
    typedef HRESULT (WINAPI* ViewportFn)(void*, Viewport*);

    static bool keyWasDown = false;
    bool keyDown = (GetAsyncKeyState(g_hotkey) & 0x8000) != 0;
    DWORD owner = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), &owner);
    if (keyDown && !keyWasDown && owner == GetCurrentProcessId()) {
        // one press always flips what is on screen
        g_override = Visible() ? 0 : 1;
    }
    keyWasDown = keyDown;

    static unsigned builtVersion = (unsigned)-1;
    static UINT builtW, builtH;
    static Rect box;
    static std::vector<Rect> text;

    EnterCriticalSection(&g_lock);
    bool visible = Visible();
    if (visible && (builtVersion != g_version || builtW != g_screenW || builtH != g_screenH)) {
        builtVersion = g_version;
        builtW = g_screenW;
        builtH = g_screenH;
        BuildRects(g_lines, g_screenW, g_screenH, box, text);
    }
    LeaveCriticalSection(&g_lock);
    if (!visible || text.empty()) return;

    void** vt = *(void***)dev;
    Viewport old, full = { 0, 0, g_screenW, g_screenH, 0.0f, 1.0f };
    // GetViewport fails on "pure" devices; then the current viewport is left alone.
    bool restore = SUCCEEDED(((ViewportFn)vt[VT_GETVIEWPORT])(dev, &old));
    if (restore) ((ViewportFn)vt[VT_SETVIEWPORT])(dev, &full);
    ClearFn clear = (ClearFn)vt[VT_CLEAR];
    const DWORD D3DCLEAR_TARGET_ = 1;
    clear(dev, 1, &box, D3DCLEAR_TARGET_, 0xFF101418, 1.0f, 0);
    clear(dev, (DWORD)text.size(), text.data(), D3DCLEAR_TARGET_, 0xFF80FF80, 1.0f, 0);
    if (restore) ((ViewportFn)vt[VT_SETVIEWPORT])(dev, &old);
}

// ---- Direct3D hooks --------------------------------------------------------

typedef HRESULT (WINAPI* PresentFn)(void*, const RECT*, const RECT*, HWND, const void*);
typedef HRESULT (WINAPI* ResetFn)(void*, UINT*);
typedef HRESULT (WINAPI* CreateDeviceFn)(void*, UINT, UINT, HWND, DWORD, UINT*, void**);
static PresentFn g_present;
static ResetFn g_reset;
static CreateDeviceFn g_createDevice;

// The first two fields of D3DPRESENT_PARAMETERS are the back buffer size,
// which the runtime fills in when the game passes zero.
static void NoteSize(const UINT* pp)
{
    if (pp && pp[0] && pp[1]) { g_screenW = pp[0]; g_screenH = pp[1]; }
}

static HRESULT WINAPI HookPresent(void* dev, const RECT* src, const RECT* dst, HWND wnd, const void* dirty)
{
    static bool logged = false;
    if (!logged) { logged = true; Log("drawing, back buffer %ux%u", g_screenW, g_screenH); }
    Draw(dev);
    return g_present(dev, src, dst, wnd, dirty);
}

static HRESULT WINAPI HookReset(void* dev, UINT* pp)
{
    HRESULT hr = g_reset(dev, pp);
    if (SUCCEEDED(hr)) NoteSize(pp);
    return hr;
}

template <class T> static void HookVtable(void* object, int index, void* hook, T& original)
{
    void** vt = *(void***)object;
    if (vt[index] == hook) return;
    original = (T)vt[index];
    PatchPointer(&vt[index], hook);
}

static HRESULT WINAPI HookCreateDevice(void* d3d, UINT adapter, UINT type, HWND focus, DWORD flags,
                                       UINT* pp, void** out)
{
    HRESULT hr = g_createDevice(d3d, adapter, type, focus, flags, pp, out);
    Log("CreateDevice -> 0x%08lX", hr);
    if (SUCCEEDED(hr) && out && *out) {
        NoteSize(pp);
        HookVtable(*out, VT_PRESENT, (void*)HookPresent, g_present);
        HookVtable(*out, VT_RESET, (void*)HookReset, g_reset);
    }
    return hr;
}

static HMODULE RealDll()
{
    static HMODULE real;
    if (!real) {
        wchar_t path[MAX_PATH];
        GetSystemDirectoryW(path, MAX_PATH);
        wcscat_s(path, REAL_DLL);
        real = LoadLibraryW(path);
    }
    return real;
}

static void Start()
{
    static bool started = false;
    if (started) return;
    started = true;
    HMODULE pin;   // hooks and the worker thread need this DLL to stay loaded
    GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                       (LPCWSTR)&Start, &pin);
    LoadSettings();
    Log("--- overlay loaded");
    HookNetwork();
    HookFiles();
    CloseHandle(CreateThread(NULL, 0, InfoThread, NULL, 0, NULL));
}

static void* CreateD3D(const char* name, UINT sdk)
{
    typedef void* (WINAPI* CreateFn)(UINT);
    HMODULE real = RealDll();
    CreateFn create = real ? (CreateFn)GetProcAddress(real, name) : NULL;
    if (!create) return NULL;
    Start();
    void* d3d = create(sdk);
    if (d3d) HookVtable(d3d, VT_CREATEDEVICE, (void*)HookCreateDevice, g_createDevice);
    return d3d;
}

#ifdef GAME_D3D8
extern "C" void* WINAPI Direct3DCreate8(UINT sdk) { return CreateD3D("Direct3DCreate8", sdk); }
#else
extern "C" void* WINAPI Direct3DCreate9(UINT sdk) { return CreateD3D("Direct3DCreate9", sdk); }
#endif

BOOL WINAPI DllMain(HINSTANCE self, DWORD reason, LPVOID)
{
    if (reason == DLL_PROCESS_ATTACH) {
        g_self = self;
        InitializeCriticalSection(&g_lock);
        GetModuleFileNameW(self, g_dir, MAX_PATH);
        wchar_t* slash = wcsrchr(g_dir, L'\\');
        if (slash) *slash = 0;
    }
    return TRUE;
}
