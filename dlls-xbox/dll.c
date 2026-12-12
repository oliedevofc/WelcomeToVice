// One of the Xbox DLLs the title's executable imports (the native start:
// Windows loads them beside the title's own executable). Each export
// (dll.asm, one per function: t_<i>) jumps through slot <i> of the DLL's
// table, which the engine (d3d12_xs.dll) fills once it has bound the title:
// with its own function of that name (xmem, chad, xg_xs, XCRDAPI, xapu,
// AcpHal) or with the function of the title's own DLL of that name, which
// the engine maps from the game's folder (Bink2Scarlett, libHttpClient.GDK,
// XboxBvhBuilder, amd_fidelityfx_loader_xbox). Until then a slot holds
// pronto_<i>, which writes the call down in nao_pronto.txt beside the
// executable and returns 0.
#include <windows.h>
#include <intrin.h>
#include <stdio.h>

#include GERADO

extern void *nativo_slots[QTD];  // dll.asm

static void chamada(int i, void *de) {
    char cam[MAX_PATH];
    DWORD n = GetModuleFileNameA(0, cam, MAX_PATH);
    while (n && cam[n - 1] != '\\') n--;
    cam[n] = 0;
    strcat_s(cam, sizeof cam, "nao_pronto.txt");
    char linha[256];
    int k = _snprintf_s(linha, sizeof linha, _TRUNCATE, "%s!%s chamada de %p antes do motor ligar a DLL\r\n", NOME_DLL, NOMES[i], de);
    HANDLE h = CreateFileA(cam, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_ALWAYS, 0, 0);
    if (h == INVALID_HANDLE_VALUE) return;
    DWORD w;
    WriteFile(h, linha, (DWORD)(k > 0 ? k : 0), &w, 0);
    CloseHandle(h);
}

// The DLL's table: how many functions, their names, and the slots.
__declspec(dllexport) void nativo_tabela(unsigned *n, const char *const **nomes, void ***slots) {
    *n = QTD;
    *nomes = NOMES;
    *slots = nativo_slots;
}

BOOL WINAPI DllMain(HINSTANCE m, DWORD r, LPVOID x) {
    (void)m; (void)x;
    if (r == DLL_PROCESS_ATTACH)
        for (int i = 0; i < QTD; i++) nativo_slots[i] = PRONTOS[i];
    return TRUE;
}
