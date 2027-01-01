#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#pragma comment(linker, "/SUBSYSTEM:WINDOWS")
#pragma comment(linker, "/ENTRY:mainCRTStartup")
#include <shellapi.h>
#include <objbase.h>
#include <shlobj.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

#ifndef NIN_SELECT
#define NIN_SELECT (WM_USER + 0)
#endif
#ifndef NIN_KEYSELECT
#define NIN_KEYSELECT (WM_USER + 1)
#endif

#define FME_WM_TRAY (WM_APP + 11)
#define FME_WM_SHOW (WM_APP + 12)
#define FME_MENU_OPEN 101
#define FME_MENU_QUIT 102
#define FME_EVENT_TOGGLE 1
#define FME_EVENT_SHOW 2
#define FME_EVENT_QUIT 3
#define FME_TRAY_CLASS L"FmeTrayWindow"
#define FME_TRAY_TITLE L"fix my embed"

static HWND g_hwnd;
static NOTIFYICONDATAW g_nid;
static HICON g_icon;
static int g_added;
static int g_icon_ok;
static UINT g_taskbar_created;
static HANDLE g_mutex;
static ATOM g_class;
static int g_queue[32];
static int g_qhead, g_qtail;
static DWORD g_last_left_click_ms;
static DWORD g_last_right_click_ms;

static void push_event(int ev) {
    int next = (g_qtail + 1) % 32;
    if (next == g_qhead) return;
    g_queue[g_qtail] = ev;
    g_qtail = next;
}

static int pop_event(void) {
    if (g_qhead == g_qtail) return 0;
    int ev = g_queue[g_qhead];
    g_qhead = (g_qhead + 1) % 32;
    return ev;
}

static int to_wide(const uint8_t *s, size_t n, wchar_t *out, int cap) {
    if (!out || cap <= 0) return 0;
    if (!s || n == 0) {
        out[0] = 0;
        return 0;
    }
    int w = MultiByteToWideChar(CP_UTF8, 0, (const char *)s, (int)n, out, cap - 1);
    if (w < 0) w = 0;
    out[w] = 0;
    return w;
}

static void show_tray_menu(HWND hwnd) {
    HMENU menu = CreatePopupMenu();
    if (!menu) return;
    AppendMenuW(menu, MF_STRING, FME_MENU_OPEN, L"Open fix my embed");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, FME_MENU_QUIT, L"Quit");
    POINT pt;
    GetCursorPos(&pt);
    SetForegroundWindow(hwnd);
    UINT cmd = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY, pt.x, pt.y, 0, hwnd, NULL);
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    if (cmd == FME_MENU_OPEN) push_event(FME_EVENT_SHOW);
    else if (cmd == FME_MENU_QUIT) push_event(FME_EVENT_QUIT);
}

static int add_tray_icon(void) {
    if (!g_icon_ok || !g_nid.hIcon) return 0;
    g_added = 0;
    if (!Shell_NotifyIconW(NIM_ADD, &g_nid)) return 0;
    g_nid.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &g_nid);
    g_added = 1;
    return 1;
}

static LRESULT CALLBACK tray_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (g_taskbar_created && msg == g_taskbar_created) {
        add_tray_icon();
        return 0;
    }
    if (msg == FME_WM_TRAY) {
        UINT ev = (UINT)(lp & 0xFFFF);
        DWORD mt = (DWORD)GetMessageTime();
        if (mt == 0u) mt = GetTickCount();
        if (ev == NIN_SELECT || ev == NIN_KEYSELECT || ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK) {
            // Shell proxies may send both the legacy button-up and v4 select for one click.
            if (g_last_left_click_ms == 0u || (DWORD)(mt - g_last_left_click_ms) >= 100u) {
                g_last_left_click_ms = mt;
                push_event(FME_EVENT_TOGGLE);
            }
        } else if (ev == WM_CONTEXTMENU || ev == WM_RBUTTONUP) {
            if (g_last_right_click_ms == 0u || (DWORD)(mt - g_last_right_click_ms) >= 100u) {
                g_last_right_click_ms = mt;
                show_tray_menu(hwnd);
            }
        }
        return 0;
    }
    if (msg == FME_WM_SHOW) {
        push_event(FME_EVENT_SHOW);
        return 0;
    }
    if (msg == WM_COMMAND) {
        int id = (int)LOWORD(wp);
        if (id == FME_MENU_OPEN) push_event(FME_EVENT_SHOW);
        else if (id == FME_MENU_QUIT) push_event(FME_EVENT_QUIT);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

int32_t fme_plat_tray_init(void) {
    if (g_hwnd) return 1;
    HINSTANCE hi = GetModuleHandleW(NULL);
    if (!g_class) {
        WNDCLASSEXW wc;
        memset(&wc, 0, sizeof(wc));
        wc.cbSize = sizeof(wc);
        wc.lpfnWndProc = tray_proc;
        wc.hInstance = hi;
        wc.lpszClassName = FME_TRAY_CLASS;
        g_class = RegisterClassExW(&wc);
        if (!g_class) return 0;
    }
    g_hwnd = CreateWindowExW(0, FME_TRAY_CLASS, FME_TRAY_TITLE, WS_OVERLAPPED, 0, 0, 0, 0, NULL, NULL, hi, NULL);
    if (!g_hwnd) return 0;
    g_taskbar_created = RegisterWindowMessageW(L"TaskbarCreated");
    g_qhead = g_qtail = 0;
    g_last_left_click_ms = 0u;
    g_last_right_click_ms = 0u;
    return 1;
}

int32_t fme_plat_tray_set_icon(const uint8_t *rgba, size_t rgba_len, uint32_t w, uint32_t h) {
    if (!g_hwnd || !rgba || w == 0 || h == 0 || w > 256u || h > 256u) return 0;
    if ((size_t)w > SIZE_MAX / (size_t)h / 4u) return 0;
    if (rgba_len < (size_t)w * (size_t)h * 4) return 0;

    BITMAPINFO bmi;
    memset(&bmi, 0, sizeof(bmi));
    bmi.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    bmi.bmiHeader.biWidth = (LONG)w;
    bmi.bmiHeader.biHeight = -(LONG)h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    void *bits = NULL;
    HBITMAP color = CreateDIBSection(NULL, &bmi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!color || !bits) {
        if (color) DeleteObject(color);
        return 0;
    }
    uint8_t *dst = (uint8_t *)bits;
    size_t pixels = (size_t)w * (size_t)h;
    for (size_t i = 0; i < pixels; i++) {
        uint32_t r = rgba[i * 4 + 0];
        uint32_t g = rgba[i * 4 + 1];
        uint32_t b = rgba[i * 4 + 2];
        uint32_t a = rgba[i * 4 + 3];
        // Premultiplied BGRA for CreateIconIndirect.
        dst[i * 4 + 0] = (uint8_t)(b * a / 255u);
        dst[i * 4 + 1] = (uint8_t)(g * a / 255u);
        dst[i * 4 + 2] = (uint8_t)(r * a / 255u);
        dst[i * 4 + 3] = (uint8_t)a;
    }
    size_t mask_stride = (((size_t)w + 15u) / 16u) * 2u;
    size_t mask_len = mask_stride * (size_t)h;
    uint8_t mask_bits[8192];
    memset(mask_bits, 0, mask_len);
    HBITMAP mask = CreateBitmap((int)w, (int)h, 1, 1, mask_bits);
    if (!mask) {
        DeleteObject(color);
        return 0;
    }
    ICONINFO ii;
    memset(&ii, 0, sizeof(ii));
    ii.fIcon = TRUE;
    ii.hbmMask = mask;
    ii.hbmColor = color;
    HICON icon = CreateIconIndirect(&ii);
    DeleteObject(color);
    DeleteObject(mask);
    if (!icon) return 0;

    HICON old = g_icon;
    int was_added = g_added;

    memset(&g_nid, 0, sizeof(g_nid));
    g_nid.cbSize = sizeof(g_nid);
    g_nid.hWnd = g_hwnd;
    g_nid.uID = 1;
    g_nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    g_nid.uCallbackMessage = FME_WM_TRAY;
    g_nid.hIcon = icon;
    wcscpy(g_nid.szTip, FME_TRAY_TITLE);

    if (!was_added) {
        if (!Shell_NotifyIconW(NIM_ADD, &g_nid)) {
            memset(&g_nid, 0, sizeof(g_nid));
            g_icon_ok = 0;
            DestroyIcon(icon);
            return 0;
        }
        g_nid.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &g_nid);
        g_added = 1;
    } else {
        if (!Shell_NotifyIconW(NIM_MODIFY, &g_nid)) {
            // Restore the previous live icon so the tray entry never references a destroyed handle.
            memset(&g_nid, 0, sizeof(g_nid));
            g_nid.cbSize = sizeof(g_nid);
            g_nid.hWnd = g_hwnd;
            g_nid.uID = 1;
            g_nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            g_nid.uCallbackMessage = FME_WM_TRAY;
            g_nid.hIcon = old;
            wcscpy(g_nid.szTip, FME_TRAY_TITLE);
            DestroyIcon(icon);
            return 0;
        }
    }
    g_icon = icon;
    g_icon_ok = 1;
    if (old) DestroyIcon(old);
    return 1;
}

int32_t fme_plat_tray_set_tooltip(const uint8_t *text, size_t n) {
    if (!g_hwnd || !g_added) return 0;
    wchar_t w[128];
    to_wide(text, n, w, 128);
    if (!w[0]) wcscpy(w, FME_TRAY_TITLE);
    wcscpy(g_nid.szTip, w);
    return Shell_NotifyIconW(NIM_MODIFY, &g_nid) ? 1 : 0;
}

int32_t fme_plat_tray_poll(void) {
    if (!g_hwnd) return 0;
    MSG msg;
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return (int32_t)pop_event();
}

void fme_plat_tray_destroy(void) {
    if (g_added && g_hwnd) {
        Shell_NotifyIconW(NIM_DELETE, &g_nid);
        g_added = 0;
    }
    if (g_hwnd) {
        DestroyWindow(g_hwnd);
        g_hwnd = NULL;
    }
    if (g_icon) {
        DestroyIcon(g_icon);
        g_icon = NULL;
    }
    if (g_class) {
        UnregisterClassW(FME_TRAY_CLASS, GetModuleHandleW(NULL));
        g_class = 0;
    }
    memset(&g_nid, 0, sizeof(g_nid));
    g_icon_ok = 0;
}

int32_t fme_plat_single_instance(void) {
    if (!g_mutex) {
        g_mutex = CreateMutexW(NULL, FALSE, L"Local\\dev.rlow.fixmyembed");
        if (!g_mutex) return 1;
        if (GetLastError() != ERROR_ALREADY_EXISTS) return 1;
    }
    for (int i = 0; i < 40; i++) {
        HWND h = FindWindowW(FME_TRAY_CLASS, NULL);
        if (h) {
            PostMessageW(h, FME_WM_SHOW, 0, 0);
            CloseHandle(g_mutex);
            g_mutex = NULL;
            return 0;
        }
        Sleep(50);
    }
    CloseHandle(g_mutex);
    g_mutex = NULL;
    return 0;
}

int32_t fme_plat_message(const uint8_t *title, size_t tn, const uint8_t *text, size_t xn, int32_t kind) {
    wchar_t wt[256], wx[2048];
    to_wide(title, tn, wt, 256);
    to_wide(text, xn, wx, 2048);
    UINT flags = MB_OK | MB_ICONINFORMATION;
    if (kind == 1) flags = MB_YESNOCANCEL | MB_ICONQUESTION;
    else if (kind == 2) flags = MB_YESNO | MB_ICONQUESTION;
    else if (kind == 3) flags = MB_OK | MB_ICONERROR;
    int r = MessageBoxW(NULL, wx, wt, flags);
    if (r == IDYES) return 1;
    if (r == IDNO) return 2;
    return 0;
}

static const GUID k_clsid_shelllink = {0x00021401, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID k_iid_shelllinkw = {0x000214F9, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID k_iid_persistfile = {0x0000010b, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};

int32_t fme_plat_create_shortcut(const uint8_t *lnk, size_t ln, const uint8_t *target, size_t tn,
                                  const uint8_t *args, size_t an, const uint8_t *cwd, size_t cn,
                                  const uint8_t *desc, size_t dn) {
    wchar_t wl[1024], wt[1024], wa[1024], wc[1024], wd[512];
    to_wide(lnk, ln, wl, 1024);
    to_wide(target, tn, wt, 1024);
    to_wide(args, an, wa, 1024);
    to_wide(cwd, cn, wc, 1024);
    to_wide(desc, dn, wd, 512);
    HRESULT hr = CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    int uninit = SUCCEEDED(hr);
    IShellLinkW *sl = NULL;
    hr = CoCreateInstance(&k_clsid_shelllink, NULL, CLSCTX_INPROC_SERVER, &k_iid_shelllinkw, (void **)&sl);
    if (FAILED(hr) || !sl) {
        if (uninit) CoUninitialize();
        return 0;
    }
    sl->lpVtbl->SetPath(sl, wt);
    sl->lpVtbl->SetArguments(sl, wa);
    if (wc[0]) sl->lpVtbl->SetWorkingDirectory(sl, wc);
    if (wd[0]) sl->lpVtbl->SetDescription(sl, wd);
    sl->lpVtbl->SetIconLocation(sl, wt, 0);
    IPersistFile *pf = NULL;
    hr = sl->lpVtbl->QueryInterface(sl, &k_iid_persistfile, (void **)&pf);
    int ok = 0;
    if (SUCCEEDED(hr) && pf) {
        ok = SUCCEEDED(pf->lpVtbl->Save(pf, wl, TRUE)) ? 1 : 0;
        pf->lpVtbl->Release(pf);
    }
    sl->lpVtbl->Release(sl);
    if (uninit) CoUninitialize();
    return ok;
}

static void delete_later_wide(const wchar_t *wp) {
    if (!wp || !wp[0]) return;
    wchar_t shell[1024];
    DWORD n = GetEnvironmentVariableW(L"COMSPEC", shell, 1024);
    const wchar_t *cmd_exe = (n > 0 && n < 1024) ? shell : L"C:\\Windows\\System32\\cmd.exe";
    wchar_t cmd[2400];
    int len = swprintf(cmd, 2400, L"\"%ls\" /d /s /c \"ping -n 2 127.0.0.1 >nul & rmdir /s /q \"%ls\"\"", cmd_exe, wp);
    if (len < 0 || len >= 2400) return;
    STARTUPINFOW si;
    PROCESS_INFORMATION pi;
    memset(&si, 0, sizeof(si));
    si.cb = sizeof(si);
    memset(&pi, 0, sizeof(pi));
    if (CreateProcessW(NULL, cmd, NULL, NULL, FALSE, CREATE_NO_WINDOW, NULL, NULL, &si, &pi)) {
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
    }
}

int32_t fme_plat_replace_file(const uint8_t *new_path, size_t nn, const uint8_t *target, size_t tn) {
    wchar_t wn[1200], wt[1024], wo[1200];
    to_wide(new_path, nn, wn, 1200);
    to_wide(target, tn, wt, 1024);
    if (!wn[0] || !wt[0]) return 0;
    swprintf(wo, 1200, L"%ls.old", wt);
    DeleteFileW(wo);
    int had_target = (GetFileAttributesW(wt) != INVALID_FILE_ATTRIBUTES);
    if (had_target) {
        if (!MoveFileExW(wt, wo, MOVEFILE_REPLACE_EXISTING)) return 0;
    }
    if (!MoveFileExW(wn, wt, MOVEFILE_REPLACE_EXISTING)) {
        if (had_target) MoveFileExW(wo, wt, MOVEFILE_REPLACE_EXISTING);
        return 0;
    }
    if (had_target && !DeleteFileW(wo)) delete_later_wide(wo);
    return 1;
}

int32_t fme_plat_chmod_exec(const uint8_t *path, size_t n) {
    (void)path;
    (void)n;
    return 1;
}

int32_t fme_plat_wait_pid(uint32_t pid, uint32_t timeout_ms) {
    if (pid == 0) return 1;
    HANDLE h = OpenProcess(SYNCHRONIZE, FALSE, (DWORD)pid);
    if (!h) return 1;
    DWORD r = WaitForSingleObject(h, (DWORD)timeout_ms);
    CloseHandle(h);
    return r == WAIT_OBJECT_0 ? 1 : 0;
}

void fme_plat_delete_later(const uint8_t *path, size_t n) {
    wchar_t wp[1024];
    to_wide(path, n, wp, 1024);
    delete_later_wide(wp);
}

int32_t fme_plat_activate_window(void) {
    HWND h = FindWindowW(L"BloodUiWindowClass", FME_TRAY_TITLE);
    if (!h) return 0;
    if (IsIconic(h)) ShowWindow(h, SW_RESTORE);
    ShowWindow(h, SW_SHOW);
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetForegroundWindow(h);
    BringWindowToTop(h);
    SetActiveWindow(h);
    return 1;
}

int32_t fme_plat_clear_backdrop(void) {
    HWND h = FindWindowW(L"BloodUiWindowClass", FME_TRAY_TITLE);
    if (!h) return 0;
    HMODULE dwm = LoadLibraryA("dwmapi.dll");
    if (!dwm) return 0;
    typedef HRESULT (WINAPI *DwmSetAttr)(HWND, DWORD, const void *, DWORD);
    DwmSetAttr set = (DwmSetAttr)(void *)GetProcAddress(dwm, "DwmSetWindowAttribute");
    // Mica paints an opaque halo around the card; the panel blends over the desktop.
    HRESULT hr = set ? set(h, 38, &(int){1}, 4) : E_FAIL;
    // Windows 11 draws a thin outer frame at the window bounds. Ask DWM for no border color;
    // older Windows reject the attribute and keep the default frame.
    if (set) {
        DWORD none = 0xFFFFFFFEu;
        (void)set(h, 34, &none, sizeof(none));
    }
    FreeLibrary(dwm);
    return SUCCEEDED(hr) ? 1 : 0;
}

static const GUID fme_iid_idxgifactory = { 0x7b7166ec, 0x21c7, 0x44ae, { 0xb2, 0x1a, 0xc9, 0xae, 0x32, 0x1a, 0xe3, 0x69 } };

typedef HRESULT (WINAPI *FmeCreateDXGIFactoryFn)(REFIID, void **);

static DWORD WINAPI fme_prewarm_proc(LPVOID arg) {
    (void)arg;
    HMODULE dxgi = LoadLibraryA("dxgi.dll");
    if (dxgi) {
        FmeCreateDXGIFactoryFn create = (FmeCreateDXGIFactoryFn)(void *)GetProcAddress(dxgi, "CreateDXGIFactory");
        if (create) {
            IUnknown *factory = NULL;
            if (SUCCEEDED(create(&fme_iid_idxgifactory, (void **)&factory)) && factory) {
                factory->lpVtbl->Release(factory);
            }
        }
    }
    LoadLibraryA("D3D12Core.dll");
    LoadLibraryA("d3d10warp.dll");
    LoadLibraryA("TextShaping.dll");
    LoadLibraryA("uiautomationcore.dll");
    LoadLibraryA("textinputframework.dll");
    return 0;
}

int32_t fme_plat_prefer_software(void) {
    int ok = SetEnvironmentVariableA("BLOOD_UI_FORCE_WARP", "1") ? 1 : 0;
    if (!SetEnvironmentVariableA("BLOOD_UI_CLEARTYPE", "0")) ok = 0;
    HANDLE th = CreateThread(NULL, 0, fme_prewarm_proc, NULL, 0, NULL);
    if (th) CloseHandle(th);
    return ok;
}

int32_t fme_plat_panel_origin(float w, float h, float *out, size_t out_len) {
    if (!out || out_len < 2u) return 0;
    POINT pt;
    if (!GetCursorPos(&pt)) return 0;
    HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    if (!mon) return 0;
    MONITORINFO mi;
    memset(&mi, 0, sizeof(mi));
    mi.cbSize = sizeof(mi);
    if (!GetMonitorInfoW(mon, &mi)) return 0;
    float scale = 1.0f;
    HMODULE shcore = LoadLibraryA("shcore.dll");
    if (shcore) {
        typedef HRESULT (WINAPI *GetDpiForMonitorFn)(HMONITOR, int, UINT *, UINT *);
        GetDpiForMonitorFn fn = (GetDpiForMonitorFn)(void *)GetProcAddress(shcore, "GetDpiForMonitor");
        if (fn) {
            UINT dx = 96u, dy = 96u;
            if (SUCCEEDED(fn(mon, 0, &dx, &dy)) && dx >= 48u) scale = (float)dx / 96.0f;
        }
        FreeLibrary(shcore);
    }
    if (!(scale > 0.0f)) scale = 1.0f;
    float fx = (float)mi.rcMonitor.left;
    float fy = (float)mi.rcMonitor.top;
    float vx = fx + (float)(mi.rcWork.left - mi.rcMonitor.left) / scale;
    float vy = fy + (float)(mi.rcWork.top - mi.rcMonitor.top) / scale;
    float vw = (float)(mi.rcWork.right - mi.rcWork.left) / scale;
    float vh = (float)(mi.rcWork.bottom - mi.rcWork.top) / scale;
    if (vw <= 1.0f || vh <= 1.0f) return 0;
    out[0] = vx + (vw - w) * 0.5f;
    out[1] = vy + (vh - h) * 0.5f;
    return 1;
}

static int fme_open_clipboard(void) {
    static const DWORD delays[] = { 1u, 2u, 4u, 8u, 16u };
    for (size_t attempt = 0u; ; attempt++) {
        if (OpenClipboard(NULL)) return 1;
        if (attempt >= sizeof(delays) / sizeof(delays[0]) || GetLastError() != ERROR_ACCESS_DENIED) return 0;
        Sleep(delays[attempt]);
    }
}

int32_t fme_plat_clipboard_write(const uint8_t *utf8, size_t len) {
    if (!utf8 && len > 0u) return 0;
    if (len > (size_t)INT32_MAX) return 0;
    int wlen = len > 0u ? MultiByteToWideChar(CP_UTF8, 0u, (const char *)utf8, (int)len, NULL, 0) : 0;
    if (len > 0u && wlen <= 0) return 0;
    HGLOBAL hmem = GlobalAlloc(GMEM_MOVEABLE, ((size_t)wlen + 1u) * sizeof(wchar_t));
    if (!hmem) return 0;
    wchar_t *dst = (wchar_t *)GlobalLock(hmem);
    if (!dst) {
        GlobalFree(hmem);
        return 0;
    }
    if (wlen > 0) {
        int written = MultiByteToWideChar(CP_UTF8, 0u, (const char *)utf8, (int)len, dst, wlen);
        if (written <= 0) {
            GlobalUnlock(hmem);
            GlobalFree(hmem);
            return 0;
        }
        dst[written] = L'\0';
    } else {
        dst[0] = L'\0';
    }
    GlobalUnlock(hmem);
    if (!fme_open_clipboard()) {
        GlobalFree(hmem);
        return 0;
    }
    int ok = 0;
    if (EmptyClipboard() && SetClipboardData(CF_UNICODETEXT, hmem) != NULL) ok = 1;
    else GlobalFree(hmem);
    CloseClipboard();
    return ok;
}

uint32_t fme_plat_clipboard_read(uint8_t *out, size_t cap) {
    if (!fme_open_clipboard()) return 0u;
    uint32_t result = 0u;
    HANDLE hdata = GetClipboardData(CF_UNICODETEXT);
    if (hdata) {
        SIZE_T gbytes = GlobalSize(hdata);
        size_t max_wchars = (size_t)(gbytes / sizeof(wchar_t));
        const wchar_t *src = max_wchars > 0u ? (const wchar_t *)GlobalLock(hdata) : NULL;
        if (src) {
            size_t wlen = wcsnlen(src, max_wchars);
            if (wlen > 0u && wlen <= (size_t)INT32_MAX) {
                int need = WideCharToMultiByte(CP_UTF8, 0u, src, (int)wlen, NULL, 0, NULL, NULL);
                if (need > 0) {
                    if (!out || cap == 0u || (size_t)need > cap) {
                        result = (uint32_t)need;
                    } else {
                        int got = WideCharToMultiByte(CP_UTF8, 0u, src, (int)wlen, (char *)out, need, NULL, NULL);
                        if (got > 0) result = (uint32_t)got;
                    }
                }
            }
            GlobalUnlock(hdata);
        }
    }
    CloseClipboard();
    return result;
}

int32_t fme_plat_request_quit(void) {
    HWND h = FindWindowW(FME_TRAY_CLASS, NULL);
    if (!h) return 1;
    PostMessageW(h, WM_COMMAND, FME_MENU_QUIT, 0);
    for (int i = 0; i < 100; i++) {
        if (!IsWindow(h)) return 1;
        Sleep(30);
    }
    return 0;
}

static int read_setup_trailer(HANDLE src, LARGE_INTEGER fsize, uint64_t *payload_len, LARGE_INTEGER *end) {
    // Authenticode appends the certificate table after the setup payload.
    IMAGE_DOS_HEADER dos;
    IMAGE_NT_HEADERS64 nt;
    DWORD read = 0;
    LARGE_INTEGER offset = {0};
    if (!SetFilePointerEx(src, offset, NULL, FILE_BEGIN) ||
        !ReadFile(src, &dos, sizeof dos, &read, NULL) || read != sizeof dos ||
        dos.e_magic != IMAGE_DOS_SIGNATURE || dos.e_lfanew < 0) return -1;
    offset.QuadPart = dos.e_lfanew;
    if (!SetFilePointerEx(src, offset, NULL, FILE_BEGIN) ||
        !ReadFile(src, &nt, sizeof nt, &read, NULL) || read != sizeof nt ||
        nt.Signature != IMAGE_NT_SIGNATURE ||
        nt.OptionalHeader.Magic != IMAGE_NT_OPTIONAL_HDR64_MAGIC) return -1;
    IMAGE_DATA_DIRECTORY cert = nt.OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_SECURITY];
    if (cert.Size && (uint64_t)cert.VirtualAddress + cert.Size == (uint64_t)fsize.QuadPart)
        fsize.QuadPart = cert.VirtualAddress;
    if (fsize.QuadPart < 16) return 0;
    *end = fsize;
    LARGE_INTEGER pos;
    pos.QuadPart = fsize.QuadPart - 16;
    if (!SetFilePointerEx(src, pos, NULL, FILE_BEGIN)) return -1;
    uint8_t trailer[16];
    DWORD got = 0;
    if (!ReadFile(src, trailer, 16, &got, NULL) || got != 16) return -1;
    if (memcmp(trailer, "FMESETUP", 8) != 0) return 0;
    uint64_t len = 0;
    for (int i = 0; i < 8; i++) len |= ((uint64_t)trailer[8 + i]) << (8 * i);
    if (len == 0 || len > (uint64_t)fsize.QuadPart - 16) return -1;
    *payload_len = len;
    return 1;
}

int32_t fme_plat_has_overlay(void) {
    wchar_t self[2048];
    if (!GetModuleFileNameW(NULL, self, 2048)) return 0;
    HANDLE src = CreateFileW(self, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (src == INVALID_HANDLE_VALUE) return 0;
    LARGE_INTEGER fsize;
    uint64_t payload_len = 0;
    int ok = 0;
    if (GetFileSizeEx(src, &fsize)) ok = read_setup_trailer(src, fsize, &payload_len, &fsize) == 1;
    CloseHandle(src);
    return ok;
}

int32_t fme_plat_overlay_extract(const uint8_t *target, size_t tn) {
    wchar_t self[2048], wt[1024];
    if (!GetModuleFileNameW(NULL, self, 2048)) return 2;
    to_wide(target, tn, wt, 1024);
    if (!wt[0]) return 2;
    HANDLE src = CreateFileW(self, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (src == INVALID_HANDLE_VALUE) return 2;
    LARGE_INTEGER fsize;
    if (!GetFileSizeEx(src, &fsize) || fsize.QuadPart < 16) {
        CloseHandle(src);
        return 0;
    }
    uint64_t payload_len = 0;
    int tr = read_setup_trailer(src, fsize, &payload_len, &fsize);
    if (tr == 0) {
        CloseHandle(src);
        return 0;
    }
    if (tr < 0) {
        CloseHandle(src);
        return 2;
    }
    LARGE_INTEGER start;
    start.QuadPart = fsize.QuadPart - 16 - (LONG64)payload_len;
    if (!SetFilePointerEx(src, start, NULL, FILE_BEGIN)) {
        CloseHandle(src);
        return 2;
    }
    HANDLE dst = CreateFileW(wt, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (dst == INVALID_HANDLE_VALUE) {
        CloseHandle(src);
        return 2;
    }
    uint8_t *buf = (uint8_t *)malloc(65536);
    if (!buf) {
        CloseHandle(dst);
        DeleteFileW(wt);
        CloseHandle(src);
        return 2;
    }
    uint64_t left = payload_len;
    int ok = 1;
    while (left > 0) {
        DWORD want = left > 65536 ? 65536 : (DWORD)left;
        DWORD n = 0;
        if (!ReadFile(src, buf, want, &n, NULL) || n == 0) {
            ok = 0;
            break;
        }
        DWORD wrote = 0;
        if (!WriteFile(dst, buf, n, &wrote, NULL) || wrote != n) {
            ok = 0;
            break;
        }
        left -= n;
    }
    free(buf);
    CloseHandle(dst);
    CloseHandle(src);
    if (!ok) {
        DeleteFileW(wt);
        return 2;
    }
    return 1;
}

int32_t fme_plat_reduced_motion(void) {
    BOOL enabled = TRUE;
    if (SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &enabled, 0)) return enabled ? 0 : 1;
    return 0;
}
